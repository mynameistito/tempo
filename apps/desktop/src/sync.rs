mod private;
use super::*;
#[cfg(windows)]
use rune::credentials::Credentials;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::Instant;
use tungstenite::client::IntoClientRequest;
#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub seen: i64,
    pub revoked: i64,
    pub ack: BTreeMap<String, i64>,
    pub cursor: i64,
}
#[derive(Deserialize)]
pub(crate) struct Reply {
    pub(crate) events: Vec<Event>,
    pub(crate) acked: Vec<String>,
    pub(crate) rev: i64,
    pub(crate) full: bool,
    pub(crate) devices: Vec<Device>,
    server: i64,
    conflicts: usize,
}
struct Response {
    payload: Value,
    url: String,
    command: String,

    sent: Ms,
    received: Ms,
}
pub struct Network {
    pub connected: bool,
    pub status: String,
    pub code: String,
    pub expires: Ms,
    tx: mpsc::Sender<Option<Response>>,
    rx: mpsc::Receiver<Option<Response>>,
    action: String,
    busy: bool,
    again: bool,
    retry: Option<Instant>,
    backoff: u64,
    dirty: Arc<AtomicBool>,
    socket: Arc<AtomicBool>,
    offset: tempo_domain::Offset,
}
pub const PUBLIC: &str = "https://tempo-clock.mynameistito.workers.dev/v2";
pub const ORIGIN: &str = "https://tempo-clock.mynameistito.workers.dev";
fn credentials<'a>(
    url: &str,
    packed: &'a str,
) -> anyhow::Result<(&'a str, Option<(&'a str, &'a str)>)> {
    let Some((gateway, bearer)) = packed.split_once('|') else {
        return Ok((packed, None));
    };
    anyhow::ensure!(
        url == ORIGIN,
        "Access login is restricted to your Tempo Worker"
    );
    let (id, key) = gateway
        .split_once(':')
        .ok_or_else(|| anyhow::anyhow!("Paste the Tempo Access Gateway credential"))?;
    anyhow::ensure!(
        id.ends_with(".access") && !key.is_empty() && !gateway.contains(['\r', '\n']),
        "Invalid Access gateway credential"
    );
    Ok((bearer, Some((id, key))))
}
fn agent() -> anyhow::Result<ureq::Agent> {
    // Select the single compiled rustls provider before ureq creates a TLS connector.
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let installed = rustls::crypto::aws_lc_rs::default_provider().install_default();
        anyhow::ensure!(
            installed.is_ok() || rustls::crypto::CryptoProvider::get_default().is_some(),
            "TLS provider unavailable"
        );
    }
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .max_redirects(0)
        .build()
        .new_agent();
    Ok(agent)
}
pub(crate) fn send(url: &str, token: &str, body: Value) -> anyhow::Result<Value> {
    if url.ends_with("/v2") {
        return private::exchange(url, token, body);
    }
    let mut req = agent()?
        .post(format!("{url}/v1"))
        .header("Content-Type", "application/json");
    let (token, gateway) = credentials(url, token)?;
    if let Some((id, key)) = gateway {
        req = req
            .header("CF-Access-Client-Id", id)
            .header("CF-Access-Client-Secret", key);
    }
    if !token.is_empty() {
        req = req.header("authorization", format!("Bearer {token}"))
    }
    Ok(req.send_json(&body)?.body_mut().read_json()?)
}
fn listen(url: String, token: String, dirty: Arc<AtomicBool>, socket: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let listen_once = || socket_session(url, token, || dirty.store(true, Ordering::Release));
        if listen_once().is_err() {
            eprintln!("Live connection unavailable")
        }
        socket.store(false, Ordering::Release);
    });
}
impl Network {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            connected: false,
            status: "Local only".into(),
            code: String::new(),
            expires: 0,
            tx,
            rx,
            busy: false,
            action: String::new(),
            again: false,
            retry: None,
            backoff: 1,
            dirty: Arc::default(),
            socket: Arc::default(),
            offset: tempo_domain::Offset::default(),
        }
    }
    pub fn pending(&self) -> bool {
        self.busy
    }
    pub fn ready(&self) -> bool {
        self.busy || self.dirty.load(Ordering::Acquire)
    }
    pub fn request(&mut self, db: &Db, cmd: &str, input: &str) -> anyhow::Result<()> {
        if self.busy {
            anyhow::ensure!(cmd.is_empty(), "Sync in progress");
            self.again = true;
            return Ok(());
        }
        let pairing = matches!(cmd, "join" | "create");
        let existing = db.get("url")?;
        let url = if pairing {
            PUBLIC.to_string()
        } else {
            existing.clone()
        };
        if url.is_empty() {
            return Ok(());
        }
        anyhow::ensure!(
            url == PUBLIC
                || url == ORIGIN
                || (url.starts_with("https://") && !url[8..].contains(['@', '?', '#', '/'])),
            "Invalid sync endpoint"
        );
        let device = db.get("device")?;
        #[cfg(windows)]
        let vault = Credentials::system();
        let service = format!("nz.tempo/{url}/{device}{}", db.get("credential_slot")?);
        let token = if pairing {
            anyhow::ensure!(
                existing.is_empty()
                    || existing == ORIGIN
                    || (cfg!(target_os = "android") && existing == PUBLIC && cmd == "join"),
                "Already paired"
            );
            String::new()
        } else {
            #[cfg(target_os = "android")]
            {
                native::bridge(&format!("readCredential:{service}"))?
            }
            #[cfg(windows)]
            {
                let value = vault
                    .read(&service)?
                    .ok_or_else(|| anyhow::anyhow!("Device credential unavailable"))?;
                String::from_utf8(value.secret().to_vec())?
            }
        };
        let ack = serde_json::from_str::<Value>(&db.get("ack")?).unwrap_or(json!({}));
        let command = if cmd.is_empty() { "sync" } else { cmd }.to_string();
        let mut data = json!({"v":1,"command":command,"device":device,"input":input,"name":if cfg!(windows){"Windows"}else{"Android"},"cursor":0,"operations":[],"ack":{}});
        if command == "sync" {
            data["cursor"] = json!(db.get("rev")?.parse::<i64>().unwrap_or(0));
            data["operations"] = serde_json::to_value(db.queue()?)?;
            data["ack"] = ack;
        }
        let tx = self.tx.clone();
        let dirty = self.dirty.clone();
        let socket = self.socket.clone();
        self.action = command.clone();
        self.busy = true;
        self.status = "Syncing…".into();
        std::thread::spawn(move || {
            let sent = Utc::now().timestamp_millis();
            let result = send(&url, &token, data).ok().map(|payload| Response {
                payload,
                url: url.clone(),
                command,
                sent,
                received: Utc::now().timestamp_millis(),
            });
            if result.is_some() && !pairing && !socket.swap(true, Ordering::AcqRel) {
                listen(url, token, dirty, socket)
            }
            if tx.send(result).is_err() {
                eprintln!("Sync window closed")
            }
        });
        Ok(())
    }
}
impl State {
    pub fn sync_tick(&mut self) -> anyhow::Result<()> {
        let n = &mut self.network;
        if let Ok(result) = n.rx.try_recv() {
            n.busy = false;
            let Some(r) = result else {
                n.connected = false;
                if n.action != "sync" {
                    n.status = "Request failed".into();
                    self.message=match n.action.as_str(){"join"=>"Could not pair. Check the code, expiry and connection.","revoke"=>"Check the device list before retrying. Get a new recovery key if revocation succeeded.","create"=>"Could not enable sync. Check your connection or try later.",_=>"Request failed. Check your connection and try again."}.into();
                    return Ok(());
                }
                n.status = "Offline • check connection or pairing".into();
                n.retry = Some(
                    Instant::now()
                        + Duration::from_millis(
                            n.backoff * 1000 + Utc::now().timestamp_subsec_millis() as u64,
                        ),
                );
                n.backoff = (n.backoff * 2).min(120);
                return Ok(());
            };
            n.connected = true;
            n.backoff = 1;
            n.status = "Connected".into();
            n.retry = Some(
                Instant::now()
                    + Duration::from_secs(if n.socket.load(Ordering::Acquire) {
                        600
                    } else {
                        60
                    }),
            );
            match r.command.as_str() {
                "join" | "create" => {
                    let token = r.payload["token"]
                        .as_str()
                        .ok_or_else(|| anyhow::anyhow!("Pairing failed"))?;

                    #[cfg(target_os = "android")]
                    {
                        let slot = format!("/{}", id());
                        native::bridge(&format!(
                            "saveCredential:{}",
                            json!({"id":format!("nz.tempo/{}/{}{slot}",r.url,self.now.device),"token":token})
                        ))?;
                        let enrollment = native::ENROLLMENT
                            .lock()
                            .map_err(|_| anyhow::anyhow!("Enrollment unavailable"))?;
                        self.db.begin_group_in_slot(&r.url, &slot)?;
                        drop(enrollment);
                        native::bridge("paired")?;
                    }
                    #[cfg(windows)]
                    Credentials::system().write(
                        &format!("nz.tempo/{}/{}", r.url, self.now.device),
                        "device",
                        token.as_bytes(),
                    )?;
                    #[cfg(windows)]
                    self.db.begin_group(&r.url)?;
                    self.expanded.clear();
                    self.devices.clear();
                    n.code.clear();
                    n.socket = Arc::default();
                    if r.command == "create" {
                        n.code = r.payload["code"].as_str().unwrap_or_default().to_owned();
                        n.expires = self.now.utc + 300000;
                    }
                    self.message = if r.command == "create" {
                        "Sync enabled. Save the recovery key below."
                    } else {
                        "Device paired"
                    }
                    .into();
                    self.fields[5].clear();
                    self.fields[6].clear();
                    n.again = true;
                }
                "invite" | "recovery" | "revoke" => {
                    n.again = true;
                    n.expires = self.now.utc + 300000;
                    n.code = r.payload["code"].as_str().unwrap_or_default().to_string()
                }
                "sync" => {
                    let reply: Reply = serde_json::from_value(r.payload)?;
                    let before = self.db.get("ack")?;
                    self.db
                        .merge(reply.rev, reply.full, &reply.events, &reply.acked)?;
                    if n.code.starts_with('P')
                        && reply.devices.iter().any(|device| {
                            device.revoked == 0
                                && device.id != self.now.device
                                && !self.devices.iter().any(|old| old.id == device.id)
                        })
                    {
                        n.code.clear();
                        self.message = "Device paired".into();
                    }
                    self.db
                        .set("devices", &serde_json::to_string(&reply.devices)?)?;
                    self.db.set("last", &Utc::now().to_rfc3339())?;
                    if let Some(ms) = n.offset.observe(r.sent, reply.server, r.received) {
                        self.db.set("offset", &ms.to_string())?
                    }
                    if reply.conflicts > 0 {
                        self.message = format!(
                            "{} changes conflicted. Review synced state.",
                            reply.conflicts
                        )
                    }
                    self.refresh()?;
                    if !reply.events.is_empty() || reply.full {
                        self.reconcile()?
                    }
                    self.network.again |=
                        before != self.db.get("ack")? || !self.db.queue()?.is_empty();
                }
                _ => n.again = true,
            }
        }
        let n = &mut self.network;
        if !n.busy
            && (std::mem::take(&mut n.again)
                || n.dirty.swap(false, Ordering::AcqRel)
                || n.retry.is_some_and(|t| t <= Instant::now()))
        {
            n.retry = None;
            self.connect("")?;
        }
        Ok(())
    }
}

