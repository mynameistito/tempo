use super::*;
use serde_json::{Value, json};
use std::time::Instant;
struct Client {
    db: Db,
    name: String,
    base: String,
    token: String,
}
impl Client {
    fn new(base: &str, name: &str) -> Self {
        let path = PathBuf::from(std::env::var("TEMPO_TEST_HOME").unwrap()).join(name);
        let db = Db::open(path).unwrap();
        let token = db.get("test-token").unwrap();
        Self {
            base: base.into(),
            name: name.into(),
            db,
            token,
        }
    }
    fn request(&self, cmd: &str, input: &str) -> anyhow::Result<Value> {
        let body = json!({"device":self.name,"v":1,"command":cmd,"input":input,"name":self.name,"cursor":self.db.get("rev")?.parse::<i64>().unwrap_or(0),"operations":self.db.queue()?,"ack":serde_json::from_str::<Value>(&self.db.get("ack")?).unwrap_or(json!({}))});
        sync::send(&self.base, &self.token, body)
    }
    fn join(&mut self, code: &str) {
        let token = self.request("join", code).unwrap()["token"]
            .as_str()
            .unwrap()
            .to_owned();
        self.db.set("test-token", &token).unwrap();
        self.token = token
    }
    fn pull(&self) -> sync::Reply {
        let r: sync::Reply = serde_json::from_value(self.request("sync", "").unwrap()).unwrap();
        self.db.merge(r.rev, r.full, &r.events, &r.acked).unwrap();
        r
    }
    fn change(&self, key: &str, item: Item) {
        let parent = self
            .db
            .all()
            .unwrap()
            .into_iter()
            .find(|e| e.key == key)
            .map(|e| e.id)
            .unwrap_or_default();
        self.db
            .save(&Event {
                id: id(),
                key: key.into(),
                parent,
                value: Some(Entry {
                    label: key.into(),
                    sound: Sound::default(),
                    targets: vec![],
                    item,
                }),
            })
            .unwrap()
    }
    fn session(&self, key: &str) -> Session {
        let v = self
            .db
            .all()
            .unwrap()
            .into_iter()
            .find(|e| e.key == key)
            .unwrap()
            .value
            .unwrap();
        let Item::Session(t) = v.item else {
            panic!("Expected a session")
        };
        t
    }
}
#[test]
#[ignore = "requires tests/workerd.mjs to create isolated workerd storage"]
fn workerd_clients() {
    let base = std::env::var("TEMPO_TEST_ORIGIN").unwrap();
    assert!(base.starts_with("http://127.0.0.1:"));
    let mut desktop = Client::new(&base, "desktop");
    let mut phone = Client::new(&base, "phone");
    if std::env::var("TEMPO_PHASE").unwrap() == "recover" {
        desktop.db.set("rev", "0").unwrap();
        assert_eq!(desktop.pull().events.len(), 4);
        assert!(desktop.db.all().unwrap().iter().any(|e|matches!(&e.value,Some(Entry{item:Item::Preferences(p),..})if p.theme==1&&p.recent==[90000]&&p.presets==[150000])));
        phone.pull();
        assert_eq!(desktop.session("stopwatch").laps.len(), 1);
        recovery_scenarios(&desktop, &phone);
        desktop.request("revoke", "phone").unwrap();
        assert!(phone.request("sync", "").is_err());
        return;
    }
    desktop.join(&std::env::var("TEMPO_TEST_CODE").unwrap());
    phone.join(
        desktop.request("invite", "").unwrap()["code"]
            .as_str()
            .unwrap(),
    );
    let preferences = Preferences {
        theme: 1,
        accent: 3,
        recent: vec![90000],
        presets: vec![150000],
        analogue: true,
        ..Preferences::default()
    };
    phone.change("prefs", Item::Preferences(preferences.clone()));
    phone.pull();
    desktop.pull();
    assert!(
        desktop.db.all().unwrap().iter().any(
            |e| matches!(&e.value,Some(Entry{item:Item::Preferences(p),..})if p==&preferences)
        )
    );
    let d = native::moment("desktop");
    let a = Alarm {
        minute: 420,
        days: 31,
        date: None,
        zone: "Pacific/Auckland".into(),
        enabled: true,
        after: d.utc,
    };
    desktop.change("wake", Item::Alarm(a));
    let first = desktop.pull();
    assert!(first.devices.iter().all(|d| d.ack.is_empty()));
    let alarm = phone
        .pull()
        .events
        .into_iter()
        .find(|e| e.key == "wake")
        .unwrap();
    let r = alarm
        .schedule(
            &native::moment("phone"),
            chrono_tz::Pacific::Auckland,
            d.utc,
        )
        .unwrap();
    phone
        .db
        .set("ack", &json!({r.version.clone():-1}).to_string())
        .unwrap();
    phone.pull();
    assert!(
        desktop
            .pull()
            .devices
            .iter()
            .any(|d| d.id == "phone" && d.ack.get(&alarm.id) == Some(&-1))
    );
    phone
        .db
        .set("ack", &json!({r.version:r.at}).to_string())
        .unwrap();
    phone.pull();
    assert!(
        desktop
            .pull()
            .devices
            .iter()
            .any(|d| d.id == "phone" && d.ack.get(&alarm.id) == Some(&r.at))
    );
    let mut t = Session {
        duration: Some(30000),
        ..Session::default()
    };
    t.apply(Command::Start, &native::moment("phone"));
    phone.change("timer", Item::Session(t));
    phone.pull();
    desktop.pull();
    let mut t = desktop.session("timer");
    assert!(t.apply(Command::Pause, &native::moment("desktop")));
    desktop.change("timer", Item::Session(t));
    desktop.pull();
    phone.pull();
    let mut t = phone.session("timer");
    assert!(t.apply(Command::Start, &native::moment("phone")));
    phone.change("timer", Item::Session(t));
    phone.pull();
    desktop.pull();
    assert!(desktop.session("timer").running());
    let mut w = Session::default();
    w.apply(Command::Start, &native::moment("desktop"));
    desktop.change("stopwatch", Item::Session(w));
    let start = Instant::now();
    desktop.pull();
    phone.pull();
    let elapsed = start.elapsed();
    let mut w = phone.session("stopwatch");
    let skew = (w.total(&native::moment("phone"))
        - desktop
            .session("stopwatch")
            .total(&native::moment("desktop")))
    .abs();
    println!("Loopback push + pull {elapsed:?}, displayed difference {skew} ms");
    assert!(skew < 100);
    w.apply(Command::Lap, &native::moment("phone"));
    phone.change("stopwatch", Item::Session(w));
    phone.pull();
    desktop.pull();
    assert_eq!(desktop.session("stopwatch"), phone.session("stopwatch"))
}

