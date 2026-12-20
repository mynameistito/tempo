use super::*;
use rune::{Key, KeyEvent, ScrollSpec};
mod clock_app;
pub use clock_app::Layout;
const TABS: [&str; 6] = [
    "Clock",
    "Alarm",
    "Timer",
    "Stopwatch",
    "Settings",
    "Bedtime",
];
type Scene = (&'static str, fn(&mut State));
pub const SCENES: &[Scene] = &[
    ("alarms", |s| {
        s.page = 1;
        s.edit(None);
        s.form.as_mut().unwrap().day = 31;
        s.submit(None).unwrap()
    }),
    ("timers", |s| {
        s.page = 2;
        s.edit(None);
        s.submit(None).unwrap()
    }),
    ("watch", |s| {
        s.page = 3;
        s.edit(None);
        s.submit(None).unwrap()
    }),
    ("keypad", |s| s.page = 2),
    ("bedtime", |s| s.page = 5),
    ("picker", |s| {
        s.page = 1;
        s.open_alarm(None)
    }),
    ("idle", |s| s.page = 3),
    ("settings", |s| s.page = 4),
    ("edit", |s| {
        s.page = 1;
        s.edit(None)
    }),
    ("light", |s| s.prefs.theme = 1),
    ("ring", |s| {
        s.ring = Some(Ring {
            key: id(),
            version: id(),
            occurrence: id(),
            at: s.now.utc,
            label: "Morning".into(),
            sound: Sound::default(),
            count: 0,
            alarm: None,
        })
    }),
];
pub fn key(s: &mut State, e: &KeyEvent, _: &mut Tx) -> bool {
    if s.ring.is_some() {
        return false;
    }
    match &e.key {
        Key::Escape => return s.go_back(),
        Key::Text(t) if e.mods.alt && ["1", "2", "3", "4", "5"].contains(&t.as_str()) => {
            s.navigate(t.parse::<usize>().unwrap() - 1)
        }
        _ => return false,
    }
    true
}
fn fmt(ms: i64, fine: bool) -> String {
    let t = ms.unsigned_abs() / 1000;
    let mut out = format!(
        "{}{:02}:{:02}:{:02}",
        if ms < 0 { "+" } else { "" },
        t / 3600,
        t / 60 % 60,
        t % 60
    );
    if fine {
        out += &format!(".{:02}", ms.unsigned_abs() / 10 % 100)
    }
    out
}
fn clock(s: &State, at: i64, zone: Tz, seconds: bool) -> String {
    let pattern = match (s.prefs.twelve, seconds) {
        (true, true) => "%-I:%M:%S %p",
        (true, false) => "%-I:%M %p",
        (false, true) => "%H:%M:%S",
        _ => "%H:%M",
    };
    zone.timestamp_millis_opt(at)
        .single()
        .map(|t| t.format(pattern).to_string())
        .unwrap_or_default()
}
#[derive(Clone, Copy)]
struct Paint {
    bg: Color,
    panel: Color,
    fg: Color,
    dim: Color,
    accent: Color,
    button: Color,
    small: bool,
    bar: Color,
    muted: Color,
    selected: Color,
    secondary: Color,
    contrast: Color,
    width: f32,
    height: f32,
}
fn line(label: impl Into<String>, size: f32, c: Color) -> El {
    text(label.into()).font(TextStyle::new(size, 460.)).color(c)
}
fn digits(label: impl Into<String>, size: f32, c: Color) -> El {
    text(label.into())
        .font(TextStyle::new(size, 390.))
        .color(c)
        .font_features([(*b"tnum", 1)])
}
fn group() -> El {
    row().w_full().gap(6.).center_y()
}
impl Paint {
    fn card(self) -> El {
        col()
            .w_full()
            .gap(11.)
            .padding(15.)
            .fill(self.panel)
            .radius(26.)
    }
    fn note(self, x: impl Into<String>) -> El {
        line(x, 14., self.dim).wrap_anywhere()
    }
    fn btn(self, name: impl Into<String>, on: bool, f: impl Fn(&mut State) + 'static) -> El {
        let label = name.into();
        el().role("button")
            .label(label.clone())
            .focusable(true)
            .grow(1.)
            .min_h(48.)
            .px(5.)
            .radius(24.)
            .center()
            .fill(if on { self.accent } else { self.button })
            .child(line(
                label,
                if self.small { 13. } else { 15. },
                if on { self.bg } else { self.fg },
            ))
            .on_press(f)
    }
    fn input(self, s: &State, i: usize, label: &str) -> El {
        text_input(&s.fields[i], TextStyle::new(16., 480.))
            .key(format!("input{i}"))
            .label(label.to_string())
            .single_line()
            .placeholder(label.to_string(), self.dim)
            .w_full()
            .h(48.)
            .padding(12.)
            .radius(10.)
            .color(self.fg)
            .fill(self.button)
            .on_edit(move |s: &mut State| &mut s.fields[i])
    }
    fn form(self, s: &State, f: &Form) -> El {
        let mut c = self
            .card()
            .child(
                group()
                    .child(self.btn("Cancel", false, |s| s.form = None))
                    .child(
                        self.btn(
                            if s.page == 1 { "Save alarm" } else { "Start" },
                            true,
                            |s| s.run(|s| s.submit(None)),
                        )
                        .key("save"),
                    ),
            )
            .child(self.input(s, 0, "Label"));
        if s.page != 3 {
            c = c
                .child(self.note(if s.page == 1 {
                    "Alarm time  •  HH:MM"
                } else {
                    "Duration  •  HH:MM:SS"
                }))
                .child(self.input(s, 1, "Time"))
        }
        if s.page == 1 {
            let mut days = group();
            for (i, label) in ["M", "Tu", "W", "Th", "F", "Sa", "Su"].iter().enumerate() {
                days = days.child(self.btn(*label, f.day & (1 << i) != 0, move |s| {
                    s.form.as_mut().unwrap().day ^= 1 << i
                }))
            }
            c = c
                .child(days)
                .child(
                    group()
                        .child(self.btn("Once", f.day == 0, |s| s.form.as_mut().unwrap().day = 0))
                        .child(self.btn("Weekdays", f.day == 31, |s| {
                            s.form.as_mut().unwrap().day = 31
                        }))
                        .child(self.btn("Weekend", f.day == 96, |s| {
                            s.form.as_mut().unwrap().day = 96
                        })),
                )
                .child(self.input(s, 2, "Optional date • YYYY-MM-DD"))
                .child(self.input(s, 4, "Device zone or Pacific/Auckland"));
        }
        if s.page != 3 {
            let snd = &f.sound;
            c = c
                .child(
                    group()
                        .child(self.btn(&snd.name, false, |s| {
                            let x = &mut s.form.as_mut().unwrap().sound.name;
                            *x = match x.as_str() {
                                "Dawn" => "Bell",
                                "Bell" if cfg!(target_os = "android") => "Custom",
                                _ => "Dawn",
                            }
                            .into()
                        }))
                        .child(self.btn("Vibrate", snd.vibrate, |s| {
                            s.form.as_mut().unwrap().sound.vibrate ^= true
                        }))
                        .child(self.btn("Fade in", snd.ramp, |s| {
                            s.form.as_mut().unwrap().sound.ramp ^= true
                        })),
                )
                .child(
                    group()
                        .child(self.btn(format!("{} min nap", snd.snooze), false, |s| {
                            let v = &mut s.form.as_mut().unwrap().sound.snooze;
                            *v = *v % 15 + 1
                        }))
                        .child(self.btn(format!("Max {}", snd.limit), false, |s| {
                            let v = &mut s.form.as_mut().unwrap().sound.limit;
                            *v = (*v + 1) % 10
                        }))
                        .child(self.btn(format!("Stop {}m", snd.silence), false, |s| {
                            let v = &mut s.form.as_mut().unwrap().sound.silence;
                            *v = *v % 30 + 5
                        })),
                );
            c = c.child(self.note(if f.targets.is_empty() {
                "Ring on all paired devices"
            } else {
                "Ring on selected devices"
            }));
            for d in s.devices.iter().filter(|d| d.revoked == 0) {
                let k = d.id.clone();
                c = c.child(
                    group().child(self.btn(&d.name, f.targets.contains(&k), move |s| {
                        let t = &mut s.form.as_mut().unwrap().targets;
                        if t.contains(&k) {
                            t.retain(|x| *x != k)
                        } else {
                            t.push(k.clone())
                        }
                    })),
                );
            }
        }
        if s.page != 3 {
            c = c.child(
                group()
                    .child(self.btn("Preview", false, |s| {
                        s.run(|s| {
                            native::bridge(&format!(
                                "preview{}",
                                s.form.as_ref().unwrap().sound.name
                            ))?;
                            Ok(())
                        })
                    }))
                    .child(self.btn("Save defaults", false, |s| {
                        s.run(|s| {
                            let f = s.form.as_ref().unwrap();
                            if s.page == 2 {
                                s.prefs.timer_sound = f.sound.clone()
                            } else {
                                s.prefs.sound = f.sound.clone();
                            }
                            s.prefs.targets = f.targets.clone();
                            s.prefs.zone = s.fields[4].text.trim().into();
                            let form = s.form.take();
                            s.preference()?;
                            s.form = form;
                            s.message = "Defaults saved".into();
                            Ok(())
                        })
                    })),
            )
        }
        c
    }
    fn receipt(self, s: &State, e: &Event, v: &Entry, at: i64) -> El {
        let rev = s.confirmed.get(&e.id).copied();
        let mut info = vec![
            if rev.is_some() {
                "Uploaded"
            } else {
                "Saved locally"
            }
            .to_string(),
        ];
        if v.targets.is_empty() || v.targets.contains(&s.now.device) {
            info.push(format!(
                "Here • {}",
                delivery_status(s.ack.get(&e.id).copied(), false, s.now.utc, at)
            ))
        }
        for d in &s.devices {
            if d.id != s.now.device
                && d.revoked == 0
                && (v.targets.is_empty() || v.targets.contains(&d.id))
            {
                let received = rev.is_some_and(|r| d.cursor >= r);
                info.push(format!(
                    "{} • {}",
                    d.name,
                    delivery_status(d.ack.get(&e.id).copied(), received, s.now.utc, at)
                ))
            }
        }
        if v.targets.iter().any(|id| {
            id != &s.now.device && !s.devices.iter().any(|d| d.id == *id && d.revoked == 0)
        }) {
            info.push("⚠ Target unavailable".into());
        }
        self.note(info.join("   "))
    }
    fn item(self, s: &State, e: &Event, v: &Entry) -> El {
        let key = e.key.clone();
        let open = s.expanded == key;
        let button = |a: &'static str, on| {
            let k = e.key.clone();
            self.btn(a, on, move |s| s.run(|s| s.command(&k, a)))
        };
        let expand = || {
            let key = key.clone();
            move |s: &mut State| s.expanded = if open { String::new() } else { key.clone() }
        };
        let mut c = self.card().padding(16.).gap(8.).radius(28.);
        let mut foot = group();
        match &v.item {
            Item::Alarm(a) => {
                let next = a.next(s.zone, s.now.utc);
                let label = match a.days {
                    0 => next
                        .map(|at| {
                            s.zone
                                .timestamp_millis_opt(at)
                                .unwrap()
                                .format("%a, %-d %b")
                                .to_string()
                        })
                        .unwrap_or_else(|| "Once".into()),
                    31 => "Mon, Tue, Wed, Thu, Fri".into(),
                    96 => "Sun, Sat".into(),
                    127 => "Every day".into(),
                    _ => ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
                        .into_iter()
                        .enumerate()
                        .filter_map(|(i, d)| (a.days & (1 << i) != 0).then_some(d))
                        .collect::<Vec<_>>()
                        .join(" "),
                };
                let time = if s.prefs.twelve {
                    format!("{}:{:02}", (a.minute / 60 + 11) % 12 + 1, a.minute % 60)
                } else {
                    format!("{:02}:{:02}", a.minute / 60, a.minute % 60)
                };
                let active = a.enabled && next.is_some();
                let ink = if active { self.fg } else { self.muted };
                let k = key.clone();
                let toggle = el()
                    .key(format!("toggle{k}"))
                    .role("switch")
                    .label("Alarm enabled")
                    .checked(active)
                    .focusable(true)
                    .size(56., 42.)
                    .center()
                    .child(
                        el().size(56., 28.)
                            .radius(16.)
                            .fill(if active { self.accent } else { self.button })
                            .child(
                                el().key(format!("knob{k}"))
                                    .motion(rune::tok::motion::SNAPPY)
                                    .size(20., 20.)
                                    .radius(10.)
                                    .fill(if active { self.contrast } else { self.fg })
                                    .absolute(if active { 32. } else { 4. }, 4.),
                            ),
                    )
                    .on_press(move |s: &mut State| s.run(|s| s.command(&k, "Toggle")));
                let edit = e.clone();
                let mut face = row()
                    .gap(6.)
                    .center_y()
                    .grow(1.)
                    .role("button")
                    .label("Edit alarm")
                    .focusable(true)
                    .on_press(move |s: &mut State| s.open_alarm(Some(&edit)))
                    .child(digits(time, 48., ink));
                if s.prefs.twelve {
                    face =
                        face.child(line(if a.minute < 720 { "AM" } else { "PM" }, 16., ink).pt(22.))
                }
                let details = el()
                    .size(44., 52.)
                    .center()
                    .role("button")
                    .label("Alarm details")
                    .focusable(true)
                    .on_press(expand())
                    .child(
                        el().size(20., 20.)
                            .radius(10.)
                            .center()
                            .fill(self.button)
                            .child(glyph(if open { 7 } else { 6 }, 17., self.fg)),
                    );
                c = c.child(group().child(face).child(details));
                if v.label != "Alarm" {
                    c = c.child(line(&v.label, 16., ink).truncate())
                }
                c = c.child(
                    group()
                        .child(
                            line(label, 14., if active { self.dim } else { self.muted })
                                .grow(1.)
                                .truncate()
                                .on_press(expand()),
                        )
                        .child(toggle),
                );
                if open {
                    let edit = e.clone();
                    c = c.child(
                        self.btn("Edit label, repeat and sound", false, move |s| {
                            s.page = 1;
                            s.edit(Some(&edit))
                        })
                        .key("alarm-details"),
                    );
                    let mut days = group();
                    for (index, name) in [
                        (6, "S"),
                        (0, "M"),
                        (1, "T"),
                        (2, "W"),
                        (3, "T"),
                        (4, "F"),
                        (5, "S"),
                    ] {
                        let e = e.clone();
                        days = days.child(self.btn(name, a.days & (1 << index) != 0, move |s| {
                            s.run(|s| {
                                if !s.items.iter().any(|i| i.id == e.id) {
                                    anyhow::bail!("Alarm changed. Reopen details.")
                                }
                                let mut copy = e.value.clone().unwrap();
                                if let Item::Alarm(alarm) = &mut copy.item {
                                    alarm.date = None;
                                    alarm.days ^= 1 << index;
                                    alarm.after = s.now.utc;
                                }
                                s.save(e.key.clone(), e.id.clone(), Some(copy))
                            })
                        }))
                    }
                    c = c.child(days);
                }
                if let Some(at) = next {
                    if open
                        || !v.targets.is_empty()
                        || s.ack.get(&e.id).is_none_or(|x| *x <= s.now.utc)
                        || s.devices.iter().any(|d| {
                            d.revoked == 0
                                && d.id != s.now.device
                                && d.ack.get(&e.id).is_none_or(|x| *x <= s.now.utc)
                        })
                    {
                        c = c.child(self.receipt(s, e, v, at))
                    }
                    if open {
                        c = c.child(self.note(format!(
                                "{}   ·   {}   ·   {}",
                                s.zone
                                    .timestamp_millis_opt(at)
                                    .unwrap()
                                    .format("%a %-d %b %H:%M"),
                                v.sound.name,
                                a.zone
                            )))
                    }
                }
                if !open {
                    return c;
                }
                if a.days != 0 && active {
                    foot = foot.child(button("Skip", false))
                }
            }
            Item::Session(t) => {
                let Some(ms) = t.remaining(&s.now) else {
                    return c;
                };
                let done = ms <= 0;
                let shown = if s.prefs.overtime { ms } else { ms.max(0) };
                let running = t.running() && !done;
                let duration = t.duration.unwrap_or(0);
                let label = if v.label == "Timer" {
                    let unit = if duration % 3600000 == 0 {
                        format!("{}h", duration / 3600000)
                    } else if duration % 60000 == 0 {
                        format!("{}m", duration / 60000)
                    } else {
                        format!("{}s", duration / 1000)
                    };
                    format!("{unit} Timer")
                } else {
                    v.label.clone()
                };
                c = c.child(
                    group()
                        .child(
                            line(label, 27., self.fg)
                                .truncate()
                                .grow(1.)
                                .role("button")
                                .label("Timer details")
                                .focusable(true)
                                .on_press(expand()),
                        )
                        .child(
                            el().size(44., 44.)
                                .center()
                                .role("button")
                                .label("Delete timer")
                                .focusable(true)
                                .child(
                                    el().size(24., 24.)
                                        .center()
                                        .fill(self.selected)
                                        .radius(12.)
                                        .child(glyph(13, 14., self.fg)),
                                )
                                .on_press(clock_app::control(&key, "Delete")),
                        ),
                );
                let time = fmt(
                    if shown > 0 {
                        shown.saturating_add(999)
                    } else {
                        shown
                    },
                    false,
                );
                let display = if let Some(short) = time.strip_prefix("00:") {
                    short.strip_prefix('0').unwrap_or(short)
                } else {
                    &time
                };
                let center = col()
                    .center()
                    .gap(10.)
                    .child(digits(
                        display,
                        match display.len() {
                            0..=4 => 68.,
                            5 => 57.,
                            _ => 35.,
                        },
                        self.fg,
                    ))
                    .child(
                        el().size(48., 48.)
                            .center()
                            .role("button")
                            .label("Reset")
                            .focusable(true)
                            .child(glyph(12, 34., self.accent))
                            .on_press(clock_app::control(&key, "Reset")),
                    );
                let size = (self.width - 74.)
                    .min(294.)
                    .min((self.height - if self.small { 550. } else { 470. }).max(205.));
                c = c.child(row().w_full().center().h(size + 40.).child(dial(
                    size,
                    (ms as f32 / duration.max(1) as f32).clamp(0., 1.),
                    self,
                    center,
                )));
                let cmd = if done {
                    "Restart"
                } else if running {
                    "Pause"
                } else {
                    "Start"
                };
                let mut controls = row().w_full().center().gap(8.).pb(16.);
                if !done {
                    controls = controls.child(
                        el().size((self.width * 0.36).min(134.), 82.)
                            .center()
                            .role("button")
                            .label("Add one minute")
                            .focusable(true)
                            .fill(self.selected)
                            .radius(42.)
                            .child(line("+1:00", 24., self.fg))
                            .on_press(clock_app::control(&key, "+1m")),
                    );
                }
                controls = controls.child(
                    el().key(format!("play{key}"))
                        .size((self.width * 0.36).min(134.), 82.)
                        .center()
                        .role("button")
                        .label(cmd)
                        .focusable(true)
                        .fill(if running { self.secondary } else { self.accent })
                        .radius(42.)
                        .child(glyph(if running { 9 } else { 8 }, 24., self.bg))
                        .on_press(clock_app::control(&key, cmd)),
                );
                c = c.child(controls);
                if running
                    && (open
                        || !v.targets.is_empty()
                        || s.ack.get(&e.id).is_none_or(|at| *at <= s.now.utc)
                        || s.devices.iter().any(|d| {
                            d.revoked == 0
                                && d.id != s.now.device
                                && d.ack.get(&e.id).is_none_or(|at| *at <= s.now.utc)
                        }))
                {
                    c = c.child(self.receipt(s, e, v, s.now.utc + ms))
                }
                if open && running {
                    c = c.child(
                        self.note(format!("Ends {}", clock(s, s.now.utc + ms, s.zone, true))),
                    )
                }
                if !open {
                    return c;
                }
                if let Some(d) = t.duration {
                    c = c.child(self.btn(
                        if s.prefs.presets.contains(&d) {
                            "Remove preset"
                        } else {
                            "Save preset"
                        },
                        false,
                        {
                            let k = e.key.clone();
                            move |s| s.run(|s| s.command(&k, "Preset"))
                        },
                    ));
                }
                if !done {
                    c = c.child(
                        group()
                            .child(button("-30s", false))
                            .child(button("+30s", false))
                            .child(button("Restart", false)),
                    )
                }
            }
            _ => (),
        }
        c.child(
            foot.child(button("Duplicate", false))
                .child(button("Delete", false)),
        )
    }
    fn home(self, s: &State) -> El {
        let local = s.zone.timestamp_millis_opt(s.now.utc).unwrap();
        let mut alarms = vec![];
        let mut active = col().w_full().gap(12.);
        for e in &s.items {
            if let Some(v) = &e.value {
                match &v.item {
                    Item::Alarm(a) => {
                        if let Some(at) = a.next(s.zone, s.now.utc) {
                            alarms.push((at, &v.label))
                        }
                    }
                    Item::Session(t) if t.running() => {
                        let ms = t.remaining(&s.now).unwrap_or_else(|| t.total(&s.now));
                        if t.duration.is_none() || ms > 0 {
                            active = active.child(
                                group().child(self.note(&v.label).grow(1.)).child(digits(
                                    fmt(ms, false),
                                    20.,
                                    self.accent,
                                )),
                            )
                        }
                    }
                    _ => (),
                }
            }
        }
        let mut face = col().w_full().px(8.).pt(12.).pb(22.).gap(8.);
        if s.prefs.analogue {
            face = face.child(analog(s, self))
        } else {
            let pattern = match (s.prefs.twelve, s.prefs.seconds) {
                (true, true) => "%-I:%M:%S",
                (true, false) => "%-I:%M",
                (false, true) => "%H:%M:%S",
                _ => "%H:%M",
            };
            let mut time = row().gap(9.).center_y().child(digits(
                local.format(pattern).to_string(),
                if self.small {
                    if s.prefs.seconds {
                        if s.prefs.twelve { 49. } else { 59. }
                    } else {
                        72.
                    }
                } else {
                    96.
                },
                self.fg,
            ));
            if s.prefs.twelve {
                time = time.child(
                    line(local.format("%p").to_string(), 24., self.fg).pt(if s.prefs.seconds {
                        19.
                    } else {
                        31.
                    }),
                )
            }
            face = face.child(time)
        }
        face = face.child(line(local.format("%a, %-d %b").to_string(), 18., self.fg));
        if let Some((at, label)) = alarms.into_iter().min() {
            face = face.child(
                row()
                    .center()
                    .gap(7.)
                    .min_h(42.)
                    .role("button")
                    .label("Next alarm")
                    .on_press(|s: &mut State| s.page = 1)
                    .child(glyph(1, 18., self.accent))
                    .child(
                        line(
                            format!(
                                "{}  ·  {}  ·  in {}",
                                label,
                                clock(s, at, s.zone, false),
                                fmt(at - s.now.utc, false)
                            ),
                            14.,
                            self.accent,
                        )
                        .truncate(),
                    ),
            )
        }
        let mut c = col().w_full().gap(10.).child(face).child(active);
        if s.expanded == "zones" {
            c = c.child(self.input(s, 2, "Search cities"));
            let q = s.fields[2].text.to_lowercase().replace(' ', "_");
            if !q.is_empty() {
                for zone in chrono_tz::TZ_VARIANTS
                    .into_iter()
                    .filter(|z| z.name().to_lowercase().contains(&q))
                    .take(6)
                {
                    c = c.child(self.btn(zone.name(), false, move |s| {
                        s.run(|s| {
                            if !s.prefs.zones.contains(&zone.name().into()) {
                                s.prefs.zones.push(zone.name().into())
                            }
                            s.fields[2].clear();
                            s.expanded.clear();
                            s.preference()
                        })
                    }))
                }
            }
        }
        for (i, z) in s.prefs.zones.iter().enumerate() {
            if let Ok(tz) = z.parse::<Tz>() {
                let other = local.with_timezone(&tz);
                let delta = (other.offset().fix().local_minus_utc()
                    - local.offset().fix().local_minus_utc()) as f32
                    / 3600.;
                let title = z.split('/').next_back().unwrap().replace('_', " ");
                let show = s.expanded == *z;
                let zone = z.clone();
                let mut card = self.card().padding(20.).child(
                    group()
                        .role("button")
                        .label(title.clone())
                        .focusable(true)
                        .on_press(move |s: &mut State| {
                            s.expanded = if show { String::new() } else { zone.clone() }
                        })
                        .child(
                            col()
                                .grow(1.)
                                .gap(4.)
                                .child(line(title, 20., self.fg).truncate())
                                .child(self.note(format!(
                                    "{} · {} h {}",
                                    other.format("%a"),
                                    delta.abs(),
                                    if delta < 0. { "behind" } else { "ahead" }
                                ))),
                        )
                        .child(digits(
                            clock(s, s.now.utc, tz, false),
                            if self.small {
                                if s.prefs.twelve { 26. } else { 34. }
                            } else {
                                43.
                            },
                            self.fg,
                        )),
                );
                if show {
                    card = card.child(self.btn("Remove city", false, move |s| {
                        s.run(|s| {
                            s.prefs.zones.remove(i);
                            s.expanded.clear();
                            s.preference()
                        })
                    }))
                }
                c = c.child(card)
            }
        }
        c
    }
    fn sync_panel(self, s: &State) -> El {
        let url = s.db.get("url").unwrap_or_default();
        let mut c = col()
            .w_full()
            .gap(12.)
            .child(line("Sync & devices", 23., self.fg))
            .child(self.note(format!(
                "{}   {}",
                s.network.status,
                s.db.get("last").unwrap_or_default()
            )));
        if url.is_empty() || url == sync::ORIGIN {
            if url == sync::ORIGIN {
                c=c.child(self.note("Legacy private sync. Start an encrypted group on one device. Pair the others with its code. This keeps local data and leaves the old server copy in place."));
            }
            c=c.child(self.card().child(line("New sync group",19.,self.fg))
                .child(self.note("Keep clocks, alarms and preferences together. Save your recovery key somewhere safe. No sign-in required."))
                .child(self.btn("Enable sync",true,|s|s.run(|s|s.connect("create"))).key("enable-sync")))
                .child(line("Join a group",19.,self.fg))
                .child(self.note("Use a code from Pair another, or enter your saved recovery key. Local clocks and settings will merge into this group."))
                .child(self.input(s,5,"Pairing code or recovery key").secure())
                .child(self.btn("Pair device",false,|s|s.run(|s|s.connect("join"))).key("pair"));
            #[cfg(target_os = "android")]
            {
                c = c.child(self.btn("Scan pairing QR", false, |s| {
                    s.run(|_| {
                        native::bridge("scan")?;
                        Ok(())
                    })
                }));
            }
            return c;
        }
        if !s.network.code.is_empty() {
            let recovery = s.network.code.starts_with('R');
            let mut share=self.card().child(line(if recovery{"Save your recovery key"}else{"Pair another device"},19.,self.fg))
               .child(self.note(if recovery{"Store this key privately. Anyone with it can access your clocks. It replaces the previous key. This view hides in five minutes."}else{"Scan from another device or type this one-use code within five minutes."}))
               .child(line(&s.network.code,17.,self.accent).wrap_anywhere());
            if !recovery {
                share = share.child(row().w_full().center().child(pair_qr(&s.network.code)))
            }
            c = c.child(
                share.child(
                    group()
                        .child(
                            el().key("copy")
                                .role("button")
                                .label("Copy key")
                                .focusable(true)
                                .grow(1.)
                                .min_h(48.)
                                .center()
                                .fill(self.selected)
                                .radius(24.)
                                .child(line("Copy", 15., self.fg))
                                .on_press(|s: &mut State, tx: &mut Tx| {
                                    let _copy = tx.copy_secret(
                                        s.network.code.clone(),
                                        Duration::from_secs(60),
                                    );
                                }),
                        )
                        .child(self.btn("Hide", false, |s| s.network.code.clear())),
                ),
            );
        }
        c = c.child(
            group()
                .child(self.btn("Sync now", true, |s| s.run(|s| s.connect(""))))
                .child(
                    self.btn("Pair another", false, |s| s.run(|s| s.connect("invite")))
                        .key("invite"),
                ),
        );
        if s.expanded == "replace-key" {
            c = c
                .child(
                    self.note("Your old recovery key will stop working. Save the replacement now."),
                )
                .child(
                    group()
                        .child(self.btn("Cancel", false, |s| s.expanded.clear()))
                        .child(self.btn("Replace key", true, |s| {
                            s.expanded.clear();
                            s.run(|s| s.connect("recovery"))
                        })),
                );
        } else {
            c = c.child(self.btn("New recovery key", false, |s| {
                s.expanded = "replace-key".into()
            }))
        }
        c = c.child(self.input(s, 0, "Device name")).child(self.btn(
            "Rename this device",
            false,
            |s| s.run(|s| s.connect("rename")),
        ));
        for d in &s.devices {
            let id = d.id.clone();
            let here = id == s.now.device;
            let stamp = s
                .zone
                .timestamp_millis_opt(d.seen)
                .single()
                .map(|t| t.format("%d %b, %H:%M").to_string())
                .unwrap_or_default();
            let status = if d.revoked > 0 {
                "Removed".to_string()
            } else if here {
                "This device".to_string()
            } else {
                format!("Last seen {stamp}")
            };
            let mut row = self
                .card()
                .child(line(&d.name, 17., self.fg).truncate())
                .child(self.note(status));
            if d.revoked == 0 && !here {
                if s.expanded == id {
                    row=row.child(self.note("Remove access and rotate the encryption and recovery keys? The device retains any local copies."))
                        .child(group().child(self.btn("Cancel",false,|s|s.expanded.clear())).child(self.btn("Remove",true,move |s|{
                           s.expanded.clear();s.fields[0]=TextEdit::new(&id);s.run(|s|s.connect("revoke"))
                        })));
                } else {
                    row = row.child(self.btn("Revoke", false, move |s| s.expanded = id.clone()))
                }
            }
            c = c.child(row)
        }
        c
    }
    fn settings(self, s: &State) -> El {
        if s.layout.devices {
            return self.sync_panel(s);
        }

        let mut c = col()
            .w_full()
            .gap(12.)
            .child(
                self.btn("Sync & devices", false, |s| s.layout.devices = true)
                    .key("devices"),
            )
            .child(
                group()
                    .child(
                        self.btn(["Dark", "Light", "System"][s.prefs.theme], false, |s| {
                            s.run(|s| {
                                s.prefs.theme = (s.prefs.theme + 1) % 3;
                                s.preference()?;
                                Ok(())
                            })
                        }),
                    )
                    .child(self.btn("12 hour", s.prefs.twelve, |s| {
                        s.run(|s| {
                            s.prefs.twelve ^= true;
                            s.preference()
                        })
                    }))
                    .child(self.btn("Seconds", s.prefs.seconds, |s| {
                        s.run(|s| {
                            s.prefs.seconds ^= true;
                            s.preference()
                        })
                    })),
            )
            .child(
                group()
                    .child(self.btn("Analogue", s.prefs.analogue, |s| {
                        s.run(|s| {
                            s.prefs.analogue ^= true;
                            s.preference()
                        })
                    }))
                    .child(self.btn("Accent", true, |s| {
                        s.run(|s| {
                            s.prefs.accent = (s.prefs.accent + 1) % 4;
                            s.preference()
                        })
                    })),
            )
            .child(self.btn("Count overtime", s.prefs.overtime, |s| {
                s.run(|s| {
                    s.prefs.overtime ^= true;
                    s.preference()
                })
            }))
            .child(self.btn("Dismiss everywhere by default", s.prefs.all, |s| {
                s.run(|s| {
                    s.prefs.all ^= true;
                    s.preference()
                })
            }))
            .child(line("Alarm reliability", 19., self.fg))
            .child(self.note(&s.diagnostics));
        #[cfg(target_os = "android")]
        for (label, cmd) in [
            ("Notification settings", "settings"),
            ("Full-screen access", "full"),
            ("Exact alarm access", "exact"),
            ("Import local sound", "import"),
            ("Refresh diagnostics", "report"),
        ] {
            c = c.child(self.btn(label, false, move |s| {
                s.run(|s| {
                    s.diagnostics = native::bridge(cmd)?;
                    Ok(())
                })
            }))
        }
        #[cfg(windows)]
        {
            c = c.child(
                group()
                    .child(self.btn("Pin above", false, |s| {
                        s.run(|s| {
                            native::bridge("pin")?;
                            s.db.set("pin", "1")?;
                            Ok(())
                        })
                    }))
                    .child(self.btn("Unpin", false, |s| {
                        s.run(|s| {
                            native::bridge("unpin")?;
                            s.db.set("pin", "0")?;
                            Ok(())
                        })
                    })),
            );
            c=c.child(self.note("Closing this window leaves alarms running. Exit stops delivery until Tempo opens again.")).child(group().child(self.btn("Run at login",false,|s|s.run(|_|native::bridge("startup").map(drop)) )).child(self.btn("Disable login",false,|s|s.run(|_|native::bridge("disable").map(drop)))).child(self.btn("Exit fully",false,|s|s.run(|s|{native::bridge("exit")?;s.quit=true;Ok(())}))));
        }
        #[cfg(windows)]
        {
            c = c.child(
                group()
                    .child(self.btn("Missed: 10 min", false, |s| {
                        s.run(|s| {
                            s.db.set("grace", "600000")?;
                            s.message = "Ring up to 10 minutes late".into();
                            Ok(())
                        })
                    }))
                    .child(self.btn("Missed: 1 min", false, |s| {
                        s.run(|s| {
                            s.db.set("grace", "60000")?;
                            s.message = "Ring up to one minute late".into();
                            Ok(())
                        })
                    })),
            );
        }
        c = c.child(self.btn("Restore missing from backup", false, |s| {
            s.run(State::restore)
        }));
        c.child(self.btn("Export local data", false, |s| {
            s.run(|s| {
                let p = native::dir().join("backup.json");
                std::fs::write(&p, serde_json::to_vec_pretty(&s.items)?)?;
                s.message = p.display().to_string();
                Ok(())
            })
        }))
    }
}
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = s.prefs.theme == 0 || s.prefs.theme == 2 && cx.system_dark();
    let small = cx.window_size().0 < 720.;
    let [top, right, bottom, left] = cx.safe_area();
    let width = cx.window_size().0 - left - right;
    let height = cx.window_size().1 - top - bottom.max(cx.keyboard_inset());
    let tone = |a, b| Color::srgb(if dark { a } else { b });
    let p = Paint {
        bg: tone(0x1b1c21, 0xfaf8ff),
        panel: tone(0x22242d, 0xefedf6),
        bar: tone(0x262932, 0xe8e9f4),
        fg: tone(0xe3e2ea, 0x1b1c21),
        dim: tone(0xc4c5d0, 0x454751),
        button: tone(0x44464f, 0xdfe1ed),
        muted: tone(0x939397, 0x696a73),
        selected: tone(0x414659, 0xdce2fc),
        secondary: tone(0xe3bcdd, 0x78516f),
        contrast: tone(0x192e5e, 0xffffff),
        accent: if s.prefs.accent == 0 {
            tone(0xb3c6ff, 0x465e97)
        } else {
            oklch(
                if dark { 0.85 } else { 0.47 },
                0.10,
                [261., 165., 48., 238.][s.prefs.accent % 4],
            )
        },
        small,
        width,
        height,
    };
    let root = col()
        .w_full()
        .h_full()
        .fill(p.bg)
        .pt(top)
        .pl(left)
        .pr(right)
        .pb(bottom.max(cx.keyboard_inset()));
    if let Some(r) = &s.ring {
        let mut c = root
            .center()
            .gap(16.)
            .padding(30.)
            .child(line(&r.label, 28., p.fg))
            .child(digits(clock(s, s.now.utc, s.zone, true), 52., p.accent))
            .child(p.note(format!("Scheduled {}", clock(s, r.at, s.zone, true))));
        for (label, z, all) in [
            ("Snooze", true, s.prefs.all),
            ("Dismiss", false, s.prefs.all),
            (
                if s.prefs.all {
                    "Snooze here"
                } else {
                    "Snooze everywhere"
                },
                true,
                !s.prefs.all,
            ),
            (
                if s.prefs.all {
                    "Dismiss here"
                } else {
                    "Dismiss everywhere"
                },
                false,
                !s.prefs.all,
            ),
        ] {
            if !z || r.count < r.sound.limit {
                c = c.child(
                    p.btn(label, z, move |s| s.run(|s| s.respond(z, all)))
                        .grow(0.)
                        .w_full()
                        .h(60.),
                )
            }
        }
        return c;
    }
    p.layout(s, root)
}
fn dial(size: f32, fraction: f32, p: Paint, center: El) -> El {
    let arc = |amount: f32, color: Color| {
        let r = size / 2.;
        let points: Vec<[f32; 2]> = (0..=128)
            .map(|i| {
                let a = std::f32::consts::TAU * (i as f32 / 128. * amount - 0.25);
                [r + (r - 8.) * a.cos(), r + (r - 8.) * a.sin()]
            })
            .collect();
        rune::canvas(rune::Shape::new().stroke_with(points, false, 8., rune::LineCap::Round, color))
            .size(size, size)
            .absolute(0., 0.)
    };
    let mut circle = el().size(size, size).center().child(arc(1., p.button));
    if fraction > 0. {
        circle = circle.child(arc(fraction, p.accent))
    }
    circle.child(center)
}
fn glyph(i: usize, size: f32, c: Color) -> El {
    use rune::Icon;
    static ICONS: [Icon; 15] = [
        Icon {
            name: "tempo-0",
            view: 24.,
            body: r#"<path d="M12 2.5a9.5 9.5 0 1 1 0 19a9.5 9.5 0 1 1 0 -19M12 7v5l4 2" stroke="currentColor" fill="none" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>"#,
        },
        Icon {
            name: "tempo-1",
            view: 24.,
            body: r#"<path d="M12 5a8 8 0 1 1 0 16a8 8 0 1 1 0 -16M12 8v5l3 2M3 6l4 -4M17 2l4 4M7 20l-1 2M17 20l1 2" stroke="currentColor" fill="none" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>"#,
        },
        Icon {
            name: "tempo-2",
            view: 24.,
            body: r#"<path d="M5 4h14L5 20h14z" stroke="currentColor" fill="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>"#,
        },
        Icon {
            name: "tempo-3",
            view: 24.,
            body: r#"<path d="M12 6a8 8 0 1 1 0 16a8 8 0 1 1 0 -16M10 2h4M12 2v4M18 8l2 -2M12 14v-5" stroke="currentColor" fill="none" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>"#,
        },
        Icon {
            name: "tempo-4",
            view: 24.,
            body: r#"<path d="M9 4l1 -2h4l1 2 3 2 2 0 2 4 -2 2 0 2 1 2 -2 3 -3 0 -2 3h-4l-2 -3h-3l-2 -3 1 -2v-2l-2 -2 2 -4h2zM12 9a3 3 0 1 1 0 6a3 3 0 1 1 0 -6" stroke="currentColor" fill="none" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>"#,
        },
        Icon {
            name: "tempo-5",
            view: 24.,
            body: r#"<path d="M5 12h14M12 5v14" stroke="currentColor" fill="none" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>"#,
        },
        Icon {
            name: "tempo-6",
            view: 24.,
            body: r#"<path d="M6 9l6 6 6 -6" stroke="currentColor" fill="none" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>"#,
        },
        Icon {
            name: "tempo-7",
            view: 24.,
            body: r#"<path d="M6 15l6 -6 6 6" stroke="currentColor" fill="none" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>"#,
        },
        Icon {
            name: "tempo-8",
            view: 24.,
            body: r#"<path d="M8 5l11 7 -11 7z" stroke="currentColor" fill="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>"#,
        },
        Icon {
            name: "tempo-9",
            view: 24.,
            body: r#"<path d="M7 5h3v14h-3zM14 5h3v14h-3z" stroke="currentColor" fill="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>"#,
        },
        Icon {
            name: "bed",
            view: 24.,
            body: r#"<path d="M1 4h2v10h8V6h8q4 0 4 4v10h-2v-3H3v3H1zM7 6a3.4 3.4 0 1 1 0 6.8A3.4 3.4 0 0 1 7 6" fill="currentColor"/>"#,
        },
        Icon {
            name: "erase",
            view: 24.,
            body: r#"<path d="M2 12l6-7h14v14H8zM11 8l8 8m0-8l-8 8" stroke="currentColor" stroke-width="1.7" fill="none"/>"#,
        },
        Icon {
            name: "reset",
            view: 24.,
            body: r#"<path d="M12 4a8 8 0 1 1-5.6 2.3M16 1l-4 3 4 4" stroke="currentColor" stroke-width="2.1" fill="none"/>"#,
        },
        Icon {
            name: "close",
            view: 24.,
            body: r#"<path d="M5 5l14 14M5 19L19 5" stroke="currentColor" stroke-width="2" fill="none"/>"#,
        },
        Icon {
            name: "keypad",
            view: 24.,
            body: r#"<path d="M1 5h22v14H1zM4 9h2m2 0h2m2 0h2m2 0h2M4 12h2m2 0h2m2 0h2m2 0h2M7 15h10" stroke="currentColor" stroke-width="1.6" fill="none"/>"#,
        },
    ];
    rune::icon(&ICONS[i], size).color(c)
}

