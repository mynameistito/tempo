use super::*;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
fn tap(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("Missing {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1. / 60.);
}
#[test]
fn real_rune_navigation_and_validation() {
    for (w, h, scale) in [
        (360., 800., 1.),
        (412., 915., 2.),
        (800., 600., 1.25),
        (1280., 720., 1.),
        (1920., 1080., 1.5),
    ] {
        let mut rt = Runtime::new(init(), ui::view, (w, h), Env::new(true, scale));
        rt.on_key = Some(ui::key);
        rt.set_system_text_scale(if w == 412. { 1.25 } else { 1. });
        rt.frame(0.);
        tap(&mut rt, "tab1");
        assert_eq!(rt.state.page, 1);
        tap(&mut rt, "new");
        assert!(rt.state.form.is_some());
        rt.state.fields[1] = TextEdit::new("25:65");
        tap(&mut rt, "save");
        assert!(!rt.state.message.is_empty());
        assert!(rt.state.items.is_empty());
        rt.state.fields[1] = TextEdit::new("07:15");
        tap(&mut rt, "save");
        assert_eq!(rt.state.items.len(), 1);
        tap(&mut rt, "tab2");
        tap(&mut rt, "menu");
        tap(&mut rt, "preset30");
        assert_eq!(rt.state.items.len(), 3);
        rt.key(KeyEvent {
            key: Key::Text("3".into()),
            mods: Mods {
                alt: true,
                ..Default::default()
            },
        });
        rt.frame(1. / 60.);
        assert_eq!(rt.state.page, 3);
        tap(&mut rt, "new");
        assert_eq!(rt.state.items.len(), 4);
        tap(&mut rt, "menu");
        tap(&mut rt, "settings");
        assert_eq!(rt.state.page, 4);
    }
}
#[test]
fn snooze_and_dismiss_only_one_occurrence() {
    let mut state = init();
    state.page = 1;
    state.edit(None);
    state.form.as_mut().unwrap().day = 127;
    state.submit(None).unwrap();
    let first = plan(&state.items, &state.now, state.zone, state.now.utc).remove(0);
    let mut now = state.now.clone();
    now.utc = first.at;
    state.now = now.clone();
    state.ring = Some(first.clone());
    state.respond(true, true).unwrap();
    let snooze = plan(&state.items, &now, state.zone, first.at - 1).remove(0);
    assert_eq!(snooze.at, first.at + 300000);
    assert_eq!(snooze.count, 1);
    state.ring = Some(snooze);
    state.respond(false, false).unwrap();
    let queue = state.db.queue().unwrap();
    let dismiss = queue.last().unwrap();
    let value = dismiss.value.as_ref().unwrap();
    assert!(value.targets.is_empty());
    assert!(
        matches!(&value.item, Item::Action{occurrence,count:0,until:None} if occurrence==&first.occurrence)
    );
    state.db.record_action(&first.occurrence, 1, None).unwrap();
    state
        .db
        .record_action(&first.occurrence, 0, Some(first.at + 600000))
        .unwrap();
    assert_eq!(state.db.queue().unwrap().len(), queue.len());
    assert!(plan(&state.items, &now, state.zone, first.at - 1).is_empty());
    let next = plan(&state.items, &now, state.zone, first.at).remove(0);
    assert_ne!(first.occurrence, next.occurrence);
}
#[test]
fn render_long_labels_and_many_timers() {
    let mut s = init();
    s.page = 2;
    for _ in 0..20 {
        s.edit(None);
        s.fields[0] = TextEdit::new("Sleep 💤 ".repeat(25));
        s.submit(None).unwrap();
    }
    let mut rt = Runtime::new(s, ui::view, (360., 800.), Env::new(false, 1.5));
    rt.frame(0.);
    assert!(rt.find("tab3").is_some());
    assert_eq!(rt.state.items.len(), 21);
}

#[test]
fn scheduling_requires_a_current_acknowledgement() {
    let mut s = init();
    s.page = 1;
    s.edit(None);
    s.submit(None).unwrap();
    let e = s.items[0].clone();
    assert!(s.confirmed.is_empty());
    s.db.merge(
        12,
        false,
        std::slice::from_ref(&e),
        std::slice::from_ref(&e.id),
    )
    .unwrap();
    s.refresh().unwrap();
    assert_eq!(s.confirmed.get(&e.id), Some(&12));
    let now = s.now.utc;
    for ack in [None, Some(now - 1), Some(now)] {
        assert_eq!(
            ui::delivery_status(ack, false, now, now + 1000),
            "⚠ unconfirmed"
        );
        assert_eq!(
            ui::delivery_status(ack, true, now, now + 1000),
            "⚠ received, unconfirmed"
        );
    }
    assert_eq!(
        ui::delivery_status(Some(-1), true, now, now + 1000),
        "⚠ unable to schedule"
    );
    assert_eq!(
        ui::delivery_status(Some(now + 1000), true, now, now + 1000),
        "scheduled"
    );
    s.command(&e.key, "Toggle").unwrap();
    assert!(!s.confirmed.contains_key(&s.items[0].id));
}

#[test]
fn https_rejects_untrusted_endpoint_without_panicking() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        std::io::Write::write_all(&mut stream, b"HTTP/1.0 404 Not Found\r\n\r\n").unwrap();
    });
    assert!(sync::send(&format!("https://{addr}"), "", serde_json::json!({})).is_err());
    handle.join().unwrap();
}

