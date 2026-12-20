use super::*;
use rune::{Key, KeyEvent, ScrollSpec};
const TABS: [&str; 5] = ["Clock", "Alarms", "Timers", "Stopwatch", "Settings"];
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
        Key::Escape if s.form.is_some() => s.form = None,
        Key::Text(t) if e.mods.alt && ["1", "2", "3", "4", "5"].contains(&t.as_str()) => {
            s.page = t.parse::<usize>().unwrap() - 1;
            s.form = None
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
        let mut c = self.card().padding(20.);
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
                    31 => "Mon to Fri".into(),
                    96 => "Sat, Sun".into(),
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
                let ink = if active { self.accent } else { self.dim };
                let k = key.clone();
                let toggle = el()
                    .role("switch")
                    .label("Alarm enabled")
                    .checked(active)
                    .focusable(true)
                    .size(54., 48.)
                    .center()
                    .child(
                        el().size(54., 32.)
                            .radius(16.)
                            .fill(if active { self.accent } else { self.button })
                            .child(
                                el().key(format!("knob{k}"))
                                    .motion(rune::tok::motion::SNAPPY)
                                    .size(24., 24.)
                                    .radius(12.)
                                    .fill(if active { self.bg } else { self.dim })
                                    .absolute(if active { 26. } else { 4. }, 4.),
                            ),
                    )
                    .on_press(move |s: &mut State| s.run(|s| s.command(&k, "Toggle")));
                let edit = e.clone();
                let mut face = row()
                    .gap(4.)
                    .center_y()
                    .grow(1.)
                    .role("button")
                    .label("Edit alarm")
                    .focusable(true)
                    .on_press(move |s: &mut State| s.edit(Some(&edit)))
                    .child(digits(time, 52., ink));
                if s.prefs.twelve {
                    face = face.child(line(if a.minute < 720 { "AM" } else { "PM" }, 17., ink))
                }
                c = c.child(group().child(face).child(toggle)).child(
                    group()
                        .role("button")
                        .label("Alarm details")
                        .focusable(true)
                        .on_press(expand())
                        .child(
                            line(format!("{label}  ·  {}", v.label), 15., self.fg)
                                .grow(1.)
                                .truncate(),
                        )
                        .child(glyph(if open { 7 } else { 6 }, 22., self.dim)),
                );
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
                let remaining = t.remaining(&s.now);
                let done = remaining.is_some_and(|m| m <= 0);
                let shown = remaining
                    .map(|m| if s.prefs.overtime { m } else { m.max(0) })
                    .unwrap_or_else(|| t.total(&s.now));
                let running = t.running() && !done;
                c = c.child(
                    group()
                        .role("button")
                        .label("Session actions")
                        .focusable(true)
                        .on_press(expand())
                        .child(line(&v.label, 18., self.fg).truncate().grow(1.))
                        .child(glyph(if open { 7 } else { 6 }, 22., self.dim)),
                );
                let mut controls = row().w_full().center().gap(16.);
                if let Some(ms) = remaining {
                    let display = fmt(shown, false);
                    let display = display.strip_prefix("00:").unwrap_or(&display);
                    let mut center = col().center().gap(6.).child(digits(
                        display,
                        if display.len() > 6 { 36. } else { 53. },
                        self.fg,
                    ));
                    if running {
                        center = center.child(
                            self.note(format!("Ends {}", clock(s, s.now.utc + ms, s.zone, true))),
                        )
                    }
                    c = c.child(row().w_full().center().child(dial(
                        if self.small { 214. } else { 260. },
                        (ms as f32 / t.duration.unwrap().max(1) as f32).clamp(0., 1.),
                        self,
                        center,
                    )));
                    if running {
                        c = c.child(self.receipt(s, e, v, s.now.utc + ms))
                    }
                    if !done {
                        controls = controls.child(button("+1m", false).grow(0.).min_w(72.))
                    }
                } else {
                    c = c.child(row().w_full().h(160.).center().child(digits(
                        fmt(shown, true),
                        if self.small { 36. } else { 68. },
                        self.fg,
                    )));
                    if running {
                        controls = controls.child(button("Lap", false).grow(0.).min_w(72.))
                    }
                    if !t.laps.is_empty() {
                        let splits = t.splits();
                        c = c.child(self.note(format!(
                            "Best {}   Slowest {}   Mean {}",
                            fmt(*splits.iter().min().unwrap(), true),
                            fmt(*splits.iter().max().unwrap(), true),
                            fmt(splits.iter().sum::<i64>() / splits.len() as i64, true)
                        )));
                        for (i, d) in splits.iter().enumerate().rev() {
                            c = c.child(self.note(format!(
                                "#{}   {}   Σ {}   {:+} ms",
                                i + 1,
                                fmt(*d, true),
                                fmt(t.laps[i], true),
                                if i == 0 { 0 } else { d - splits[i - 1] }
                            )))
                        }
                        foot = foot.child(button("CSV", false))
                    }
                }
                let a = if done {
                    "Restart"
                } else if running {
                    "Pause"
                } else {
                    "Start"
                };
                let k = key.clone();
                controls = controls.child(
                    el().size(74., 74.)
                        .radius(if running { 24. } else { 37. })
                        .center()
                        .role("button")
                        .label(a)
                        .focusable(true)
                        .fill(self.accent)
                        .child(glyph(if running { 9 } else { 8 }, 36., self.bg))
                        .on_press(move |s: &mut State| s.run(|s| s.command(&k, a))),
                );
                c = c.child(controls.child(button("Reset", false).grow(0.).min_w(72.)));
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
                if remaining.is_some() && !done {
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
        let mut face = col()
            .w_full()
            .center()
            .pt(if self.small { 22. } else { 40. })
            .pb(20.)
            .gap(8.)
            .child(if s.prefs.analogue {
                analog(s, self)
            } else {
                digits(
                    clock(s, s.now.utc, s.zone, s.prefs.seconds),
                    if self.small {
                        if s.prefs.twelve { 42. } else { 61. }
                    } else if s.prefs.twelve {
                        76.
                    } else {
                        98.
                    },
                    self.fg,
                )
            })
            .child(line(local.format("%a, %-d %B").to_string(), 18., self.fg));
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
    fn settings(self, s: &State) -> El {
        let mut c = col()
            .w_full()
            .gap(12.)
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
        c = c
            .child(line("Devices", 19., self.fg))
            .child(self.note(format!(
                "{}  •  revision {}  {}",
                s.network.status,
                if s.rev.is_empty() { "0" } else { &s.rev },
                s.db.get("last").unwrap_or_default()
            )));
        if s.db.get("url").unwrap_or_default().is_empty() {
            c = c
                .child(self.input(s, 3, "https://your-worker.workers.dev"))
                .child(self.input(s, 6, "Tempo Access Gateway").secure())
                .child(self.input(s, 5, "Single-use pairing code").secure())
                .child(self.btn("Pair device", true, |s| s.run(|s| s.connect("join"))))
        } else {
            c = c
                .child(
                    group()
                        .child(self.btn("Sync now", true, |s| s.run(|s| s.connect(""))))
                        .child(self.btn("Pair another", false, |s| s.run(|s| s.connect("invite")))),
                )
                .child(self.note(&s.network.code));
            if !s.network.code.is_empty() {
                c = c
                    .child(row().w_full().center().child(pair_qr(&s.network.code)))
                    .child(
                        self.note("Single use • expires in five minutes. Scan to copy the code."),
                    );
            }
            c = c.child(self.input(s, 0, "Device name")).child(self.btn(
                "Rename this device",
                false,
                |s| s.run(|s| s.connect("rename")),
            ));
            for d in &s.devices {
                let id = d.id.clone();
                c = c.child(self.note(format!(
                    "{} • last seen {} {}",
                    d.name,
                    d.seen,
                    if d.revoked > 0 { "Revoked" } else { "" }
                )));
                if d.revoked == 0 && id != s.now.device {
                    c = c.child(self.btn("Revoke", false, move |s| {
                        s.run(|s| {
                            s.fields[0] = TextEdit::new(&id);
                            s.connect("revoke")
                        })
                    }))
                }
            }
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
    let tone = |a, b| oklch(if dark { a } else { b }, 0.013, 285.);
    let p = Paint {
        bg: tone(0.18, 0.985),
        panel: tone(0.24, 0.95),
        fg: tone(0.97, 0.17),
        dim: tone(0.74, 0.44),
        button: tone(0.32, 0.9),
        accent: oklch(
            if dark { 0.85 } else { 0.47 },
            0.10,
            [293., 165., 48., 238.][s.prefs.accent % 4],
        ),
        small,
    };
    let [top, right, bottom, left] = cx.safe_area();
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
    let mut nav = if small {
        row().w_full().h(80.).center_y().fill(p.panel)
    } else {
        col().w(110.).h_full().center().gap(18.).fill(p.panel)
    };
    for (i, name) in TABS.iter().enumerate() {
        let selected = s.page == i;
        let label = if small {
            ["Clock", "Alarm", "Timer", "Stopwatch", "Settings"][i]
        } else {
            name
        };
        let mut b = col()
            .role("button")
            .focusable(true)
            .label(*name)
            .key(format!("tab{i}"))
            .center()
            .gap(5.)
            .h(66.)
            .child(
                el().size(if small { 54. } else { 64. }, 32.)
                    .radius(18.)
                    .center()
                    .fill(if selected {
                        oklch(if dark { 0.39 } else { 0.88 }, 0.065, 293.)
                    } else {
                        p.panel
                    })
                    .child(glyph(i, 23., if selected { p.fg } else { p.dim })),
            )
            .child(line(
                label,
                if small { 11. } else { 13. },
                if selected { p.fg } else { p.dim },
            ))
            .on_press(move |s: &mut State| {
                s.page = i;
                s.form = None;
                s.expanded.clear();
                s.message.clear();
                s.fields[0].clear();
                s.fields[2].clear()
            });
        b = if small {
            b.w(((cx.window_size().0 - left - right) / 5.).floor())
        } else {
            b.w_full()
        };
        nav = nav.child(b)
    }
    let pad = if small {
        16.
    } else {
        ((cx.window_size().0 - 110. - 760.) / 2.).max(38.)
    };
    let mut c = col()
        .key(format!("page{}{}", s.page, s.form.is_some()))
        .w_full()
        .min_h(0.)
        .grow(1.)
        .scroll(ScrollSpec::default())
        .px(pad)
        .pt(16.)
        .pb(18.)
        .gap(12.);
    if s.undo.is_some() {
        c = c.child(
            p.btn("Undo delete", false, |s| {
                s.run(|s| {
                    let v = s.undo.take().unwrap();
                    s.save(id(), String::new(), Some(v))
                })
            })
            .grow(0.),
        )
    }
    if !s.message.is_empty() {
        c = c.child(line(&s.message, 15., p.accent).wrap_anywhere())
    }
    if let Some(f) = &s.form {
        c = c.child(p.form(s, f))
    } else if s.page == 0 {
        c = c.child(p.home(s))
    } else if s.page == 4 {
        c = c.child(p.settings(s))
    } else {
        let mut empty = true;
        for e in &s.items {
            if let Some(v) = &e.value {
                let page = match &v.item {
                    Item::Alarm(_) => 1,
                    Item::Session(t) if t.duration.is_some() => 2,
                    Item::Session(_) => 3,
                    _ => 0,
                };
                if page == s.page {
                    empty = false;
                    c = c.child(p.item(s, e, v).key(&e.key))
                }
            }
        }
        if empty {
            let mut blank = col().w_full().center().gap(20.).pt(55.).pb(30.);
            if s.page == 1 {
                blank = blank
                    .child(glyph(1, 100., p.accent))
                    .child(line("No alarms", 24., p.fg))
            } else if s.page == 2 {
                blank = blank
                    .child(digits("00:00:00", if small { 54. } else { 84. }, p.fg))
                    .child(p.note("Hours        Minutes        Seconds"))
            } else {
                blank = blank.child(dial(
                    if small { 254. } else { 320. },
                    1.,
                    p,
                    col().center().gap(8.).child(digits("00:00.00", 48., p.fg)),
                ))
            }
            c = c.child(blank);
        }
        if s.page == 2 {
            for presets in [[30, 60, 180, 300], [600, 900, 1800, 3600]] {
                let mut g = group();
                for sec in presets {
                    g = g.child(
                        p.btn(
                            if sec < 60 {
                                "30 s".into()
                            } else {
                                format!("{} min", sec / 60)
                            },
                            false,
                            move |s| {
                                s.run(|s| {
                                    s.edit(None);
                                    s.submit(Some(sec * 1000))
                                })
                            },
                        )
                        .key(format!("preset{sec}")),
                    )
                }
                c = c.child(g)
            }
            for (label, durations) in [("Saved", &s.prefs.presets), ("Recent", &s.prefs.recent)] {
                if !durations.is_empty() {
                    c = c.child(p.note(label));
                }
                for part in durations.chunks(3) {
                    let mut g = group();
                    for &ms in part {
                        g = g.child(p.btn(fmt(ms, false), false, move |s| {
                            s.run(|s| {
                                s.edit(None);
                                s.submit(Some(ms))
                            })
                        }))
                    }
                    c = c.child(g)
                }
            }
        }
    }
    let title = if s.form.is_some() {
        ["", "Set alarm", "Set timer", "New stopwatch"][s.page]
    } else {
        TABS[s.page]
    };
    let mut main = col()
        .grow(1.)
        .min_h(0.)
        .min_w(0.)
        .child(
            row()
                .w_full()
                .px(pad + 4.)
                .pt(14.)
                .pb(4.)
                .center_y()
                .child(line(title, 25., p.fg).grow(1.))
                .child(line(&s.network.status, 13., p.dim).truncate()),
        )
        .child(c);
    if s.form.is_none() && s.page != 4 {
        let watch = s.page == 3
            && !s.items.iter().any(
                |e| matches!(&e.value,Some(Entry{item:Item::Session(t),..})if t.duration.is_none()),
            );
        main = main.child(
            row().w_full().h(94.).center().child(
                el().key("new")
                    .role("button")
                    .label(["Add city", "New alarm", "New timer", "New stopwatch"][s.page])
                    .focusable(true)
                    .size(70., 70.)
                    .radius(24.)
                    .center()
                    .fill(p.accent)
                    .child(glyph(if watch { 8 } else { 5 }, 34., p.bg))
                    .on_press(move |s: &mut State| {
                        if s.page == 0 {
                            s.expanded = if s.expanded == "zones" {
                                String::new()
                            } else {
                                "zones".into()
                            }
                        } else {
                            s.edit(None);
                            if watch {
                                s.run(|s| s.submit(None))
                            }
                        }
                    }),
            ),
        )
    }
    if small {
        root.child(main.w_full()).child(nav)
    } else {
        root.child(row().w_full().h_full().child(nav).child(main.h_full()))
    }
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
    static ICONS: [Icon; 10] = [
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
            body: r#"<path d="M5 3h14M5 21h14M7 3v4l5 5 -5 5v4M17 3v4l-5 5 5 5v4M9 7h6" stroke="currentColor" fill="none" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>"#,
        },
        Icon {
            name: "tempo-3",
            view: 24.,
            body: r#"<path d="M12 6a8 8 0 1 1 0 16a8 8 0 1 1 0 -16M10 2h4M12 2v4M18 8l2 -2M12 14l3 -4" stroke="currentColor" fill="none" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>"#,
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
    let q = 6.;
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