fn analog(s: &State, p: Paint) -> El {
    use chrono::Timelike;
    let t = s.zone.timestamp_millis_opt(s.now.utc).unwrap();
    let point = |fraction: f32, length: f32| {
        let a = std::f32::consts::TAU * fraction;
        [100. + a.sin() * length, 100. - a.cos() * length]
    };
    let mut face = rune::Shape::new();
    for i in 0..60 {
        let f = i as f32 / 60.;
        face = face.stroke_with(
            vec![point(f, if i % 5 == 0 { 82. } else { 90. }), point(f, 94.)],
            false,
            if i % 5 == 0 { 3. } else { 1. },
            rune::LineCap::Round,
            p.dim,
        );
    }
    let mins = t.minute() as f32 / 60.;
    for (f, len, w, c) in [
        (((t.hour() % 12) as f32 + mins) / 12., 48., 7., p.fg),
        (mins, 74., 4., p.fg),
        (t.second() as f32 / 60., 78., 2., p.accent),
    ] {
        if w > 2. || s.prefs.seconds {
            face = face.stroke_with(
                vec![[100., 100.], point(f, len)],
                false,
                w,
                rune::LineCap::Round,
                c,
            );
        }
    }
    el().size(200., 200.)
        .fill(p.panel)
        .radius(100.)
        .child(rune::canvas(face).size(200., 200.))
}

