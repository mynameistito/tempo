use super::*;
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JObject, JString, JValue},
};
use std::sync::{Mutex, OnceLock};
struct Host {
    vm: JavaVM,
    activity: GlobalRef,
    zone: Tz,
    boot: String,
}
// A pending pull from the previous group must never overwrite a new enrollment.
pub(super) static ENROLLMENT: Mutex<()> = Mutex::new(());
static HOST: Mutex<Option<Host>> = Mutex::new(None);
static DIR: OnceLock<PathBuf> = OnceLock::new();
#[unsafe(no_mangle)]
extern "system" fn Java_nz_tempo_Main_initTempo(
    mut env: JNIEnv,
    activity: JObject,
    path: JString,
    zone: JString,
    boot: JString,
) {
    let init = || -> anyhow::Result<()> {
        let path: String = env.get_string(&path)?.into();
        DIR.get_or_init(|| PathBuf::from(path));
        let zone: String = env.get_string(&zone)?.into();
        *HOST.lock().unwrap() = Some(Host {
            vm: env.get_java_vm()?,
            activity: env.new_global_ref(activity)?,
            zone: zone.parse().unwrap_or(chrono_tz::Pacific::Auckland),
            boot: env.get_string(&boot)?.into(),
        });
        Ok(())
    };
    if let Err(e) = init() {
        eprintln!("Android setup failed: {e}")
    }
}
pub fn dir() -> PathBuf {
    DIR.get().expect("application storage").clone()
}
pub fn zone() -> Tz {
    HOST.lock().unwrap().as_ref().unwrap().zone
}
pub fn moment(device: &str) -> Moment {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut t) };
    Moment {
        utc: Utc::now().timestamp_millis(),
        tick: t.tv_sec * 1000 + t.tv_nsec / 1000000,
        device: device.into(),
        boot: HOST.lock().unwrap().as_ref().unwrap().boot.clone(),
    }
}
pub fn bridge(command: &str) -> anyhow::Result<String> {
    let guard = HOST.lock().unwrap();
    let h = guard.as_ref().unwrap();
    let mut env = h.vm.attach_current_thread()?;
    env.with_local_frame(8, |env| {
        let s = env.new_string(command)?;
        let result = env.call_method(
            &h.activity,
            "bridge",
            "(Ljava/lang/String;)Ljava/lang/String;",
            &[JValue::Object(&s)],
        );
        if env.exception_check()? {
            env.exception_clear()?;
            anyhow::bail!("Android refused that request")
        }
        let value = JString::from(result?.l()?);
        Ok(env.get_string(&value)?.into())
    })
}
pub fn schedule(db: &Db, rings: &[Ring]) -> anyhow::Result<()> {
    let ack = bridge(&payload(&db.all()?, rings))?;
    db.set("ack", &ack)?;
    Ok(())
}

