use super::*;
use chrono::Timelike;
#[derive(Default)]
pub struct Layout {
    pub picker: bool,
    pub devices: bool,
    minutes: bool,
    menu: bool,
    pub(super) timer_input: String,
    new_timer: bool,
    previous: usize,
    pub selected_watch: String,
}

impl State {
    pub(crate) fn navigate(&mut self, page: usize) {
        if self.page != 4 {
            self.layout.previous = self.page;
        }
        self.layout.devices = false;
        self.network.code.clear();
        self.fields[5].clear();
        self.page = page;
        self.layout.menu = false;
        self.layout.new_timer = false;
        self.layout.picker = false;
        self.form = None;
        self.expanded.clear();
        self.message.clear();
        self.fields[0].clear();
        self.fields[2].clear();
        if page != 4
            && let Err(e) = self.db.set("lastPage", &page.to_string())
        {
            self.message = e.to_string()
        }
    }
    pub(super) fn go_back(&mut self) -> bool {
        if self.layout.menu {
            self.layout.menu = false
        } else if self.form.is_some() {
            self.form = None;
            self.layout.picker = false;
        } else if self.layout.new_timer {
            self.layout.new_timer = false
        } else if !self.expanded.is_empty() {
            self.expanded.clear()
        } else if self.layout.devices {
            self.layout.devices = false;
            self.network.code.clear();
            self.fields[5].clear()
        } else if self.page == 4 {
            self.navigate(self.layout.previous.max(1))
        } else {
            return false;
        }
        self.message.clear();
        true
    }
    pub(super) fn open_alarm(&mut self, e: Option<&Event>) {
        self.page = 1;
        self.edit(e);
        if e.is_none() {
            let hour = self.zone.timestamp_millis_opt(self.now.utc).unwrap().hour();
            self.fields[1] = TextEdit::new(format!("{:02}:00", (hour + 1) % 24))
        }
        self.layout.picker = true;
        self.layout.minutes = false;
    }
    fn input_ms(&self) -> i64 {
        let n = self.layout.timer_input.parse::<i64>().unwrap_or_default();
        ((n / 10000) * 3600 + (n / 100 % 100) * 60 + n % 100) * 1000
    }
    fn start_timer(&mut self, ms: i64) {
        self.run(|s| {
            s.edit(None);
            s.submit(Some(ms))?;
            s.layout.new_timer = false;
            s.layout.timer_input.clear();
            Ok(())
        })
    }
}