fn pair_qr(code: &str) -> El {
    let Ok(matrix) = qrcode::QrCode::new(code.as_bytes()) else {
        return el();
    };
    let n = matrix.width();
    let q = 5.;
    let w = (n + 8) as f32 * q;
    let mut shape = rune::Shape::new();
    let black = oklch(0., 0., 0.);
    for y in 0..n {
        let mut x = 0;
        while x < n {
            if matrix[(x, y)] == qrcode::Color::Light {
                x += 1;
                continue;
            }
            let from = x;
            while x < n && matrix[(x, y)] == qrcode::Color::Dark {
                x += 1
            }
            let b = (y as f32 + 4.5) * q;
            shape = shape.stroke_with(
                vec![[(from + 4) as f32 * q, b], [(x + 4) as f32 * q, b]],
                false,
                q,
                rune::LineCap::Butt,
                black,
            );
        }
    }
    el().size(w, w)
        .fill(oklch(1., 0., 0.))
        .child(rune::canvas(shape).size(w, w))
}

pub(super) fn delivery_status(ack: Option<i64>, received: bool, now: i64, at: i64) -> &'static str {
    match ack {
        Some(x) if x > now => "scheduled",
        Some(x) if x <= 0 => "⚠ unable to schedule",
        _ if at - now < 3600000 && received => "⚠ received, unconfirmed",
        _ if at - now < 3600000 => "⚠ unconfirmed",
        _ if received => "received, waiting for schedule",
        _ => "waiting",
    }
}
