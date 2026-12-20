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
    gateway: String,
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
    busy: bool,
    again: bool,
    retry: Option<Instant>,
    backoff: u64,
    dirty: Arc<AtomicBool>,
    socket: Arc<AtomicBool>,
    offset: tempo_domain::Offset,
}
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
pub(crate) fn send(url: &str, token: &str, body: Value) -> anyhow::Result<Value> {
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
    let mut req = agent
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
    pub fn request(
        &mut self,
        db: &Db,
        cmd: &str,
        address: &str,
        input: &str,
        gateway: &str,
    ) -> anyhow::Result<()> {
        if self.busy {
            anyhow::ensure!(cmd.is_empty(), "Sync in progress");
            self.again = true;
            return Ok(());
        }
        let pairing = cmd == "join";
        let url = if pairing {
            address.trim().trim_end_matches('/').to_string()
        } else {
            db.get("url")?
        };
        if url.is_empty() && !pairing {
            return Ok(());
        }
        anyhow::ensure!(
            url.starts_with("https://") && !url[8..].contains(['@', '?', '#', '/']),
            "Enter the HTTPS Worker origin"
        );
        let device = db.get("device")?;
        #[cfg(windows)]
        let vault = Credentials::system();
        let service = format!("nz.tempo/{url}/{device}");
        let token = if pairing {
            anyhow::ensure!(db.get("url")?.is_empty(), "Already paired");
            if url == ORIGIN {
                let packed = format!("{gateway}|");
                credentials(&url, &packed)?;
                packed
            } else {
                anyhow::ensure!(gateway.is_empty(), "Use your personal origin for Access");
                String::new()
            }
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
        self.busy = true;
        self.status = "Syncing…".into();
        std::thread::spawn(move || {
            let sent = Utc::now().timestamp_millis();
            let result = send(&url, &token, data).ok().map(|payload| Response {
                payload,
                url: url.clone(),
                command,
                gateway: if pairing {
                    token.clone()
                } else {
                    String::new()
                },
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
                "join" => {
                    let token = r.payload["token"]
                        .as_str()
                        .ok_or_else(|| anyhow::anyhow!("Pairing failed"))?;
                    let token = format!("{}{token}", r.gateway);
                    #[cfg(target_os = "android")]
                    {
                        native::bridge(&format!(
                            "saveCredential:{}",
                            json!({"id":format!("nz.tempo/{}/{}",r.url,self.now.device),"token":token})
                        ))?;
                        native::bridge("paired")?;
                    }
                    #[cfg(windows)]
                    Credentials::system().write(
                        &format!("nz.tempo/{}/{}", r.url, self.now.device),
                        "device",
                        token.as_bytes(),
                    )?;
                    self.db.set("url", &r.url)?;
                    self.fields[5].clear();
                    self.fields[6].clear();
                    n.again = true;
                }
                "invite" => {
                    n.expires = self.now.utc + 300000;
                    n.code = r.payload["code"].as_str().unwrap_or_default().to_string()
                }
                "sync" => {
                    let reply: Reply = serde_json::from_value(r.payload)?;
                    let before = self.db.get("ack")?;
                    self.db
                        .merge(reply.rev, reply.full, &reply.events, &reply.acked)?;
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

pub fn socket_session(url: String, token: String, wake: impl Fn()) -> anyhow::Result<()> {
    let mut req = format!("{}/live", url.replacen("https:", "wss:", 1)).into_client_request()?;
    let (token, gateway) = credentials(&url, &token)?;
    if let Some((id, key)) = gateway {
        req.headers_mut().insert("cf-access-client-id", id.parse()?);
        req.headers_mut()
            .insert("cf-access-client-secret", key.parse()?);
    }
    req.headers_mut()
        .insert("authorization", format!("Bearer {token}").parse()?);
    let (mut ws, _) = tungstenite::client::connect_with_config(req, None, 0)?;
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
