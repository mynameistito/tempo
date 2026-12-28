use chrono::{TimeZone, Utc};
use chrono_tz::Tz;
use rune::{
    AppSpec, Color, Cx, El, TextEdit, TextStyle, Tx, col, el, oklch, row, text, text_input,
};
use std::{collections::BTreeMap, path::PathBuf, time::Duration};
use tempo_domain::{store::Db, *};
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "android", path = "android.rs")]
mod native;
mod sync;
mod ui;
fn open() -> anyhow::Result<Db> {
    std::fs::create_dir_all(native::dir())?;
    Ok(Db::open(native::dir().join("tempo.sqlite"))?)
}
fn plan(events: &[Event], now: &Moment, zone: Tz, from: i64) -> Vec<Ring> {
    let mut out = vec![];
    for e in events {
        if let Some(mut r) = e.schedule(now, zone, from) {
            let mut keep = true;
            for _ in 0..32 {
                let key = format!("action-{}-{}", r.occurrence, r.count);
                let Some(Item::Action { until, .. }) = events
                    .iter()
                    .find(|x| x.key == key)
                    .and_then(|x| x.value.as_ref())
                    .map(|v| &v.item)
                else {
                    break;
                };
                if let Some(at) = until {
                    r.at = *at;
                    r.count += 1;
                } else {
                    keep = false;
                    break;
                }
            }
            if keep {
                out.push(r)
            }
        }
    }
    out
}
fn headless() -> bool {
    cfg!(test)
        || std::env::args()
            .any(|a| matches!(a.as_str(), "--snap" | "--tree" | "--script" | "--frames"))
}
#[derive(Default)]
struct Form {
    key: String,
    parent: String,
    day: u8,
    sound: Sound,
    targets: Vec<String>,
}
struct State {
    db: Db,
    items: Vec<Event>,
    now: Moment,
    zone: Tz,
    prefs: Preferences,
    expanded: String,
    layout: ui::Layout,
    page: usize,
    undo: Option<Entry>,
    fields: [TextEdit; 7],
    chrome: Option<usize>,
    form: Option<Form>,
    message: String,
    diagnostics: String,
    confirmed: BTreeMap<String, i64>,
    ack: BTreeMap<String, i64>,
    ring: Option<Ring>,
    quit: bool,
    network: sync::Network,
    devices: Vec<sync::Device>,
    #[cfg(windows)]
    external_action: String,
    rev: String,
    offset: Ms,
}
fn init() -> State {
    let db = if headless() {
        Db::open(":memory:").unwrap()
    } else {
        open().expect("Tempo database")
    };
    #[cfg(windows)]
    let mut ring = None;
    #[cfg(not(windows))]
    let ring = None;
    #[cfg(windows)]
    if let Some(path) = std::env::args()
        .nth(2)
        .filter(|_| std::env::args().nth(1).as_deref() == Some("--ring"))
    {
        let r: Ring = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        if let Err(e) = native::play(&r.sound.name) {
            eprintln!("{e}")
        }
        ring = Some(r);
    }
    let device = db.get("device").unwrap();
    let mut s = State {
        items: vec![],
        now: native::moment(&device),
        zone: native::zone(),
        prefs: Preferences::default(),
        expanded: String::new(),
        layout: ui::Layout::default(),
        page: db
            .get("lastPage")
            .ok()
            .and_then(|x| x.parse().ok())
            .filter(|&i| matches!(i, 1..=3))
            .unwrap_or(1),
        undo: None,
        chrome: None,
        fields: std::array::from_fn(|_| TextEdit::new("")),
        form: None,
        message: String::new(),
        diagnostics: String::new(),
        confirmed: BTreeMap::new(),
        ack: BTreeMap::new(),
        ring,
        quit: false,
        network: sync::Network::new(),
        devices: vec![],
        #[cfg(windows)]
        external_action: String::new(),
        rev: String::new(),
        offset: 0,
        db,
    };
    let origin = s.db.get("url").unwrap();
    s.fields[3] = TextEdit::new(if origin.is_empty() {
        sync::ORIGIN
    } else {
        &origin
    });
    s.fields[5] = TextEdit::new("").secure();
    s.fields[6] = TextEdit::new("").secure();
    s.run(|s| {
        s.refresh()?;
        if !headless() && s.ring.is_none() {
            s.reconcile()?;
            #[cfg(windows)]
            if std::env::args().nth(1).as_deref() == Some("--pair-phone")
                && s.db.get("url")? == sync::PUBLIC
            {
                s.navigate(4);
                s.layout.devices = true;
                return s.connect("invite");
            }
            s.connect("")?
        }
        Ok(())
    });
    s
}
impl State {
    fn run(&mut self, f: impl FnOnce(&mut Self) -> anyhow::Result<()>) {
        if !headless() {
            self.now = native::moment(&self.now.device);
            self.now.utc += self.offset;
        }
        self.message.clear();
        if let Err(e) = f(self) {
            self.message = e.to_string()
        }
    }
    fn refresh(&mut self) -> anyhow::Result<()> {
        self.items = self.db.all()?;
        apply_timer_dismissals(&mut self.items);
        self.confirmed = self.db.confirmations()?;
        if let Some(Item::Preferences(p)) = self
            .items
            .iter()
            .find(|x| x.key == "prefs")
            .and_then(|x| x.value.as_ref())
            .map(|x| &x.item)
        {
            self.prefs = p.clone()
        }
        self.ack = serde_json::from_str(&self.db.get("ack")?).unwrap_or_default();
        self.rev = self.db.get("rev")?;
        self.devices = serde_json::from_str(&self.db.get("devices")?).unwrap_or_default();
        self.offset = self.db.get("offset")?.parse().unwrap_or_default();
        Ok(())
    }
    fn reconcile(&mut self) -> anyhow::Result<()> {
        if headless() {
            return Ok(());
        }
        let mut rings = plan(&self.items, &self.now, self.zone, self.now.utc);
        for r in &mut rings {
            if r.alarm.is_none() {
                r.at -= self.offset;
            }
        }
        native::schedule(&self.db, &rings)?;
        self.diagnostics = native::bridge("report")? + &self.db.get("result")?;
        self.ack = serde_json::from_str(&self.db.get("ack")?).unwrap_or_default();
        Ok(())
    }
    fn save(&mut self, key: String, parent: String, value: Option<Entry>) -> anyhow::Result<()> {
        self.db.save(&Event {
            id: id(),
            key,
            parent,
            value,
        })?;
        self.form = None;
        self.refresh()?;
        self.reconcile()?;
        self.connect("")
    }
    fn preference(&mut self) -> anyhow::Result<()> {
        let p = self
            .items
            .iter()
            .find(|e| e.key == "prefs")
            .map(|e| e.id.clone())
            .unwrap_or_default();
        self.save(
            "prefs".into(),
            p,
            Some(Entry {
                label: "Settings".into(),
                sound: Sound::default(),
                targets: vec![],
                item: Item::Preferences(self.prefs.clone()),
            }),
        )
    }
    fn edit(&mut self, e: Option<&Event>) {
        let mut f = Form {
            sound: if self.page == 2 {
                self.prefs.timer_sound.clone()
            } else {
                self.prefs.sound.clone()
            },
            targets: self.prefs.targets.clone(),
            ..Form::default()
        };
        self.fields[0] = TextEdit::new("");
        self.fields[1] = TextEdit::new(if self.page == 1 { "07:00" } else { "00:05:00" });
        self.fields[2] = TextEdit::new("");
        self.fields[4] = TextEdit::new(&self.prefs.zone);
        if let Some(e) = e
            && let Some(v) = &e.value
        {
            f.key = e.key.clone();
            f.parent = e.id.clone();
            f.sound = v.sound.clone();
            f.targets = v.targets.clone();
            self.fields[0] = TextEdit::new(&v.label);
            if let Item::Alarm(a) = &v.item {
                f.day = a.days;
                self.fields[1] =
                    TextEdit::new(format!("{:02}:{:02}", a.minute / 60, a.minute % 60));
                self.fields[2] = TextEdit::new(a.date.map(|d| d.to_string()).unwrap_or_default());
                self.fields[4] = TextEdit::new(&a.zone);
            }
        }
        self.layout.picker = false;
        self.form = Some(f);
    }
    fn submit(&mut self, preset: Option<Ms>) -> anyhow::Result<()> {
        let f = self.form.as_ref().unwrap();
        let parts = self.fields[1]
            .text
            .split(':')
            .map(|s| s.parse::<u32>())
            .collect::<Result<Vec<_>, _>>()?;
        let item = if self.page == 1 {
            anyhow::ensure!(
                parts.len() == 2 && parts[0] < 24 && parts[1] < 60,
                "Use 24-hour HH:MM"
            );
            let zone = self.fields[4].text.trim().to_string();
            anyhow::ensure!(
                zone.is_empty() || zone.parse::<Tz>().is_ok(),
                "Unknown IANA timezone"
            );
            let date = self.fields[2].text.trim();
            let a = Alarm {
                minute: (parts[0] * 60 + parts[1]) as u16,
                days: f.day,
                date: if date.is_empty() {
                    None
                } else {
                    Some(date.parse()?)
                },
                zone,
                enabled: true,
                after: self.now.utc,
            };
            anyhow::ensure!(a.date.is_none() || a.days == 0, "Choose a date or weekdays");
            anyhow::ensure!(
                a.next(self.zone, self.now.utc).is_some(),
                "Choose a future date"
            );
            Item::Alarm(a)
        } else {
            let mut t = Session::default();
            if self.page == 2 {
                anyhow::ensure!(
                    parts.len() == 3 && parts[0] < 100 && parts[1] < 60 && parts[2] < 60,
                    "Use HH:MM:SS"
                );
                t.duration = Some(
                    preset.unwrap_or(i64::from(parts[0] * 3600 + parts[1] * 60 + parts[2]) * 1000),
                );
                anyhow::ensure!(t.duration != Some(0), "Set a positive duration");
            }
            t.apply(Command::Start, &self.now);
            Item::Session(t)
        };
        let duration = match &item {
            Item::Session(t) => t.duration,
            _ => None,
        };
        let label = self.fields[0].text.trim();
        let label = if label.is_empty() {
            ["", "Alarm", "Timer", "Stopwatch"][self.page]
        } else {
            label
        };
        let key = if f.key.is_empty() {
            id()
        } else {
            f.key.clone()
        };
        if self.page == 3 {
            self.layout.selected_watch = key.clone();
        }
        self.save(
            key,
            f.parent.clone(),
            Some(Entry {
                label: label.chars().take(120).collect(),
                item,
                sound: f.sound.clone(),
                targets: f.targets.clone(),
            }),
        )?;
        if let Some(ms) = duration {
            self.prefs.recent.retain(|x| *x != ms);
            self.prefs.recent.insert(0, ms);
            self.prefs.recent.truncate(6);
            self.preference()?;
        }
        Ok(())
    }
    fn command(&mut self, key: &str, action: &str) -> anyhow::Result<()> {
        let Some(e) = self.items.iter().find(|e| e.key == key).cloned() else {
            anyhow::bail!("Item no longer available")
        };
        let Some(mut v) = e.value else {
            anyhow::bail!("Item deleted on another device")
        };
        match action {
            "Dismiss" => {
                let Item::Session(t) = &v.item else {
                    anyhow::bail!("Select a timer")
                };
                anyhow::ensure!(
                    t.running() && t.remaining(&self.now).is_some_and(|ms| ms <= 0),
                    "Timer is no longer ringing"
                );
                self.db.record_action(&t.occurrence(key), 0, None)?;
                self.refresh()?;
                self.reconcile()?;
                return self.connect("");
            }
            "Delete" => {
                self.save(e.key, e.id, None)?;
                self.undo = Some(v);
                return Ok(());
            }
            "Preset" => {
                if let Item::Session(t) = v.item
                    && let Some(d) = t.duration
                {
                    if self.prefs.presets.contains(&d) {
                        self.prefs.presets.retain(|x| *x != d)
                    } else {
                        self.prefs.presets.push(d)
                    }
                    self.preference()?;
                }
                return Ok(());
            }
            "Duplicate" => {
                if let Item::Session(t) = &mut v.item {
                    t.apply(Command::Reset, &self.now);
                }
                if let Item::Alarm(a) = &mut v.item {
                    a.after = self.now.utc;
                }
                return self.save(id(), String::new(), Some(v));
            }
            "CSV" => {
                if let Item::Session(t) = v.item {
                    let path = native::dir().join(format!("{}.csv", e.id));
                    std::fs::write(&path, t.csv())?;
                    self.message = path.display().to_string()
                }
                return Ok(());
            }
            _ => match &mut v.item {
                Item::Alarm(a) => {
                    if action == "Skip" {
                        a.after = a.next(self.zone, self.now.utc).unwrap_or(self.now.utc)
                    } else {
                        a.enabled = !a.enabled || a.next(self.zone, self.now.utc).is_none();
                        a.after = self.now.utc
                    }
                }
                Item::Session(t) => {
                    let cmd = match action {
                        "Start" | "Resume" => Command::Start,
                        "Pause" => Command::Pause,
                        "Restart" => Command::Restart,
                        "Reset" => Command::Reset,
                        "Lap" => Command::Lap,
                        "+30s" => Command::Adjust(30000),
                        "+1m" => Command::Adjust(60000),
                        _ => Command::Adjust(-30000),
                    };
                    anyhow::ensure!(t.apply(cmd, &self.now), "Unavailable for this session");
                }
                _ => return Ok(()),
            },
        }
        self.save(e.key, e.id, Some(v))
    }
    fn connect(&mut self, cmd: &str) -> anyhow::Result<()> {
        if !headless() {
            let input = match cmd {
                "join" => self.fields[5].text.trim(),
                "rename" | "revoke" => self.fields[0].text.trim(),
                _ => "",
            };
            self.network.request(&self.db, cmd, input)?
        }
        Ok(())
    }
}
fn poll(s: &mut State, _: f64, tx: &mut Tx) -> bool {
    if headless() {
        return false;
    }
    if s.chrome != Some(s.prefs.theme) {
        #[cfg(windows)]
        if s.chrome.is_none()
            && s.ring.is_none()
            && s.db.get("pin").as_deref().is_ok_and(|p| p == "1")
            && let Err(e) = native::bridge("pin")
        {
            s.message = e.to_string();
        }
        s.chrome = Some(s.prefs.theme);
        tx.set_color_scheme(match s.prefs.theme {
            0 => rune::ColorScheme::Dark,
            1 => rune::ColorScheme::Light,
            _ => rune::ColorScheme::System,
        });
    }
    let mut now = native::moment(&s.now.device);
    now.utc += s.offset;
    let fast=s.page==3&&s.items.iter().any(|e|matches!(&e.value,Some(Entry{item:Item::Session(t),..}) if t.running()&&t.duration.is_none()));
    let second = now.utc / 1000 != s.now.utc / 1000;
    let change = fast || second || s.network.ready();
    if change {
        s.now = now;
        if second {
            if s.network.expires <= s.now.utc {
                s.network.code.clear();
            }
            if let Ok(a) = s.db.get("ack") {
                let latest = serde_json::from_str(&a).unwrap_or_default();
                if s.ack != latest {
                    s.ack = latest;
                    if let Err(e) = s.connect("") {
                        s.message = e.to_string()
                    }
                }
            }
            #[cfg(windows)]
            if s.db.get("rev").is_ok_and(|rev| s.rev != rev)
                && let Err(e) = s.refresh()
            {
                s.message = e.to_string()
            }
            #[cfg(windows)]
            if let Ok(status) = s.db.get("result") {
                s.diagnostics = status;
                if let Ok(info) = s.db.get("notification_status")
                    && !info.is_empty()
                {
                    s.diagnostics.push_str(&format!("\n{info}"));
                }
            }
            #[cfg(windows)]
            if s.ring.is_none()
                && let Ok(action) = s.db.get("windows_action")
                && s.external_action != action
            {
                s.external_action = action;
                s.run(|s| {
                    s.refresh()?;
                    s.connect("")
                });
            }
            #[cfg(target_os = "android")]
            if let Err(e) = s.consume_actions() {
                s.message = e.to_string()
            }
            if let Some(r) = &s.ring
                && (s.now.utc - r.at > r.sound.silence as i64 * 60000
                    || s.items
                        .iter()
                        .any(|e| e.key == format!("action-{}-{}", r.occurrence, r.count) ||
                            matches!(e.value.as_ref().map(|v|&v.item), Some(Item::Action{occurrence,until:None,..}) if occurrence==&r.occurrence)))
            {
                s.quit = true
            }
        }
        if let Err(e) = s.sync_tick() {
            s.message = e.to_string()
        }
    }
    if s.quit {
        tx.quit()
    }
    tx.wake_after(Duration::from_millis(if fast {
        16
    } else if s.network.pending() {
        75
    } else if s.network.connected {
        250
    } else {
        1000
    }));
    change
}
pub fn start() {
    #[cfg(windows)]
    if !headless() {
        if std::env::args().nth(1).as_deref() == Some("--migrate-personal") {
            if sync::migrate_personal().is_err() {
                eprintln!(
                    "Migration stopped. Check the vault and local sync state before retrying."
                );
                std::process::exit(1)
            }
            return;
        }
        if std::env::args().nth(1).as_deref() == Some("--enroll-windows") {
            if sync::enroll_windows().is_err() {
                std::process::exit(1)
            }
            return;
        }
        if std::env::args().nth(1).as_deref() == Some("--background") {
            if let Err(e) = native::background() {
                eprintln!("{e}")
            }
            return;
        }
        if std::env::args().nth(1).as_deref() == Some("--ring") {
            native::toast::present();
            return;
        }
        if matches!(
            std::env::args().nth(1).as_deref(),
            None | Some("--pair-phone")
        ) && !native::unique("window")
        {
            native::activate();
            return;
        }
    }
    rune::run(AppSpec {
        poll: Some(poll),
        scenes: ui::SCENES,
        on_key: Some(ui::key),
        ..AppSpec::new("Tempo", (960., 700.), init, ui::view)
    })
}
#[cfg(target_os = "android")]
rune::android_main!(start);
impl State {
    fn respond(&mut self, z: bool, all: bool) -> anyhow::Result<()> {
        let r = self.ring.clone().unwrap();
        let until = z.then_some(self.now.utc + i64::from(r.sound.snooze) * 60000);
        if !z || all {
            self.db.record_action(&r.occurrence, r.count, until)?;
            self.refresh()?;
            #[cfg(windows)]
            if !headless() {
                self.db.set("windows_action", &id())?;
            }
        } else {
            let key = format!("action-{}-{}", r.occurrence, r.count);
            let v = Entry {
                label: r.label,
                targets: vec![self.now.device.clone()],
                sound: r.sound,
                item: Item::Action {
                    occurrence: r.occurrence,
                    until,
                    count: r.count,
                },
            };
            self.db.set(&key, &serde_json::to_string(&v)?)?;
        }
        self.reconcile()?;
        self.quit = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod workerd_clients;

impl State {
    fn restore(&mut self) -> anyhow::Result<()> {
        let path = native::dir().join("backup.json");
        let data: Vec<Event> = serde_json::from_slice(&std::fs::read(path)?)?;
        let mut restored = 0;
        for event in data {
            if self.items.iter().any(|e| e.key == event.key) {
                continue;
            }
            if let Some(mut v) = event.value {
                match &mut v.item {
                    Item::Alarm(a) => a.enabled = false,
                    Item::Session(t) => {
                        if t.running() {
                            t.apply(Command::Pause, &self.now);
                        }
                    }
                    Item::Action { .. } => continue,
                    Item::Preferences(_) => (),
                }
                self.db.save(&Event {
                    key: event.key,
                    id: id(),
                    parent: String::new(),
                    value: Some(v),
                })?;
                restored += 1;
            }
        }
        self.refresh()?;
        self.reconcile()?;
        self.connect("")?;
        self.message =
            format!("Restored {restored} missing entries. Check times before enabling alarms.");
        Ok(())
    }
}