#[test]
fn reference_touch_paths_save_correct_time_and_duration() {
    let mut rt = Runtime::new(init(), ui::view, (360., 852.), Env::new(true, 2.));
    rt.frame(0.);
    tap(&mut rt, "tab1");
    tap(&mut rt, "new");
    for _ in 0..45 {
        rt.frame(1. / 60.);
    }
    let (x, y) = rt.find("dial").unwrap();
    assert!(
        (x - 180.).abs() < 1. && (y - 472.).abs() < 3.,
        "dial centre {x} {y}"
    );
    // The lab framebuffer has a 48 px status bar at 2x density.
    for (px, py) in [(260., 1165.), (560., 990.), (590., 545.)] {
        let (x, y) = (px / 2., (py - 48.) / 2.);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..12 {
            rt.frame(1. / 60.);
        }
    }
    assert_eq!(rt.state.fields[1].text, "07:15");
    tap(&mut rt, "save");
    assert!(
        rt.state
            .items
            .iter()
            .any(|e| matches!(&e.value,Some(Entry{item:Item::Alarm(a),..}) if a.minute==435))
    );
    tap(&mut rt, "tab2");
    for k in ["digit1", "digit00", "digiterase", "digit0", "start-timer"] {
        tap(&mut rt, k)
    }
    assert!(rt.state.items.iter().any(|e|matches!(&e.value,Some(Entry{item:Item::Session(t),..}) if t.duration==Some(60000)&&t.running())));
    for removed in ["tab0", "tab4", "tab5"] {
        assert!(rt.find(removed).is_none());
    }
    tap(&mut rt, "tab3");
    assert_eq!(rt.state.page, 3);
}

#[test]
fn keypad_after_delete_fits_above_play() {
    for (w, h) in [
        (1920., 1009.),
        (1280., 720.),
        (800., 600.),
        (384., 795.),
        (360., 800.),
        (800., 480.),
    ] {
        let mut s = init();
        ui::SCENES
            .iter()
            .find(|scene| scene.0 == "keypad-undo")
            .unwrap()
            .1(&mut s);
        let mut rt = Runtime::new(s, ui::view, (w, h), Env::new(true, 1.));
        rt.frame(0.);
        let (_, play) = rt.find("start-timer").unwrap();
        let (_, above) = rt.find("digit7").unwrap();
        for k in ["digit00", "digit0", "digiterase"] {
            let (_, y) = rt.find(k).unwrap();
            assert!(y + (y - above) / 2. < play - 30., "{w}x{h}: {k} under play");
        }
        tap(&mut rt, "digit00");
        tap(&mut rt, "digiterase");
        tap(&mut rt, "start-timer");
        assert!(rt.state.items.iter().any(
            |e| matches!(&e.value,Some(Entry{item:Item::Session(t),..}) if t.duration==Some(50000))
        ));
    }
}

#[test]
fn switching_groups_retains_local_clocks_and_uses_a_new_credential_slot() {
    let mut s = init();
    s.edit(None);
    s.submit(None).unwrap();
    let e = s.items[0].clone();
    s.db.set("rev", "987").unwrap();
    s.db.begin_group_in_slot(sync::PUBLIC, "/other").unwrap();
    assert_eq!(s.db.get("credential_slot").unwrap(), "/other");
    assert_eq!(s.db.get("rev").unwrap(), "0");
    assert_eq!(s.db.queue().unwrap()[0].id, e.id);
    assert_eq!(s.db.all().unwrap()[0].value, e.value);
}