pub(super) fn open_socket(
    url: &str,
    token: &str,
) -> anyhow::Result<tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>>
{
    // Direct Boot can start the ringing process before the first HTTP request.
    agent()?;
    let live = if url.ends_with("/v2") {
        url.to_owned()
    } else {
        format!("{url}/live")
    };
    let mut req = live.replacen("https:", "wss:", 1).into_client_request()?;
    let identity = if url.ends_with("/v2") {
        Some(serde_json::from_str::<private::Identity>(token)?)
    } else {
        None
    };
    if let Some(i) = &identity {
        req.headers_mut().insert("x-tempo-group", i.group.parse()?);
    }
    let token = identity.as_ref().map(|i| i.auth.as_str()).unwrap_or(token);
    let (token, gateway) = credentials(url, token)?;
    if let Some((id, key)) = gateway {
        req.headers_mut().insert("cf-access-client-id", id.parse()?);
        req.headers_mut()
            .insert("cf-access-client-secret", key.parse()?);
    }
    req.headers_mut()
        .insert("authorization", format!("Bearer {token}").parse()?);
    let (ws, _) = tungstenite::client::connect_with_config(req, None, 0)?;
    Ok(ws)
}

pub fn socket_session(url: String, token: String, wake: impl Fn()) -> anyhow::Result<()> {
    let mut ws = open_socket(&url, &token)?;
    wake();
    loop {
        let msg = ws.read()?;
        if msg.is_close() {
            break;
        }
        if msg.is_text() {
            wake()
        }
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn enroll_windows() -> anyhow::Result<()> {
    let db = open()?;
    let device = db.get("device")?;
    let url = db.get("url")?;
    anyhow::ensure!(url.is_empty() || url == ORIGIN, "Another account is paired");
    let service = format!("nz.tempo/{ORIGIN}/{device}");
    let vault = Credentials::system();
    let packed = if let Some(value) = vault.read(&service)? {
        String::from_utf8(value.secret().to_vec())?
    } else {
        anyhow::ensure!(url.is_empty(), "Missing device credential");
        let access = std::env::var("TEMPO_ACCESS")?;
        let code = std::env::var("TEMPO_BOOTSTRAP")?;
        let join = json!({"v":1,"command":"join","device":device,"input":code,"name":"Windows","cursor":0,"operations":[],"ack":{}});
        let reply = send(ORIGIN, &format!("{access}|"), join)?;
        let token = reply["token"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("Enrollment failed"))?;
        let value = format!("{access}|{token}");
        vault.write(&service, "device", value.as_bytes())?;
        value
    };
    db.set("url", ORIGIN)?;
    let req = json!({"v":1,"command":"sync","device":device,"input":"","name":"Windows","cursor":0,"operations":[],"ack":serde_json::from_str::<Value>(&db.get("ack")?).unwrap_or(json!({}))});
    let reply: Reply = serde_json::from_value(send(ORIGIN, &packed, req)?)?;
    anyhow::ensure!(
        reply
            .devices
            .iter()
            .any(|d| d.id == device && d.revoked == 0),
        "Unconfirmed device"
    );
    db.merge(reply.rev, reply.full, &reply.events, &reply.acked)?;
    db.set("devices", &serde_json::to_string(&reply.devices)?)?;
    db.set("last", &Utc::now().to_rfc3339())?;
    Ok(())
}

// Operator-only upgrade of a single-device v1 installation. Never emit the recovery key.
#[cfg(windows)]
pub(super) fn migrate_personal() -> anyhow::Result<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let db = open()?;
    let vault = std::env::var("TEMPO_RECOVERY_VAULT")?;
    let account = std::env::var("TEMPO_RECOVERY_ACCOUNT")?;
    let device = db.get("device")?;
    anyhow::ensure!(
        db.get("url")? == ORIGIN && db.queue()?.is_empty(),
        "Sync the original installation first"
    );
    let devices: Vec<Device> = serde_json::from_str(&db.get("devices")?)?;
    anyhow::ensure!(
        devices.iter().filter(|d| d.revoked == 0).count() == 1
            && devices.iter().any(|d| d.id == device && d.revoked == 0),
        "Expected a single legacy device"
    );
    let service = format!("nz.tempo/{PUBLIC}/{device}");
    let credentials = Credentials::system();
    anyhow::ensure!(
        credentials.read(&service)?.is_none(),
        "Credential already exists"
    );
    let enrolled = send(
        PUBLIC,
        "",
        json!({"device":device,"command":"create","name":"Windows"}),
    )?;
    let mut save = Command::new("2password.exe")
        .args([
            "create",
            "api-credential",
            "--title",
            "Tempo Personal Recovery",
            "--vault",
            &vault,
            "--account",
            &account,
            "--stdin",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    save.stdin
        .take()
        .ok_or_else(|| anyhow::anyhow!("No input"))?
        .write_all(
            enrolled["code"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("Recovery unavailable"))?
                .as_bytes(),
        )?;
    let result = save.wait_with_output()?;
    anyhow::ensure!(
        result.status.success()
            && serde_json::from_slice::<Value>(&result.stdout)?["verified"] == true,
        "Check the vault before proceeding"
    );
    let token = enrolled["token"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Enrollment incomplete"))?;
    credentials.write(&service, "device", token.as_bytes())?;
    db.begin_group(PUBLIC)?;
    println!("Verified recovery backup and encrypted enrollment");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn access_is_bound_to_the_personal_worker() {
        let packed = "test.access:gateway|device";
        assert_eq!(
            credentials(ORIGIN, packed).unwrap(),
            ("device", Some(("test.access", "gateway")))
        );
        assert!(credentials("https://elsewhere.invalid", packed).is_err());
        assert!(credentials(ORIGIN, "bad|token").is_err());
        assert_eq!(
            credentials("http://127.0.0.1", "device").unwrap(),
            ("device", None)
        );
    }
}
