//! Public v2 sync. Only enrolled endpoints receive the room data key.
use super::*;
use anyhow::{Context, ensure};
use aws_lc_rs::{
    aead, digest, hmac,
    rand::{SecureRandom, SystemRandom},
};
use crypto_box::{PublicKey, SecretKey};
use data_encoding::{BASE32_NOPAD, BASE64URL_NOPAD as B64, HEXLOWER as HEX};
use rand_core::OsRng;

#[derive(Serialize, Deserialize)]
pub(super) struct Identity {
    pub group: String,
    pub auth: String,
    secret: String,
}
type Key = [u8; 32];
fn random<const N: usize>() -> anyhow::Result<[u8; N]> {
    let mut data = [0u8; N];
    SystemRandom::new()
        .fill(&mut data)
        .map_err(|_| anyhow::anyhow!("Random generator unavailable"))?;
    Ok(data)
}
fn sha(data: &[u8]) -> Key {
    digest::digest(&digest::SHA256, data)
        .as_ref()
        .try_into()
        .expect("SHA-256 size")
}
fn bytes(value: &str) -> anyhow::Result<Key> {
    HEX.decode(value.as_bytes())?
        .try_into()
        .map_err(|_| anyhow::anyhow!("Invalid key"))
}
fn field<'a>(v: &'a Value, name: &str) -> anyhow::Result<&'a str> {
    v[name].as_str().context("Missing protocol field")
}
fn cipher(key: &Key) -> anyhow::Result<aead::LessSafeKey> {
    Ok(aead::LessSafeKey::new(
        aead::UnboundKey::new(&aead::AES_256_GCM, key)
            .map_err(|_| anyhow::anyhow!("Invalid cipher key"))?,
    ))
}
fn encrypt(key: &Key, context: &str, v: &impl Serialize) -> anyhow::Result<String> {
    let mut buffer = serde_json::to_vec(v)?;
    let nonce = random::<12>()?;
    cipher(key)?
        .seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::from(context.as_bytes()),
            &mut buffer,
        )
        .map_err(|_| anyhow::anyhow!("Encryption failed"))?;
    Ok(B64.encode(&[nonce.as_slice(), &buffer].concat()))
}
fn decrypt<T: serde::de::DeserializeOwned>(
    key: &Key,
    context: &str,
    data: &str,
) -> anyhow::Result<T> {
    let mut buffer = B64.decode(data.as_bytes())?;
    ensure!(buffer.len() >= 28, "Truncated encrypted record");
    let (nonce, rest) = buffer.split_at_mut(12);
    let result = cipher(key)?
        .open_in_place(
            aead::Nonce::assume_unique_for_key(nonce.try_into()?),
            aead::Aad::from(context.as_bytes()),
            rest,
        )
        .map_err(|_| anyhow::anyhow!("Sync authentication failed"))?;
    Ok(serde_json::from_slice(result)?)
}
fn wrap(public: &str, key: &Key) -> anyhow::Result<String> {
    let public = PublicKey::from(bytes(public)?);
    Ok(B64.encode(
        &public
            .seal(&mut OsRng, key)
            .map_err(|_| anyhow::anyhow!("Device key unavailable"))?,
    ))
}
fn unwrap(secret: &str, envelope: &str) -> anyhow::Result<Key> {
    let private = SecretKey::from(bytes(secret)?);
    private
        .unseal(&B64.decode(envelope.as_bytes())?)
        .map_err(|_| anyhow::anyhow!("Invalid device envelope"))?
        .try_into()
        .map_err(|_| anyhow::anyhow!("Invalid key size"))
}
fn grant_parts(code: &str) -> anyhow::Result<(String, Key)> {
    let normalized = code
        .replace([' ', '-', '\n', '\r'], "")
        .to_ascii_uppercase();
    let expected = match normalized.as_bytes().first() {
        Some(b'P') => 16,
        Some(b'R') => 32,
        _ => anyhow::bail!("Enter a Tempo pairing or recovery key"),
    };
    let entropy = BASE32_NOPAD
        .decode(&normalized.as_bytes()[1..])
        .map_err(|_| anyhow::anyhow!("Invalid code"))?;
    ensure!(entropy.len() == expected, "Invalid code length");
    let derive = |purpose: &[u8]| sha(&[purpose, &entropy].concat());
    Ok((
        HEX.encode(&derive(b"tempo-v2-lookup")),
        derive(b"tempo-v2-grant"),
    ))
}
fn grant(key: &Key, recovery: bool) -> anyhow::Result<(String, Value)> {
    let code = if recovery {
        format!("R{}", BASE32_NOPAD.encode(&random::<32>()?))
    } else {
        format!("P{}", BASE32_NOPAD.encode(&random::<16>()?))
    };
    let (lookup, secret) = grant_parts(&code)?;
    Ok((
        code,
        json!({"lookup":lookup,"box":encrypt(&secret,"grant",key)?}),
    ))
}
fn event_meta(e: &Event) -> Value {
    let (kind, generation) = match e.value.as_ref().map(|v| &v.item) {
        None => ("delete", 0),
        Some(Item::Action { until: None, .. }) => ("dismiss", 0),
        Some(Item::Session(t)) => ("session", t.generation),
        _ => ("put", 0),
    };
    json!({"key":HEX.encode(&sha(e.key.as_bytes())),"id":e.id,"parent":e.parent,"kind":kind,"generation":generation})
}
fn seal_event(e: &Event, key: &Key) -> anyhow::Result<Value> {
    let mut meta = event_meta(e);
    meta["data"] = json!(encrypt(key, &format!("event:{}", e.id), e)?);
    Ok(meta)
}
fn open_event(v: &Value, key: &Key) -> anyhow::Result<Event> {
    let e: Event = decrypt(
        key,
        &format!("event:{}", field(v, "id")?),
        field(v, "data")?,
    )?;
    let mut meta = v.clone();
    meta.as_object_mut()
        .context("Invalid event")?
        .remove("data");
    ensure!(meta == event_meta(&e), "Unverified event metadata");
    Ok(e)
}