#[test]
fn phone_dismissal_stops_overtime_even_after_reload_and_restart() {
    let mut pc = init();
    pc.page = 2;
    pc.edit(None);
    pc.submit(Some(5000)).unwrap();
    let ring = plan(&pc.items, &pc.now, pc.zone, pc.now.utc).remove(0);
    let pc_ops = pc.db.queue().unwrap();
    let acked: Vec<_> = pc_ops.iter().map(|e| e.id.clone()).collect();
    pc.db.merge(1, true, &pc_ops, &acked).unwrap();
    let phone = Db::open(":memory:").unwrap();
    phone.merge(1, true, &pc_ops, &[]).unwrap();
    phone.record_action(&ring.occurrence, 0, None).unwrap();
    let action = phone.queue().unwrap();
    pc.now.utc += 47000;
    pc.now.tick += 47000;
    fn read(pc: &State, key: &str) -> Session {
        let entry = pc
            .items
            .iter()
            .find(|e| e.key == key)
            .unwrap()
            .value
            .as_ref()
            .unwrap();
        let Item::Session(t) = &entry.item else {
            panic!("Expected timer")
        };
        t.clone()
    }
    assert_eq!(read(&pc, &ring.key).remaining(&pc.now), Some(-42000));
    pc.db.merge(2, false, &action, &[]).unwrap();
    for _ in 0..2 {
        pc.refresh().unwrap();
        let t = read(&pc, &ring.key);
        assert_eq!(t.phase, Phase::Finished);
        assert_eq!(t.remaining(&pc.now), Some(0));
        assert!(plan(&pc.items, &pc.now, pc.zone, pc.now.utc).is_empty());
        assert!(pc.db.queue().unwrap().is_empty());
        pc.now.utc += 60000;
        pc.now.tick += 60000;
    }
    pc.command(&ring.key, "Restart").unwrap();
    pc.db.merge(3, false, &action, &[]).unwrap();
    pc.refresh().unwrap();
    let t = read(&pc, &ring.key);
    assert!(t.running());
    assert_eq!(t.remaining(&pc.now), Some(5000));
    assert_ne!(t.occurrence(&ring.key), ring.occurrence);
}
#[test]
fn timer_buttons_pause_resume_dismiss_reset_and_restart() {
    let mut s = init();
    s.page = 2;
    s.edit(None);
    s.submit(Some(5000)).unwrap();
    let ring = plan(&s.items, &s.now, s.zone, s.now.utc).remove(0);
    let mut rt = Runtime::new(s, ui::view, (360., 800.), Env::new(true, 1.));
    rt.frame(0.);
    let primary = format!("play{}", ring.key);
    let secondary = format!("secondary{}", ring.key);
    let phase = |s: &State| {
        s.items
            .iter()
            .find_map(|e| match &e.value.as_ref()?.item {
                Item::Session(t) => Some(t.phase.clone()),
                _ => None,
            })
            .unwrap()
    };
    tap(&mut rt, &primary);
    assert_eq!(phase(&rt.state), Phase::Paused);
    tap(&mut rt, &primary);
    assert!(matches!(phase(&rt.state), Phase::Running(_)));
    rt.state.now.utc += 7000;
    rt.state.now.tick += 7000;
    rt.frame(0.);
    tap(&mut rt, &primary);
    assert_eq!(phase(&rt.state), Phase::Finished);
    tap(&mut rt, &secondary);
    assert_eq!(phase(&rt.state), Phase::Idle);
    tap(&mut rt, &primary);
    assert!(matches!(phase(&rt.state), Phase::Running(_)));
}

#[cfg(windows)]
#[test]
fn timer_grid_reflows_and_buttons_control_only_their_own_timer() {
    for (w, h, columns) in [
        (800., 600., 2),
        (1024., 729., 2),
        (1280., 720., 3),
        (1920., 1009., 5),
    ] {
        let mut s = init();
        ui::SCENES
            .iter()
            .find(|scene| scene.0 == "timer-grid")
            .unwrap()
            .1(&mut s);
        let keys: Vec<_> = s
            .items
            .iter()
            .filter_map(|e| match &e.value.as_ref()?.item {
                Item::Session(t) if t.duration.is_some() => Some(e.key.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(keys.len(), 5);
        let mut rt = Runtime::new(s, ui::view, (w, h), Env::new(true, 1.));
        rt.frame(0.);
        let buttons: Vec<_> = keys.iter().map(|key| format!("play{key}")).collect();
        let (x, y) = rt.find(&buttons[0]).unwrap();
        for (i, button) in buttons.iter().enumerate().take(columns) {
            let (left, top) = rt.find(button).unwrap();
            assert!(left >= x + 300. * i as f32 && left < w && (top - y).abs() < 1.);
        }
        if h >= 720. && columns < 5 {
            let (next_x, next_y) = rt.find(&buttons[columns]).unwrap();
            assert!((next_x - x).abs() < 1. && next_y > y && next_y + 24. < h - 76.);
        }
        tap(&mut rt, &buttons[1]);
        for e in &rt.state.items {
            if let Some(Entry {
                item: Item::Session(t),
                ..
            }) = &e.value
            {
                assert_eq!(t.running(), e.key != keys[1]);
            }
        }
    }
}