fn payload(events: &[Event], rings: &[Ring]) -> String {
    let actions: Vec<_> = events
        .iter()
        .filter_map(|e| {
            if let Item::Action {
                occurrence,
                count,
                until,
            } = &e.value.as_ref()?.item
            {
                Some(serde_json::json!({"occurrence":occurrence,"count":count,"until":until}))
            } else {
                None
            }
        })
        .collect();
    let all = events
        .iter()
        .any(|e| matches!(&e.value,Some(Entry{item:Item::Preferences(p),..})if p.all));
    serde_json::json!({"rings":rings,"actions":actions,"all":all}).to_string()
}
fn save_actions(db: &Db, pending: &str) -> anyhow::Result<()> {
    #[derive(serde::Deserialize)]
    struct Action {
        occurrence: String,
        count: u32,
        until: i64,
    }
    let batch: Vec<Action> = serde_json::from_str(pending)?;
    for a in batch {
        let key = format!("action-{}-{}", a.occurrence, a.count);
        if !db.all()?.iter().any(|e| e.key == key) {
            let v = Entry {
                label: String::new(),
                targets: vec![],
                sound: Sound::default(),
                item: Item::Action {
                    occurrence: a.occurrence,
                    count: a.count,
                    until: (a.until > 0).then_some(a.until),
                },
            };
            db.save(&Event {
                id: id(),
                key,
                parent: String::new(),
                value: Some(v),
            })?;
        }
    }
    Ok(())
}
impl State {
    pub fn consume_actions(&mut self) -> anyhow::Result<()> {
        if self.layout.devices {
            let result = bridge("scanResult")?;
            match result.as_str() {
                "" => (),
                "invalid" | "unavailable" => {
                    self.message =
                        "Scan unavailable or invalid. Enter the pairing code manually.".into()
                }
                _ => {
                    self.fields[5] = TextEdit::new(result).secure();
                    self.message = "Code scanned. Tap Pair device to confirm.".into();
                }
            }
        }
        let pending = bridge("actions")?;
        if pending != "[]" {
            save_actions(&self.db, &pending)?;
            bridge("clear")?;
            self.refresh()?;
            self.connect("")?;
        }
        if self.rev != self.db.get("rev")? {
            self.refresh()?;
        }
        Ok(())
    }
}
#[unsafe(no_mangle)]
extern "system" fn Java_nz_tempo_Refresh_sync(
    mut env: JNIEnv,
    worker: JObject,
    path: JString,
    zone: JString,
    boot: JString,
    actions: JString,
) -> u8 {
    let run = || -> anyhow::Result<()> {
        let path: String = env.get_string(&path)?.into();
        let zone: String = env.get_string(&zone)?.into();
        let boot: String = env.get_string(&boot)?.into();
        let actions: String = env.get_string(&actions)?.into();
        let db = Db::open(PathBuf::from(path).join("tempo.sqlite"))?;
        let slot = db.get("credential_slot")?;
        let url = db.get("url")?;
        if url.is_empty() {
            return Ok(());
        }
        let device = db.get("device")?;
        let mut invoke = |method: &str, input: &str| -> anyhow::Result<String> {
            let value = env.new_string(input)?;
            let result = env
                .call_method(
                    &worker,
                    method,
                    "(Ljava/lang/String;)Ljava/lang/String;",
                    &[JValue::Object(&value)],
                )?
                .l()?;
            Ok(env.get_string(&JString::from(result))?.into())
        };
        let token = invoke("token", &format!("nz.tempo/{url}/{device}{slot}"))?;
        let push = invoke("pushToken", "")?;
        save_actions(&db, &actions)?;
        for _ in 0..4 {
            let before = db.get("ack")?;
            let data = serde_json::json!({"v":1,"command":"sync","push":push,"device":device,"input":"","name":"Android","cursor":db.get("rev")?.parse::<i64>().unwrap_or(0),"operations":db.queue()?,"ack":serde_json::from_str::<serde_json::Value>(&before).unwrap_or(serde_json::json!({}))});
            if db.get("credential_slot")? != slot {
                return Ok(());
            }
            let reply: sync::Reply = serde_json::from_value(sync::send(&url, &token, data)?)?;
            let enrollment = ENROLLMENT
                .lock()
                .map_err(|_| anyhow::anyhow!("Enrollment unavailable"))?;
            if db.get("credential_slot")? != slot {
                return Ok(());
            }
            db.merge(reply.rev, reply.full, &reply.events, &reply.acked)?;
            db.set("devices", &serde_json::to_string(&reply.devices)?)?;
            db.set("last", &Utc::now().to_rfc3339())?;
            let events = db.all()?;
            let mut t = libc::timespec {
                tv_sec: 0,
                tv_nsec: 0,
            };
            unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut t) };
            let now = Moment {
                device: device.clone(),
                boot: boot.clone(),
                tick: t.tv_sec * 1000 + t.tv_nsec / 1000000,
                utc: Utc::now().timestamp_millis(),
            };
            let rings = plan(
                &events,
                &now,
                zone.parse().unwrap_or(chrono_tz::Pacific::Auckland),
                now.utc,
            );
            drop(enrollment);
            let ack = invoke("applyPlan", &payload(&events, &rings))?;
            if db.get("credential_slot")? != slot {
                return Ok(());
            }
            db.set("ack", &ack)?;
            if ack == before && db.queue()?.is_empty() {
                return Ok(());
            }
        }
        anyhow::bail!("More work pending")
    };
    let mut run = run;
    let result = run();
    if result.is_err() {
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        return 0;
    }
    1
}