fn post(url: &str, identity: Option<&Identity>, data: Value) -> anyhow::Result<Value> {
    let mut req = agent()?
        .post(url)
        .header("Content-Type", "application/json");
    if let Some(i) = identity {
        req = req
            .header("X-Tempo-Group", &i.group)
            .header("Authorization", format!("Bearer {}", i.auth));
    }
    Ok(req
        .send_json(&data)?
        .body_mut()
        .with_config()
        .limit(6_000_000)
        .read_json()?)
}
fn enroll(url: &str, data: &Value) -> anyhow::Result<Value> {
    let device = field(data, "device")?;
    let private = random::<32>()?;
    let public = SecretKey::from(private).public_key();
    let mut req = json!({"v":2,"device":device,"key":HEX.encode(public.as_bytes())});
    let (key, code) = if data["command"] == "create" {
        let key = random::<32>()?;
        let (code, grant) = grant(&key, true)?;
        req["command"] = json!("create");
        req["grant"] = grant;
        (key, code)
    } else {
        let (lookup, secret) = grant_parts(field(data, "input")?)?;
        let claim = post(
            url,
            None,
            json!({"v":2,"device":device,"command":"lookup","lookup":lookup}),
        )?;
        req["command"] = json!("join");
        req["lookup"] = json!(lookup);
        (
            decrypt::<Key>(&secret, "grant", field(&claim, "box")?)?,
            String::new(),
        )
    };
    req["box"] = json!(wrap(field(&req, "key")?, &key)?);
    req["name"] = json!(encrypt(
        &key,
        &format!("name:{device}"),
        &field(data, "name")?
    )?);
    let established = post(url, None, req)?;
    let identity = Identity {
        group: field(&established, "group")?.into(),
        auth: field(&established, "token")?.into(),
        secret: HEX.encode(&private),
    };
    Ok(json!({"token":serde_json::to_string(&identity)?,"code":code}))
}
fn open_sync(mut response: Value, key: &Key) -> anyhow::Result<Value> {
    for e in response["events"]
        .as_array_mut()
        .context("Missing records")?
    {
        *e = serde_json::to_value(open_event(e, key)?)?;
    }
    for d in response["devices"]
        .as_array_mut()
        .context("Missing devices")?
    {
        let id = field(d, "id")?.to_owned();
        d["name"] = if d["revoked"] == 0 {
            decrypt(key, &format!("name:{id}"), field(d, "name")?)?
        } else {
            json!("Removed device")
        };
        d["ack"] = if let Some(data) = d["ack"].as_str() {
            decrypt(key, &format!("ack:{id}"), data)?
        } else {
            json!({})
        };
    }
    Ok(response)
}
fn sync_request(data: &Value, epoch: u64, key: &Key) -> anyhow::Result<Value> {
    let device = field(data, "device")?;
    let changes: Vec<Event> = serde_json::from_value(data["operations"].clone())?;
    let operations = changes
        .iter()
        .map(|e| seal_event(e, key))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let ack = &data["ack"];
    let mac = hmac::Key::new(hmac::HMAC_SHA256, key);
    let ack_id = hmac::sign(&mac, &serde_json::to_vec(ack)?);
    Ok(
        json!({"command":"sync","v":2,"epoch":epoch,"device":device,"operations":operations,"cursor":data["cursor"],
 "ack":encrypt(key,&format!("ack:{device}"),ack)?,"ackId":HEX.encode(ack_id.as_ref()),"push":data["push"].as_str().unwrap_or_default()}),
    )
}
fn rekey(
    url: &str,
    identity: &Identity,
    key: &Key,
    mut req: Value,
    target: &str,
) -> anyhow::Result<Value> {
    let device = field(&req, "device")?.to_string();
    ensure!(target != device, "Cannot revoke this device");
    let epoch = req["epoch"].as_u64().context("Missing epoch")?;
    let snapshot = post(
        url,
        Some(identity),
        sync_request(
            &json!({"device":device,"operations":[],"ack":{},"cursor":0}),
            epoch,
            key,
        )?,
    )?;
    let decoded = open_sync(snapshot, key)?;
    let next = random::<32>()?;
    let mut members = vec![];
    for d in decoded["devices"].as_array().context("Missing members")? {
        let id = field(d, "id")?;
        if id == target || d["revoked"] != 0 {
            continue;
        }
        members.push(json!({"id":id,"box":wrap(field(d,"pub")?,&next)?,"name":encrypt(&next,&format!("name:{id}"),&d["name"])?}));
    }
    let events: Vec<Event> = serde_json::from_value(decoded["events"].clone())?;
    let rewrapped = events
        .iter()
        .map(|e| seal_event(e, &next))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let (code, grant) = grant(&next, true)?;
    req["grant"] = grant;
    req["roster"] = decoded["roster"].clone();
    req["cursor"] = decoded["rev"].clone();
    req["target"] = json!(target);
    req["members"] = json!(members);
    req["events"] = json!(rewrapped);
    post(url, Some(identity), req)?;
    Ok(json!({"code":code}))
}
pub(super) fn exchange(url: &str, token: &str, data: Value) -> anyhow::Result<Value> {
    let cmd = field(&data, "command")?;
    if matches!(cmd, "join" | "create") {
        return enroll(url, &data);
    }
    let identity: Identity = serde_json::from_str(token)?;
    let device = field(&data, "device")?;
    let keys = post(
        url,
        Some(&identity),
        json!({"v":2,"device":device,"command":"keys"}),
    )?;
    let key = unwrap(&identity.secret, field(&keys, "box")?)?;
    let epoch = keys["epoch"].as_u64().context("Missing epoch")?;
    let mut req = json!({"v":2,"device":device,"command":cmd,"epoch":epoch});
    match cmd {
        "sync" => open_sync(
            post(url, Some(&identity), sync_request(&data, epoch, &key)?)?,
            &key,
        ),
        "invite" | "recovery" => {
            let (code, g) = grant(&key, cmd == "recovery")?;
            req["grant"] = g;
            post(url, Some(&identity), req)?;
            Ok(json!({"code":code}))
        }
        "rename" => {
            let name = field(&data, "input")?.chars().take(64).collect::<String>();
            ensure!(!name.is_empty(), "Enter a name");
            req["name"] = json!(encrypt(&key, &format!("name:{device}"), &name)?);
            post(url, Some(&identity), req)
        }
        "revoke" => rekey(url, &identity, &key, req, field(&data, "input")?),
        _ => anyhow::bail!("Unknown command"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encrypted_payload_authenticates_and_hides_labels() {
        let key = random::<32>().unwrap();
        let value = json!({"label":"Pacific morning","at":1700000000000i64});
        let data = encrypt(&key, "context", &value).unwrap();
        assert!(!data.contains("Pacific"));
        assert!(decrypt::<Value>(&key, "other", &data).is_err());
        assert!(decrypt::<Value>(&random::<32>().unwrap(), "context", &data).is_err());
        assert_eq!(decrypt::<Value>(&key, "context", &data).unwrap(), value);
    }
    #[test]
    #[ignore = "requires a disposable workerd instance"]
    fn workerd_clients_encrypted() -> anyhow::Result<()> {
        let origin = std::env::var("TEMPO_TEST_ORIGIN")?;
        ensure!(
            origin.starts_with("http://127.0.0.1:") || origin == ORIGIN,
            "Unexpected origin"
        );
        let url = format!("{origin}/v2");
        let a = id();
        let b = id();
        let c = id();
        let d = id();
        let call = |device: &str, token: &str, command: &str, input: &str, events: Vec<Event>| {
            send(
                &url,
                token,
                json!({"device":device,"name":"Private clock","command":command,"input":input,"cursor":0,"operations":events,"ack":{}}),
            )
        };
        let owner = call(&a, "", "create", "", vec![])?;
        let first = field(&owner, "token")?;
        let recovery = field(&owner, "code")?;
        let other = call(&d, "", "create", "", vec![])?;
        let foreign = field(&other, "token")?;
        let mut app = init();
        app.page = 1;
        app.edit(None);
        app.fields[0] = TextEdit::new("Private morning");
        app.submit(None)?;
        let first_sync = call(&a, first, "sync", "", app.db.queue()?)?;
        assert_eq!(first_sync["rev"], 1);
        assert_eq!(call(&d, foreign, "sync", "", vec![])?["rev"], 0);
        let mut bad: Identity = serde_json::from_str(foreign)?;
        bad.group = serde_json::from_str::<Identity>(first)?.group;
        assert!(call(&d, &serde_json::to_string(&bad)?, "sync", "", vec![]).is_err());
        let issued = call(&a, first, "invite", "", vec![])?;
        let invite = field(&issued, "code")?;
        let phone = call(&b, "", "join", invite, vec![])?;
        let phone = field(&phone, "token")?;
        assert!(call(&c, "", "join", invite, vec![]).is_err());
        let recovered = call(&c, "", "join", recovery, vec![])?;
        let survivor = field(&recovered, "token")?;
        let read = call(&b, phone, "sync", "", vec![])?;
        assert_eq!(read["events"][0]["value"]["label"], "Private morning");
        let previous: Identity = serde_json::from_str(phone)?;
        let keys = post(
            &url,
            Some(&previous),
            json!({"device":b,"v":2,"command":"keys"}),
        )?;
        let old = unwrap(&previous.secret, field(&keys, "box")?)?;
        let rotation = call(&a, first, "revoke", &b, vec![])?;
        assert!(call(&b, phone, "sync", "", vec![]).is_err());
        assert!(call(&id(), "", "join", recovery, vec![]).is_err());
        let retained: Identity = serde_json::from_str(survivor)?;
        let keys = post(
            &url,
            Some(&retained),
            json!({"device":c,"v":2,"command":"keys"}),
        )?;
        ensure!(
            old != unwrap(&retained.secret, field(&keys, "box")?)?,
            "Unchanged key"
        );
        let read = call(&c, survivor, "sync", "", vec![])?;
        assert_eq!(read["events"][0]["value"]["label"], "Private morning");
        call(&id(), "", "join", field(&rotation, "code")?, vec![])?;
        let _: Reply = serde_json::from_value(read)?;
        for (sender, from, receiver, to) in [(&a, first, &c, survivor), (&c, survivor, &a, first)] {
            let local = init();
            let occurrence = id();
            local.db.record_action(&occurrence, 0, None)?;
            let pending = local.db.queue()?;
            for _ in 0..2 {
                call(sender, from, "sync", "", pending.clone())?;
            }
            let reply: Reply = serde_json::from_value(call(receiver, to, "sync", "", vec![])?)?;
            assert_eq!(
                reply
                    .events
                    .iter()
                    .filter(|e| e.id == pending[0].id)
                    .count(),
                1
            );
        }
        Ok(())
    }
}

#[cfg(all(windows, test))]
#[test]
#[ignore = "paired lab Android device required, one-use QR provided through stdin"]
fn android_qr_roundtrip() -> anyhow::Result<()> {
    let mut input = String::new();
    std::io::stdin().read_line(&mut input)?;
    ensure!(input.trim().starts_with('P'), "Expected a pairing code");
    let device = id();
    let payload = |cmd: &str| json!({"device":device,"name":"Windows lab","command":cmd,"operations":[],"ack":{},"cursor":0});
    let mut join = payload("join");
    join["input"] = json!(input.trim());
    let enrollment = send(PUBLIC, "", join)?;
    let identity = field(&enrollment, "token")?;
    let read = send(PUBLIC, identity, payload("sync"))?;
    let response: Reply = serde_json::from_value(read)?;
    ensure!(
        response.devices.len() == 2,
        "Expected two isolated lab devices"
    );
    let times: Vec<_> = response
        .events
        .iter()
        .filter_map(|e| match &e.value.as_ref()?.item {
            Item::Alarm(a) if !a.enabled => Some(a.minute),
            _ => None,
        })
        .collect();
    ensure!(
        times.contains(&510) && times.contains(&540),
        "Expected the disabled lab alarms"
    );
    let (tx, rx) = mpsc::channel();
    let session = identity.to_owned();
    std::thread::spawn(move || {
        let _result = socket_session(PUBLIC.into(), session, || {
            let _sent = tx.send(());
        });
    });
    rx.recv_timeout(Duration::from_secs(12))?;
    let mut s = init();
    s.page = 1;
    s.edit(None);
    s.submit(None)?;
    let mut event = s.db.queue()?.remove(0);
    let item = event.value.as_mut().unwrap();
    if let Item::Alarm(a) = &mut item.item {
        a.enabled = false;
        a.minute = 625;
    }
    item.label = "Windows lab".into();
    let mut sync = payload("sync");
    sync["operations"] = json!([event]);
    let result = send(PUBLIC, identity, sync)?;
    ensure!(result["acked"][0] == event.id, "Missing lab operation");
    ensure!(
        send(PUBLIC, "", join_for_replay(input.trim())).is_err(),
        "Invitation reused"
    );
    Ok(())
}
#[cfg(all(windows, test))]
fn join_for_replay(code: &str) -> Value {
    json!({"command":"join","input":code,"name":"Replay lab","device":id()})
}

#[cfg(all(windows, test))]
#[test]
#[ignore = "requires a fresh disposable Android group, invitation on stdin"]
fn android_dismiss_roundtrip() -> anyhow::Result<()> {
    let read = || -> anyhow::Result<String> {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        ensure!(!line.trim().is_empty(), "Lab control disconnected");
        Ok(line.trim().to_string())
    };
    let invite = read()?;
    ensure!(invite.starts_with('P'), "Expected a lab invitation");
    let device = id();
    let call = |cmd: &str, input: &str, cred: &str, events: Vec<Event>| {
        send(
            PUBLIC,
            cred,
            json!({"device":device,"name":"Windows dismissal lab","command":cmd,"input":input,"operations":events,"ack":{},"cursor":0}),
        )
    };
    let enrollment = call("join", &invite, "", vec![])?;
    let identity = field(&enrollment, "token")?;
    let sync = |events| -> anyhow::Result<Reply> {
        Ok(serde_json::from_value(call("sync", "", identity, events)?)?)
    };
    let group = sync(vec![])?;
    ensure!(
        group.devices.len() == 2 && group.events.is_empty(),
        "Use an empty disposable lab"
    );
    for pc in [true, false] {
        let mut app = init();
        app.page = 2;
        app.edit(None);
        app.submit(Some(30000))?;
        let r = plan(&app.items, &app.now, app.zone, app.now.utc).remove(0);
        let reply = sync(app.db.queue()?)?;
        app.db
            .merge(reply.rev, reply.full, &reply.events, &reply.acked)?;
        println!("LAB timer sent");
        ensure!(read()? == "dismiss", "Expected dismissal");
        let key = format!("action-{}-0", r.occurrence);
        if pc {
            app.ring = Some(r);
            app.respond(false, false)?;
            let reply = sync(app.db.queue()?)?;
            ensure!(
                reply.events.iter().any(|e| e.key == key),
                "Dismiss not saved"
            );
            println!("LAB Windows dismissed");
            ensure!(read()? == "next", "Expected next");
        } else {
            for _ in 0..10 {
                if sync(vec![])?.events.iter().any(|e| {
                    e.key == key
                        && matches!(
                            e.value.as_ref().map(|v| &v.item),
                            Some(Item::Action { until: None, .. })
                        )
                }) {
                    println!("LAB Android dismissed");
                    return Ok(());
                }
                std::thread::sleep(Duration::from_secs(1));
            }
            anyhow::bail!("Android action missing");
        }
    }
    unreachable!()
}
