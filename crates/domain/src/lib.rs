use chrono::{Datelike, Days, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
pub mod store;
pub type Ms = i64;
pub fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct Moment {
    pub utc: Ms,
    pub tick: Ms,
    pub boot: String,
    pub device: String,
}
impl Moment {
    pub fn since(&self, old: &Self) -> Ms {
        let same = !self.boot.is_empty() && self.boot == old.boot && self.device == old.device;
        (if same {
            self.tick.saturating_sub(old.tick)
        } else {
            self.utc.saturating_sub(old.utc)
        })
        .max(0)
    }
}
#[derive(Default)]
pub struct Offset {
    samples: Vec<(Ms, Ms)>,
}
impl Offset {
    pub fn observe(&mut self, sent: Ms, server: Ms, received: Ms) -> Option<Ms> {
        let rtt = received - sent;
        if !(0..=2000).contains(&rtt) {
            return None;
        }
        if self.samples.len() == 9 {
            self.samples.remove(0);
        }
        self.samples.push((rtt, server - sent - rtt / 2));
        let mut best = self.samples.clone();
        best.sort();
        best.truncate(5);
        best.sort_by_key(|x| x.1);
        Some(best[best.len() / 2].1)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Alarm {
    pub minute: u16,
    pub days: u8,
    pub date: Option<NaiveDate>,
    pub zone: String,
    pub enabled: bool,
    pub after: Ms,
}
impl Alarm {
    pub fn next(&self, local: Tz, from: Ms) -> Option<Ms> {
        if !self.enabled {
            return None;
        }
        let tz = if self.zone.is_empty() {
            local
        } else {
            self.zone.parse().ok()?
        };
        let time =
            NaiveTime::from_hms_opt((self.minute / 60).into(), (self.minute % 60).into(), 0)?;
        let start = Utc
            .timestamp_millis_opt(self.after)
            .single()?
            .with_timezone(&tz)
            .date_naive();
        let floor = if self.days == 0 {
            self.after
        } else {
            from.max(self.after)
        };
        let base = self.date.unwrap_or(if self.days == 0 {
            start
        } else {
            Utc.timestamp_millis_opt(floor)
                .single()?
                .with_timezone(&tz)
                .date_naive()
        });
        for i in 0..=8 {
            let day = base.checked_add_days(Days::new(i))?;
            if self.date.is_some() && i > 0 {
                break;
            }
            if self.days != 0 && self.days & (1 << day.weekday().num_days_from_monday()) == 0 {
                continue;
            }
            let wall = day.and_time(time);
            // Shift to the first valid minute in a gap, choose the first fold only.
            let at = (0..=180)
                .find_map(|n| {
                    tz.from_local_datetime(&wall.checked_add_signed(chrono::Duration::minutes(n))?)
                        .earliest()
                })?
                .timestamp_millis();
            if at > floor {
                // A one-off is anchored to creation. Once elapsed it cannot roll to tomorrow.
                return (at > from).then_some(at);
            }
        }
        None
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub enum Phase {
    #[default]
    Idle,
    Running(Moment),
    Paused,
    Finished,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Session {
    pub phase: Phase,
    pub elapsed: Ms,
    pub generation: u64,
    pub duration: Option<Ms>,
    pub laps: Vec<Ms>,
}
#[derive(Clone, Copy, Debug)]
pub enum Command {
    Start,
    Pause,
    Reset,
    Restart,
    Lap,
    Adjust(Ms),
}
impl Session {
    pub fn total(&self, now: &Moment) -> Ms {
        self.elapsed.saturating_add(match &self.phase {
            Phase::Running(start) => now.since(start),
            _ => 0,
        })
    }
    pub fn remaining(&self, now: &Moment) -> Option<Ms> {
        self.duration.map(|d| d.saturating_sub(self.total(now)))
    }
    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Running(_))
    }
    pub fn apply(&mut self, cmd: Command, now: &Moment) -> bool {
        let total = self.total(now);
        let done = self.duration.is_some_and(|d| total >= d);
        match cmd {
            Command::Start if !self.running() && !done => self.phase = Phase::Running(now.clone()),
            Command::Pause if self.running() => {
                self.elapsed = total;
                self.phase = if done { Phase::Finished } else { Phase::Paused }
            }
            Command::Restart | Command::Reset => {
                self.generation += 1;
                self.elapsed = 0;
                self.laps.clear();
                self.phase = if matches!(cmd, Command::Restart) {
                    Phase::Running(now.clone())
                } else {
                    Phase::Idle
                }
            }
            Command::Lap if self.running() && self.duration.is_none() && self.laps.len() < 2000 => {
                self.laps
                    .push(total.max(self.laps.last().copied().unwrap_or(0)))
            }
            Command::Adjust(n) if self.duration.is_some() && !done => {
                self.duration = Some(
                    self.duration
                        .unwrap_or_default()
                        .saturating_add(n)
                        .clamp(1, 359999000),
                )
            }
            _ => return false,
        }
        true
    }
    pub fn splits(&self) -> Vec<Ms> {
        self.laps
            .iter()
            .scan(0, |prev, &t| {
                let diff = t - *prev;
                *prev = t;
                Some(diff)
            })
            .collect()
    }
    pub fn csv(&self) -> String {
        let mut out = String::from("Lap,Split ms,Total ms\n");
        for (i, d) in self.splits().iter().enumerate() {
            out += &format!("{},{},{}\n", i + 1, d, self.laps[i])
        }
        out
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Sound {
    pub name: String,
    pub vibrate: bool,
    pub ramp: bool,
    pub snooze: u32,
    pub limit: u32,
    pub silence: u32,
}
impl Default for Sound {
    fn default() -> Self {
        Self {
            name: "Dawn".into(),
            vibrate: true,
            ramp: true,
            snooze: 5,
            limit: 3,
            silence: 10,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Item {
    Alarm(Alarm),
    Session(Session),
    Preferences(Preferences),
    Action {
        occurrence: String,
        until: Option<Ms>,
        count: u32,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Preferences {
    pub theme: usize,
    pub accent: usize,
    pub analogue: bool,
    pub recent: Vec<Ms>,
    pub timer_sound: Sound,
    pub seconds: bool,
    pub twelve: bool,
    pub zones: Vec<String>,
    pub sound: Sound,
    pub all: bool,
    pub presets: Vec<Ms>,
    pub targets: Vec<String>,
    pub zone: String,
    pub overtime: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            seconds: false,
            twelve: true,
            zones: vec![],
            sound: Sound::default(),
            all: false,
            presets: vec![],
            targets: vec![],
            zone: String::new(),
            overtime: true,
            theme: 0,
            accent: 0,
            analogue: false,
            recent: vec![],
            timer_sound: Sound::default(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub label: String,
    pub targets: Vec<String>,
    pub sound: Sound,
    pub item: Item,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Event {
    pub id: String,
    pub key: String,
    pub parent: String,
    pub value: Option<Entry>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ring {
    pub key: String,
    pub version: String,
    pub occurrence: String,
    pub at: Ms,
    pub label: String,
    pub sound: Sound,
    pub count: u32,
    pub alarm: Option<Alarm>,
}
/// Project terminal actions without rewriting the shared session. This keeps
/// dismissal independent of edit order and protects a later restart.
pub fn apply_timer_dismissals(events: &mut [Event]) {
    let dismissed: std::collections::HashSet<_> = events
        .iter()
        .filter_map(|event| match &event.value.as_ref()?.item {
            Item::Action {
                occurrence,
                until: None,
                ..
            } => Some(occurrence.clone()),
            _ => None,
        })
        .collect();
    for event in events {
        if let Some(Item::Session(t)) = event.value.as_mut().map(|entry| &mut entry.item)
            && let Some(duration) = t.duration
            && dismissed.contains(&t.occurrence(&event.key))
        {
            t.phase = Phase::Finished;
            t.elapsed = duration;
        }
    }
}

impl Session {
    pub fn occurrence(&self, key: &str) -> String {
        format!("{key}-{}", self.generation)
    }
}

impl Event {
    pub fn schedule(&self, now: &Moment, zone: Tz, from: Ms) -> Option<Ring> {
        let entry = self.value.as_ref()?;
        if !entry.targets.is_empty() && !entry.targets.contains(&now.device) {
            return None;
        }
        let (at, alarm, tag) = match &entry.item {
            Item::Alarm(a) => {
                let at = a.next(zone, from)?;
                (at, Some(a.clone()), format!("{}-{at}", self.id))
            }
            Item::Session(s) if s.running() => (
                now.utc.saturating_add(s.remaining(now)?),
                None,
                s.occurrence(&self.key),
            ),
            _ => return None,
        };
        Some(Ring {
            key: self.key.clone(),
            version: self.id.clone(),
            occurrence: tag,
            at,
            label: entry.label.clone(),
            sound: entry.sound.clone(),
            count: 0,
            alarm,
        })
    }
}
