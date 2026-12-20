use chrono::{Datelike, TimeZone, Timelike};
use chrono_tz::Pacific::Auckland;
use proptest::prelude::*;
use tempo_domain::{store::Db, *};
fn nz(y: i32, m: u32, d: u32, h: u32, min: u32) -> Ms {
    Auckland
        .with_ymd_and_hms(y, m, d, h, min, 0)
        .earliest()
        .unwrap()
        .timestamp_millis()
}
fn daily() -> Alarm {
    Alarm {
        minute: 150,
        days: 127,
        zone: "Pacific/Auckland".into(),
        date: None,
        enabled: true,
        after: 0,
    }
}
fn instant(t: Ms) -> Moment {
    Moment {
        utc: t,
        tick: t,
        boot: "boot".into(),
        device: "desktop".into(),
    }
}
#[test]
fn fold_gap_fixed_travel_skip_and_date() {
    let mut a = daily();
    let first = nz(2026, 4, 5, 2, 30);
    assert_eq!(a.next(chrono_tz::UTC, first - 1), Some(first));
    assert_eq!(a.next(Auckland, first), Some(nz(2026, 4, 6, 2, 30)));
    assert_eq!(
        a.next(Auckland, nz(2026, 9, 27, 1, 45)),
        Some(nz(2026, 9, 27, 3, 0))
    );
    a.zone.clear();
    a.days = 31;
    a.minute = 420;
    let friday = nz(2026, 9, 25, 7, 0);
    a.after = a.next(Auckland, friday).unwrap();
    assert_eq!(a.next(Auckland, friday), Some(nz(2026, 9, 29, 7, 0)));
    a.days = 0;
    a.date = Some("2026-10-02".parse().unwrap());
    assert_eq!(a.next(Auckland, friday), Some(nz(2026, 10, 2, 7, 0)));
    a.enabled = false;
    assert_eq!(a.next(Auckland, friday), None)
}
#[test]
fn yearly() {
    let mut a = daily();
    a.minute = 420;
    let mut t = nz(2026, 1, 1, 7, 0);
    let mut lengths = vec![];
    for day in 1..=365 {
        let next = a.next(Auckland, t).unwrap();
        lengths.push((next - t) / 3600000);
        let local = Auckland.timestamp_millis_opt(next).unwrap();
        assert_eq!(local.hour(), 7);
        assert_eq!(local.ordinal(), day % 365 + 1);
        t = next
    }
    assert_eq!(lengths.iter().filter(|x| **x != 24).count(), 2);
    assert!(lengths.contains(&23) && lengths.contains(&25))
}
#[test]
fn suspend_clock_jump_reboot_laps_and_multiple_timers() {
    let mut t = Session {
        duration: Some(60000),
        ..Default::default()
    };
    let mut w = Session::default();
    let mut t2 = t.clone();
    for s in [&mut t, &mut w, &mut t2] {
        assert!(s.apply(Command::Start, &instant(2000)))
    }
    let mut now = instant(9000);
    now.utc -= 86400000;
    assert_eq!(t.remaining(&now), Some(53000));
    t.apply(Command::Pause, &now);
    w.apply(Command::Lap, &now);
    now = instant(20000);
    now.boot = "new".into();
    assert_eq!(t.remaining(&now), Some(53000));
    w.apply(Command::Lap, &now);
    assert_eq!(w.splits(), [7000, 11000]);
    t.apply(Command::Start, &now);
    assert_eq!(t.remaining(&instant(63000)), Some(10000));
    assert_eq!(t2.remaining(&instant(63000)), Some(-1000));
    t2.apply(Command::Pause, &instant(63000));
    assert!(!t2.apply(Command::Start, &instant(65000)));
    t2.apply(Command::Restart, &instant(65000));
    assert_eq!(t2.generation, 1);
    assert_eq!(t2.remaining(&instant(65000)), Some(60000));
}
#[test]
fn reject_network_outlier() {
    let mut offset = Offset::default();
    assert_eq!(offset.observe(0, 104, 8), Some(100));
    assert_eq!(offset.observe(0, 90000, 8000), None);
    for i in 0..6 {
        offset.observe(i, i + 103, i + 6);
    }
    assert_eq!(offset.observe(0, 800, 1200), Some(100))
}
fn event(key: &str, parent: &str) -> Event {
    Event {
        key: key.into(),
        parent: parent.into(),
        id: id(),
        value: Some(Entry {
            label: "Work".into(),
            targets: vec![],
            sound: Sound::default(),
            item: Item::Alarm(daily()),
        }),
    }
}
#[test]
fn offline_queue_survives_restarts_and_fences_stale_writes() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let a = event("wake", "");
    {
        let db = Db::open(file.path()).unwrap();
        db.save(&a).unwrap()
    }
    let db = Db::open(file.path()).unwrap();
    assert_eq!(db.queue().unwrap().as_slice(), std::slice::from_ref(&a));
    let mut b = event("wake", &a.id);
    b.value = None;
    db.save(&b).unwrap();
    db.merge(
        1,
        true,
        std::slice::from_ref(&a),
        std::slice::from_ref(&a.id),
    )
    .unwrap();
    assert_eq!(db.all().unwrap(), [b.clone()]);
    assert!(db.save(&event("wake", &b.id)).is_err());
    assert!(db.merge(0, true, &[], &[]).is_err())
}
#[test]
fn two_devices_faults_and_compaction() {
    let mut a = Db::open(":memory:").unwrap();
    let b = Db::open(":memory:").unwrap();
    let mut server = std::collections::BTreeMap::new();
    let mut rev = 0;
    let mut seed = 27u64;
    let mut stale: Option<(i64, Vec<Event>)> = None;
    for index in 0..2400 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let db = if seed >> 62 > 1 { &a } else { &b };
        let key = format!("alarm{}", (seed >> 33) % 10);
        let old = db.all().unwrap().into_iter().find(|e| e.key == key);
        let op = event(&key, &old.map(|e| e.id).unwrap_or_default());
        db.save(&op).unwrap();
        if seed % 5 < 2 {
            continue;
        }
        for e in db.queue().unwrap() {
            if server
                .get(&e.key)
                .map(|x: &Event| x.id.as_str())
                .unwrap_or_default()
                == e.parent
            {
                server.insert(e.key.clone(), e.clone());
                rev += 1
            }
            let snapshot = server.values().cloned().collect::<Vec<_>>();
            let ids = std::slice::from_ref(&e.id);
            db.merge(rev, true, &snapshot, ids).unwrap();
            if seed.is_multiple_of(3) {
                db.merge(rev, true, &snapshot, ids).unwrap()
            }
            if let Some((r, ref v)) = stale
                && r < rev
            {
                assert!(db.merge(r, true, v, &[]).is_err())
            }
            stale = Some((rev, snapshot))
        }
        if index == 1200 {
            let copy = a.all().unwrap();
            a = Db::open(":memory:").unwrap();
            a.merge(rev, true, &copy, &[]).unwrap()
        }
    }
    let snapshot = server.values().cloned().collect::<Vec<_>>();
    for db in [&a, &b] {
        let ids = db
            .queue()
            .unwrap()
            .into_iter()
            .map(|e| e.id)
            .collect::<Vec<_>>();
        db.merge(rev, true, &snapshot, &ids).unwrap();
        assert_eq!(db.all().unwrap(), snapshot);
        let mut now = instant(nz(2026, 9, 26, 7, 0));
        now.device = db.get("device").unwrap();
        for e in &snapshot {
            let ring = e.schedule(&now, Auckland, now.utc).unwrap();
            assert!(db.claim(&ring, "ring").unwrap());
            assert!(!db.claim(&ring, "ring").unwrap())
        }
    }
}
proptest! {
 #[test]
 fn non_negative_elapsed(actions in prop::collection::vec(0u8..6,1..200)){
 let mut s=Session::default();
 for(i,a)in actions.into_iter().enumerate(){let now=instant(i as i64*123);let cmd=[Command::Start,Command::Pause,Command::Reset,Command::Lap,Command::Restart,Command::Adjust(-30000)][a as usize];s.apply(cmd,&now);
 prop_assert!(s.total(&now)>=0);prop_assert!(s.laps.windows(2).all(|v|v[1]>=v[0]))}
 }
}

#[test]
fn expired_once_is_never_the_next_alarm() {
    let mut a = daily();
    a.days = 0;
    a.after = nz(2026, 12, 18, 23, 0);
    let at = nz(2026, 12, 19, 2, 30);
    assert_eq!(a.next(Auckland, at - 1), Some(at));
    assert_eq!(a.next(Auckland, at), None);
    assert_eq!(a.next(Auckland, at + 60000), None);
}

#[test]
fn concurrent_ringing_processes_queue_each_dismissal_once() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let db = Db::open(file.path()).unwrap();
    let start = std::sync::Barrier::new(12);
    std::thread::scope(|scope| {
        for i in 0..12 {
            let worker = Db::open(file.path()).unwrap();
            let barrier = &start;
            scope.spawn(move || {
                barrier.wait();
                worker
                    .record_action(&format!("timer-{}", i % 6), i, None)
                    .unwrap();
            });
        }
    });
    assert_eq!(db.queue().unwrap().len(), 6);
    for event in db.all().unwrap() {
        assert!(matches!(
            event.value.unwrap().item,
            Item::Action {
                count: 0,
                until: None,
                ..
            }
        ));
    }
}