fn action(key: &str, label: &str, f: impl Fn(&mut State) + 'static) -> El {
    el().key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .center()
        .on_press(f)
}
pub(super) fn control(key: &str, cmd: &'static str) -> impl Fn(&mut State) + 'static {
    let k = key.to_string();
    move |s| s.run(|s| s.command(&k, cmd))
}
fn circle(size: f32, color: Color) -> El {
    el().size(size, size).radius(size / 2.).fill(color)
}
fn watch_time(ms: i64, fg: Color) -> El {
    let t = ms / 1000;
    let v = if t < 60 {
        format!("{t:02}")
    } else if t < 3600 {
        format!("{}:{:02}", t / 60, t % 60)
    } else {
        fmt(ms, false)
    };
    let size = match v.len() {
        0..=4 => 64.,
        5 => 56.,
        _ => 36.,
    };
    col()
        .center()
        .child(digits(&v, size, fg))
        .child(digits(format!("{:02}", ms / 10 % 100), 39., fg).pl(35.))
}
impl Paint {
    fn nav(self, s: &State) -> El {
        let mut nav = if self.small {
            row().w_full().h(80.).center_y().fill(self.bar)
        } else {
            col().w(110.).h_full().center().gap(14.).fill(self.bar)
        };
        let tabs: &[usize] = &[1, 2, 3];
        for &i in tabs {
            let selected = s.page == i;
            let ink = if selected { self.fg } else { self.dim };
            let width = if self.small {
                (self.width / 3.).floor()
            } else {
                110.
            };
            let b = col()
                .key(format!("tab{i}"))
                .role("button")
                .label(TABS[i])
                .focusable(true)
                .center()
                .gap(5.)
                .size(width, 68.)
                .child(
                    el().size((width - 8.).min(64.), 32.)
                        .center()
                        .radius(16.)
                        .fill(if selected { self.selected } else { self.bar })
                        .child(glyph(i, 24., ink)),
                )
                .child(line(TABS[i], if width < 71. { 11. } else { 13.5 }, ink))
                .on_press(move |s: &mut State| s.navigate(i));
            nav = nav.child(b);
        }
        nav
    }
    fn fab(self, key: &str, label: &str, icon: usize, f: impl Fn(&mut State) + 'static) -> El {
        action(key, label, f)
            .size(96., 96.)
            .radius(48.)
            .fill(self.accent)
            .child(glyph(icon, 24., self.contrast))
    }
    fn menu(self, s: &State) -> El {
        let mut menu = col()
            .w_full()
            .fill(self.bar)
            .padding(12.)
            .radius(20.)
            .gap(8.);
        menu = menu
            .child(
                self.btn("Settings", false, |s| s.navigate(4))
                    .key("settings"),
            )
            .child(self.note(&s.network.status));
        menu = menu.child(
            self.btn("Sync & devices", false, |s| {
                s.navigate(4);
                s.layout.devices = true
            })
            .key("sync-panel"),
        );
        #[cfg(windows)]
        if s.db.get("url").as_deref().is_ok_and(|u| u == sync::PUBLIC) {
            menu = menu.child(
                self.btn("Pair phone", true, |s| {
                    s.navigate(4);
                    s.layout.devices = true;
                    s.run(|s| s.connect("invite"))
                })
                .key("pair-phone"),
            );
        }
        #[cfg(target_os = "android")]
        {
            menu = menu.child(self.scan_button());
        }
        if s.page == 2 {
            menu = menu.child(self.btn("Custom timer", false, |s| {
                s.layout.menu = false;
                let ms = s.input_ms();
                s.edit(None);
                if ms > 0 {
                    s.fields[1] = TextEdit::new(fmt(ms, false))
                }
            }));
            for presets in [[30, 60, 180, 300], [600, 900, 1800, 3600]] {
                let mut g = group();
                for sec in presets {
                    g = g.child(
                        self.btn(
                            if sec == 30 {
                                "30 s".into()
                            } else {
                                format!("{} min", sec / 60)
                            },
                            false,
                            move |s| {
                                s.layout.menu = false;
                                s.start_timer(sec * 1000)
                            },
                        )
                        .key(format!("preset{sec}")),
                    )
                }
                menu = menu.child(g)
            }
            for (label, durations) in [("Saved", &s.prefs.presets), ("Recent", &s.prefs.recent)] {
                if !durations.is_empty() {
                    menu = menu.child(self.note(label))
                }
                for part in durations.chunks(3) {
                    let mut g = group();
                    for &ms in part {
                        g = g.child(self.btn(fmt(ms, false), false, move |s| {
                            s.layout.menu = false;
                            s.start_timer(ms)
                        }))
                    }
                    menu = menu.child(g)
                }
            }
        }
        if s.page == 3 {
            menu = menu.child(self.btn("New stopwatch", false, |s| {
                s.layout.menu = false;
                s.edit(None)
            }));
            for (e, v, _) in watches(s) {
                let k = e.key.clone();
                menu = menu.child(
                    group()
                        .child(self.btn(&v.label, false, move |s| {
                            s.layout.selected_watch = k.clone();
                            s.layout.menu = false
                        }))
                        .child(self.btn("CSV", false, control(&e.key, "CSV")))
                        .child(self.btn("Delete", false, control(&e.key, "Delete"))),
                );
            }
        }
        menu
    }
    fn keypad(self, s: &State) -> El {
        // Size to the remaining viewport including the undo row, messages,
        // safe area, navigation, header and the fixed play button.
        let undo = if s.undo.is_some() { 56. } else { 0. };
        let message = if s.message.is_empty() { 0. } else { 56. };
        let height = self.height
            - 64.
            - self.play_height()
            - 14.
            - if self.small { 80. } else { 0. }
            - undo
            - message;
        let side = height < 295. && self.content_width() >= 456.;
        let max_keys = if side {
            height
        } else {
            (height * 0.74).min(height - 72.)
        };
        let size = ((self.content_width() - 24.) / 3.)
            .min((max_keys - 12.) / 4.)
            .clamp(44., 111.);
        let mut keys = col().gap(4.).center();
        for chunk in [
            "1", "2", "3", "4", "5", "6", "7", "8", "9", "00", "0", "erase",
        ]
        .chunks(3)
        {
            let mut r = row().gap(4.);
            for &k in chunk {
                let erase = k == "erase";
                let b = action(
                    &format!("digit{k}"),
                    if erase { "Backspace" } else { k },
                    move |s| {
                        let input = &mut s.layout.timer_input;
                        if erase {
                            input.pop();
                        } else if !input.is_empty() || !k.starts_with('0') {
                            input.push_str(k);
                            input.truncate(6);
                        }
                    },
                )
                .size(size, size)
                .radius(size / 2.)
                .fill(if erase { self.selected } else { self.panel })
                .child(if erase {
                    glyph(11, 22., self.fg)
                } else {
                    digits(k, (size * 0.46).min(35.), self.fg)
                });
                r = r.child(b);
            }
            keys = keys.child(r)
        }
        let digits6 = format!("{:0>6}", s.layout.timer_input);
        let display_width = self.content_width() - if side { size * 3. + 28. } else { 0. };
        let font = (display_width * 0.165).clamp(22., 56.);
        let mut display = row().center().gap(font * 0.22);
        for (i, unit) in ["h", "m", "s"].iter().enumerate() {
            let c = if 6 - i * 2 > s.layout.timer_input.len() + 1 {
                self.muted
            } else {
                self.accent
            };
            display = display.child(
                row()
                    .center_y()
                    .child(digits(&digits6[i * 2..i * 2 + 2], font, c))
                    .child(line(*unit, font * 0.41, c).pt(font * 0.39)),
            )
        }
        if side {
            row().w_full().center().gap(20.).child(display).child(keys)
        } else {
            col()
                .w_full()
                .center()
                .child(
                    row()
                        .w_full()
                        .h((height - 4. * size - 12.).clamp(68., 235.))
                        .center()
                        .child(display),
                )
                .child(keys)
        }
    }
    fn play_height(self) -> f32 {
        if self.height < 620. { 84. } else { 128. }
    }
    fn available(self) -> f32 {
        (self.height - if self.small { 286. } else { 206. }).max(290.)
    }
    fn content_width(self) -> f32 {
        if self.small {
            self.width - 32.
        } else {
            (self.width - 186.).min(760.)
        }
    }
    fn stopwatch(self, s: &State) -> (El, El) {
        let selected = watches(s)
            .find(|(e, _, _)| e.key == s.layout.selected_watch)
            .or_else(|| watches(s).next());
        let ms = selected.map_or(0, |(_, _, t)| t.total(&s.now));
        let has_laps = selected.is_some_and(|(_, _, t)| !t.laps.is_empty());
        let size = (self.content_width() - 38.)
            .min(self.available())
            .min(if has_laps { 210. } else { 290. });
        let face = dial(
            size,
            (ms % 60000) as f32 / 60000.,
            self,
            watch_time(ms, self.fg),
        );
        let mut body = col().w_full().center().gap(8.).child(
            row()
                .w_full()
                .center()
                .h(if has_laps { size } else { self.available() })
                .child(face),
        );
        let mut actions = row().w_full().center().gap(16.);
        if let Some((e, v, t)) = selected {
            if v.label != "Stopwatch" {
                body = body.child(self.note(&v.label))
            }
            if has_laps {
                let splits = t.splits();
                for (i, d) in splits.iter().enumerate().rev() {
                    body = body.child(
                        group()
                            .child(line(format!("#{}", i + 1), 15., self.dim).grow(1.))
                            .child(digits(fmt(*d, true), 15., self.fg))
                            .child(digits(fmt(t.laps[i], true), 15., self.dim)),
                    )
                }
                body = body.child(self.note(format!(
                    "Best {}   Slowest {}   Mean {}",
                    fmt(*splits.iter().min().unwrap(), true),
                    fmt(*splits.iter().max().unwrap(), true),
                    fmt(splits.iter().sum::<i64>() / splits.len() as i64, true)
                )));
                for (i, pair) in splits.windows(2).enumerate() {
                    body = body.child(self.note(format!("#{}   {:+} ms", i + 2, pair[1] - pair[0])))
                }
            }
            let running = t.running();
            let cmd = if running { "Pause" } else { "Start" };
            actions = actions
                .child(
                    action("reset", "Reset", control(&e.key, "Reset"))
                        .size(56., 56.)
                        .radius(28.)
                        .fill(self.selected)
                        .child(glyph(12, 24., self.fg)),
                )
                .child(
                    action("toggle", cmd, control(&e.key, cmd))
                        .size((self.width - 196.).clamp(80., 152.), 96.)
                        .radius(if running { 32. } else { 48. })
                        .fill(self.accent)
                        .child(glyph(if running { 9 } else { 8 }, 24., self.contrast)),
                )
                .child(if running {
                    action("lap", "Lap", control(&e.key, "Lap"))
                        .size(56., 56.)
                        .radius(28.)
                        .fill(self.selected)
                        .child(glyph(3, 24., self.fg))
                } else {
                    action("csv", "Export CSV", control(&e.key, "CSV"))
                        .size(56., 56.)
                        .radius(28.)
                        .fill(self.selected)
                        .child(line("CSV", 14., self.fg))
                });
        } else {
            actions = actions.child(self.fab("new", "Start stopwatch", 8, |s| {
                s.edit(None);
                s.run(|s| s.submit(None))
            }))
        }
        (body, actions)
    }

    fn picker(self, s: &State) -> El {
        let (h, m) = parse_time(s);
        let mins = s.layout.minutes;
        let twelve = s.prefs.twelve;
        let mut top = row().center().gap(7.);
        for (i, value) in [if twelve { (h + 11) % 12 + 1 } else { h }, m]
            .into_iter()
            .enumerate()
        {
            if i == 1 {
                top = top.child(digits(":", 46., self.fg))
            }
            top = top.child(
                action(
                    if i == 0 { "hours" } else { "minutes" },
                    if i == 0 { "Hour" } else { "Minute" },
                    move |s| s.layout.minutes = i == 1,
                )
                .size(if self.width < 350. { 77. } else { 94. }, 80.)
                .radius(9.)
                .fill(if mins == (i == 1) {
                    if s.prefs.theme == 0 {
                        Color::srgb(0x334879)
                    } else {
                        self.selected
                    }
                } else {
                    self.button
                })
                .child(digits(format!("{value:02}"), 53., self.fg)),
            )
        }
        if twelve {
            let mut period = col().gap(2.);
            for (p, label) in [(0, "AM"), (1, "PM")] {
                let on = h / 12 == p;
                period = period.child(
                    action(label, label, move |s| set_time(s, h % 12 + 12 * p, m))
                        .size(48., 39.)
                        .radius(7.)
                        .fill(if on {
                            if s.prefs.theme == 0 {
                                Color::srgb(0x603f5a)
                            } else {
                                self.selected
                            }
                        } else {
                            self.bg
                        })
                        .child(line(label, 16., if on { self.fg } else { self.dim })),
                )
            }
            top = top.child(period);
        }
        let size = (self.width - 68.).min(256.);
        let r = size / 2.;
        let a = std::f32::consts::TAU * (if mins { m as f32 / 60. } else { h as f32 / 12. });
        let len = if !mins && !twelve && (h == 0 || h > 12) {
            r - 68.
        } else {
            r - 28.
        };
        let end = [r + a.sin() * len, r - a.cos() * len];
        let mut dial = circle(size, self.button)
            .key("dial")
            .label("Select time")
            .child(
                rune::canvas(rune::Shape::new().stroke_with(
                    vec![[r, r], end],
                    false,
                    2.,
                    rune::LineCap::Round,
                    self.accent,
                ))
                .size(size, size)
                .absolute(0., 0.),
            )
            .child(circle(8., self.accent).absolute(r - 4., r - 4.))
            .child(circle(46., self.accent).absolute(end[0] - 23., end[1] - 23.));
        for i in 0..if mins || twelve { 12 } else { 24 } {
            let angle = std::f32::consts::TAU * (i % 12) as f32 / 12.;
            let length = if i >= 12 { r - 68. } else { r - 28. };
            let value = if mins {
                i * 5
            } else if i == 0 {
                12
            } else if i == 12 {
                0
            } else {
                i
            };
            let on = if mins {
                m == value
            } else if twelve {
                h % 12 == value % 12
            } else {
                h == value
            };
            let label = if mins || value == 0 {
                format!("{value:02}")
            } else {
                value.to_string()
            };
            dial = dial.child(
                el().size(34., 34.)
                    .center()
                    .absolute(
                        r + angle.sin() * length - 17.,
                        r - angle.cos() * length - 17.,
                    )
                    .child(line(
                        label,
                        if i >= 12 { 12. } else { 15. },
                        if on { self.contrast } else { self.fg },
                    )),
            )
        }
        dial = dial.on_drag(move |s: &mut State, d, _| {
            if d.cancelled() {
                return;
            }
            let x = d.x - r;
            let y = r - d.y;
            let radius = x.hypot(y);
            if radius < 15. || radius > r + 20. {
                return;
            }
            let angle = x.atan2(y).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
            if mins {
                let minute = (angle * 60.).round() as u32 % 60;
                set_time(s, h, minute)
            } else {
                let hour = (angle * 12.).round() as u32 % 12;
                let hour = if twelve {
                    hour + h / 12 * 12
                } else if radius < r - 48. {
                    (hour + 12) % 12 + if hour == 0 { 0 } else { 12 }
                } else if hour == 0 {
                    12
                } else {
                    hour
                };
                set_time(s, hour, m);
                if d.phase == rune::Phase::Up {
                    s.layout.minutes = true;
                }
            }
        });
        let mut picker = col()
            .w((self.width - 32.).min(328.))
            .radius(28.)
            .fill(self.bar)
            .padding(18.)
            .pb(12.)
            .gap(24.)
            .child(line("Select time", 14., self.dim))
            .child(row().w_full().center().child(top))
            .child(row().w_full().pt(12.).center().child(dial));
        if !s.message.is_empty() {
            picker = picker.child(self.note(&s.message))
        }
        picker.child(
            group()
                .child(
                    action("manual", "Enter time and details", |s| {
                        s.layout.picker = false
                    })
                    .size(48., 48.)
                    .child(glyph(14, 23., self.dim)),
                )
                .child(el().grow(1.))
                .child(
                    action("cancel", "Cancel", |s| {
                        s.go_back();
                    })
                    .size(77., 48.)
                    .child(line("Cancel", 15., self.accent)),
                )
                .child(
                    action("save", "OK", |s| {
                        s.run(|s| {
                            let f = s.form.as_mut().unwrap();
                            if f.key.is_empty() {
                                f.key = id()
                            }
                            let key = f.key.clone();
                            s.submit(None)?;
                            s.layout.picker = false;
                            s.expanded = key;
                            Ok(())
                        })
                    })
                    .size(48., 48.)
                    .child(line("OK", 15., self.accent)),
                ),
        )
    }
    pub(super) fn layout(self, s: &State, root: El) -> El {
        if s.layout.picker && s.form.is_some() {
            return root
                .fill(if s.prefs.theme == 0 {
                    Color::srgb(0x0b0c0e)
                } else {
                    self.bg
                })
                .child(
                    col()
                        .key("alarm-dialog")
                        .w_full()
                        .h_full()
                        .scroll(ScrollSpec::default())
                        .center()
                        .child(self.picker(s)),
                );
        }
        let page = s.page;
        let timers: Vec<_> =
            if page == 2 && !s.layout.new_timer && !s.layout.menu && s.form.is_none() {
                s.items
                    .iter()
                    .filter_map(|e| {
                        let v = e.value.as_ref()?;
                        matches!(&v.item,Item::Session(t) if t.duration.is_some()).then_some((e, v))
                    })
                    .collect()
            } else {
                Vec::new()
            };
        let gap = 16.;
        let available = self.width - 110. - 48.;
        let columns = if cfg!(windows) && !self.small {
            (((available + gap) / (300. + gap)).floor() as usize)
                .min(timers.len())
                .max(1)
        } else {
            1
        };
        let grid = columns > 1;
        let pad = if grid {
            24.
        } else if self.small {
            16.
        } else {
            ((self.width - 110. - 760.) / 2.).max(38.)
        };
        let mut header = row()
            .w_full()
            .h(64.)
            .center_y()
            .pl(pad + 8.)
            .pr((pad - 18.).max(0.));
        let title = if s.form.is_some() {
            ["", "Set alarm", "Set timer", "New stopwatch"][page]
        } else {
            TABS[page]
        };
        header = header.child(line(title, 22., self.fg).grow(1.));
        if s.network.status.starts_with("Offline") || !self.small {
            header = header.child(self.note(if self.small {
                "Offline"
            } else {
                &s.network.status
            }))
        }
        if s.form.is_some() || page == 4 || s.layout.new_timer {
            header = header.child(
                action("back", "Close", |s| {
                    s.go_back();
                })
                .size(48., 48.)
                .child(glyph(13, 22., self.dim)),
            )
        } else {
            let mut dots = col().center().gap(2.);
            for _ in 0..3 {
                dots = dots.child(circle(4., self.dim))
            }
            header = header.child(
                action("menu", "More options", |s| s.layout.menu = !s.layout.menu)
                    .size(48., 48.)
                    .child(dots),
            );
        }
        let mut main = col()
            .key("main-content")
            .min_h(0.)
            .min_w(0.)
            .grow(1.)
            .child(header);
        let mut c = col()
            .key(format!(
                "page{page}-{}-{}-{}-{}",
                s.form.is_some(),
                s.layout.new_timer,
                s.layout.menu,
                s.expanded
            ))
            .w_full()
            .min_h(0.)
            .grow(1.)
            .scroll(ScrollSpec::default())
            .px(pad)
            .pt(8.)
            .pb(4.)
            .gap(if grid { gap } else { 8. });
        let mut fab = None;
        let mut footer = 128.;
        if !s.message.is_empty() {
            c = c.child(line(&s.message, 15., self.accent).wrap_anywhere())
        }
        if let Some(f) = &s.form {
            c = c.child(self.form(s, f))
        } else if s.layout.menu {
            c = c.child(self.menu(s))
        } else {
            if s.undo.is_some() {
                c = c.child(
                    self.btn("Undo delete", false, |s| {
                        s.run(|s| {
                            let v = s.undo.take().unwrap();
                            s.save(id(), String::new(), Some(v))
                        })
                    })
                    .grow(0.),
                )
            }
            match page {
                1 => {
                    let mut alarms: Vec<_> = s
                        .items
                        .iter()
                        .filter_map(|e| {
                            let v = e.value.as_ref()?;
                            if let Item::Alarm(a) = &v.item {
                                Some((a.minute, e, v))
                            } else {
                                None
                            }
                        })
                        .collect();
                    alarms.sort_by_key(|(minute, _, _)| *minute);
                    if alarms.is_empty() {
                        c = c.child(
                            col()
                                .w_full()
                                .center()
                                .gap(16.)
                                .pt(80.)
                                .child(glyph(1, 82., self.dim))
                                .child(line("No alarms", 22., self.fg)),
                        )
                    }
                    for (_, e, v) in alarms {
                        c = c.child(self.item(s, e, v, false).key(&e.key))
                    }
                    fab = Some(self.fab("new", "New alarm", 5, |s| s.open_alarm(None)));
                }
                2 => {
                    if !timers.is_empty() {
                        if grid {
                            let width = ((available + gap) / columns as f32 - gap).floor();
                            let tile = Paint { width, ..self };
                            for group in timers.chunks(columns) {
                                let mut strip = row().w_full().gap(gap);
                                for (e, v) in group {
                                    strip =
                                        strip.child(tile.item(s, e, v, true).w(width).key(&e.key));
                                }
                                c = c.child(strip);
                            }
                            footer = 76.;
                        } else {
                            for (e, v) in timers {
                                c = c.child(self.item(s, e, v, false).key(&e.key));
                            }
                        }
                        fab = Some(
                            self.fab("new", "New timer", 5, |s| {
                                s.layout.new_timer = true;
                                s.layout.timer_input.clear()
                            })
                            .size(if grid { 56. } else { 96. }, if grid { 56. } else { 96. }),
                        );
                    } else {
                        footer = self.play_height();
                        c = c.child(self.keypad(s));
                        let ms = s.input_ms();
                        fab = Some(if ms == 0 {
                            el()
                        } else {
                            self.fab("start-timer", "Start timer", 8, move |s| s.start_timer(ms))
                                .size(footer * 0.75, footer * 0.75)
                        });
                    }
                }
                3 => {
                    let (body, actions) = self.stopwatch(s);
                    c = c.child(body);
                    fab = Some(actions)
                }
                _ => c = c.child(self.settings(s)),
            }
        }
        main = main.child(c);
        if let Some(fab) = fab {
            main = main.child(row().w_full().h(footer).center().child(fab))
        }
        let nav = self.nav(s);
        if self.small {
            root.fill(self.bar)
                .child(main.w_full().fill(self.bg))
                .child(nav)
        } else {
            root.child(row().w_full().h_full().child(nav).child(main.h_full()))
        }
    }
}
fn parse_time(s: &State) -> (u32, u32) {
    let (h, m) = s.fields[1].text.split_once(':').unwrap_or(("07", "00"));
    (h.parse().unwrap_or(7), m.parse().unwrap_or(0))
}
fn set_time(s: &mut State, h: u32, m: u32) {
    s.fields[1] = TextEdit::new(format!("{h:02}:{m:02}"))
}
fn watches(s: &State) -> impl Iterator<Item = (&Event, &Entry, &Session)> {
    s.items.iter().filter_map(|e| {
        let v = e.value.as_ref()?;
        if let Item::Session(t) = &v.item
            && t.duration.is_none()
        {
            Some((e, v, t))
        } else {
            None
        }
    })
}