fn recovery_scenarios(desktop: &Client, phone: &Client) {
    // The desktop stays offline until after the phone's dismiss. A stale
    // snooze must not override it or change the following occurrence.
    let mut now = native::moment("desktop");
    let zone = chrono_tz::Pacific::Auckland;
    let event = desktop
        .db
        .all()
        .unwrap()
        .into_iter()
        .find(|e| e.key == "wake")
        .unwrap();
    let ring = event.schedule(&now, zone, now.utc).unwrap();
    now.utc = ring.at;
    let key = format!("action-{}-0", ring.occurrence);
    let action = |until| Item::Action {
        occurrence: ring.occurrence.clone(),
        count: 0,
        until,
    };
    phone.change(&key, action(None));
    phone.pull();
    desktop.change(&key, action(Some(now.utc + 300000)));
    desktop.pull();
    let events = desktop.db.all().unwrap();
    assert!(
        !plan(&events, &now, zone, now.utc - 1)
            .iter()
            .any(|r| r.key == "wake")
    );
    let next = plan(&events, &now, zone, now.utc)
        .into_iter()
        .find(|r| r.key == "wake")
        .unwrap();
    assert_ne!(next.occurrence, ring.occurrence);

    // Two independent changes from the same version while disconnected.
    let mut old = phone.session("stopwatch");
    let mut reset = desktop.session("stopwatch");
    assert!(reset.apply(Command::Reset, &now));
    desktop.change("stopwatch", Item::Session(reset.clone()));
    assert!(old.apply(Command::Lap, &native::moment("phone")));
    phone.change("stopwatch", Item::Session(old));
    desktop.pull();
    phone.pull();
    assert_eq!(phone.session("stopwatch"), reset);

    // Keep the phone disconnected for longer than the entire change log.
    // The next successful HTTPS pull must recover even with every hint lost.
    for _ in 0..33 {
        for _ in 0..32 {
            reset.apply(Command::Reset, &now);
            desktop.change("stopwatch", Item::Session(reset.clone()));
        }
        let batch = desktop.pull();
        assert_eq!(batch.acked.len(), 32);
    }
    assert!(phone.pull().full);
    assert_eq!(phone.session("stopwatch"), reset);
    assert!(phone.db.queue().unwrap().is_empty());
    assert!(desktop.db.queue().unwrap().is_empty());
    println!("Recovered after 1,056 changes without a hint, conflicting actions and offline reset");
}
