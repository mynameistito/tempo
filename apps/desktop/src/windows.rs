use super::*;
use std::{
    process::Command,
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::Win32::{
    Foundation::*,
    Media::Audio::*,
    System::{SystemInformation::GetTickCount64, Threading::*},
};
pub fn dir() -> PathBuf {
    std::env::var_os("TEMPO_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Tempo"))
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn name(s: &str) -> Vec<u16> {
    wide(&format!(
        "Local\\Tempo.{}.{}",
        if std::env::var_os("TEMPO_HOME").is_some() {
            "test"
        } else {
            "app"
        },
        s
    ))
}
pub fn unique(s: &str) -> bool {
    unsafe {
        let h = CreateMutexW(null(), 0, name(s).as_ptr());
        !h.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
    }
}
pub fn zone() -> Tz {
    iana_time_zone::get_timezone()
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(chrono_tz::Pacific::Auckland)
}
pub fn moment(device: &str) -> Moment {
    static BOOT: OnceLock<String> = OnceLock::new();
    let tick = unsafe { GetTickCount64() } as i64;
    let utc = Utc::now().timestamp_millis();
    let boot = BOOT
        .get_or_init(|| format!("{}", (utc - tick + 30000) / 60000))
        .clone();
    Moment {
        utc,
        tick,
        boot,
        device: device.into(),
    }
}
pub fn notify(s: &str) -> anyhow::Result<()> {
    unsafe {
        let h = OpenEventW(EVENT_MODIFY_STATE, 0, name(s).as_ptr());
        anyhow::ensure!(!h.is_null(), "Scheduler not running");
        let ok = SetEvent(h);
        CloseHandle(h);
        anyhow::ensure!(ok != 0, "Could not notify scheduler");
    }
    Ok(())
}
pub fn bridge(s: &str) -> anyhow::Result<String> {
    match s {
        "pin" | "unpin" => {
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            unsafe {
                let h = FindWindowW(null(), wide("Tempo").as_ptr());
                let mut pid = 0;
                GetWindowThreadProcessId(h, &mut pid);
                anyhow::ensure!(
                    pid == std::process::id()
                        && SetWindowPos(
                            h,
                            if s == "pin" {
                                HWND_TOPMOST
                            } else {
                                HWND_NOTOPMOST
                            },
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE
                        ) != 0,
                    "Could not update window level"
                );
            }
        }
        "previewDawn" | "previewBell" => {
            play(&s[7..])?;
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_secs(3));
                unsafe { PlaySoundW(null(), null_mut(), 0) };
            });
        }
        "exit" => notify("stop")?,
        "startup" | "disable" => {
            let path = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
            let mut c = Command::new("reg.exe");
            if s == "startup" {
                c.args([
                    "add",
                    path,
                    "/v",
                    "Tempo",
                    "/d",
                    &format!("\"{}\" --background", std::env::current_exe()?.display()),
                    "/f",
                ]);
            } else {
                c.args(["delete", path, "/v", "Tempo", "/f"]);
            }
            anyhow::ensure!(
                c.output()?.status.success(),
                "Could not change login registration"
            );
        }
        _ => (),
    }
    Ok(String::new())
}
pub fn schedule(_: &Db, _: &[Ring]) -> anyhow::Result<()> {
    signal_sync();
    if notify("refresh").is_err() {
        Command::new(std::env::current_exe()?)
            .arg("--background")
            .spawn()?;
    }
    Ok(())
}
pub fn play(sound: &str) -> anyhow::Result<()> {
    let data: &'static [u8] = if sound == "Bell" {
        include_bytes!("../../android/src/main/res/raw/bell.wav")
    } else {
        include_bytes!("../../android/src/main/res/raw/dawn.wav")
    };
    if std::env::var_os("TEMPO_SILENT_TEST").is_none() {
        anyhow::ensure!(
            unsafe {
                PlaySoundW(
                    data.as_ptr().cast(),
                    null_mut(),
                    SND_ASYNC | SND_LOOP | SND_MEMORY,
                )
            } != 0,
            "Audio failed"
        );
    }
    Ok(())
}
pub fn background() -> anyhow::Result<()> {
    if !unique("scheduler") {
        return Ok(());
    }
    let db = open()?;
    let device = db.get("device")?;
    let _tray = if std::env::var_os("TEMPO_HOME").is_none() {
        match tray() {
            Ok(t) => Some(t),
            Err(e) => {
                db.set("tray", &e.to_string())?;
                None
            }
        }
    } else {
        None
    };
    let (timer, refresh, stop) = unsafe {
        (
            CreateWaitableTimerW(null(), 0, null()),
            CreateEventW(null(), 0, 0, name("refresh").as_ptr()),
            CreateEventW(null(), 0, 0, name("stop").as_ptr()),
        )
    };
    anyhow::ensure!(
        !timer.is_null() && !refresh.is_null() && !stop.is_null(),
        "Cannot create wake handles"
    );
    if std::env::var_os("TEMPO_HOME").is_none() {
        std::thread::spawn(sync_background);
    }
    loop {
        let offset = db.get("offset")?.parse::<i64>().unwrap_or_default();
        let now = moment(&device);
        let mut timeline = now.clone();
        timeline.utc += offset;
        let mut events = db.all()?;
        for r in plan(&events, &now, zone(), now.utc - 7200000) {
            for n in 0..=r.sound.limit.min(30) {
                let key = format!("action-{}-{n}", r.occurrence);
                let data = db.get(&key)?;
                if data.is_empty() {
                    break;
                }
                events.push(Event {
                    key,
                    id: id(),
                    parent: String::new(),
                    value: Some(serde_json::from_str(&data)?),
                });
            }
        }
        let mut rings = plan(&events, &timeline, zone(), now.utc - 7200000);
        let mut future = Vec::new();
        for mut r in rings.drain(..) {
            if r.alarm.is_none() {
                r.at -= offset;
            }
            if r.at <= now.utc {
                let missed = now.utc - r.at > db.get("grace")?.parse().unwrap_or(600000);
                if db.claim(&r, if missed { "missed" } else { "started" })? {
                    if missed {
                        db.set("result", &format!("Missed • {}", r.label))?;
                    } else {
                        if std::env::var_os("TEMPO_HOME").is_none() {
                            let label = r.label.clone();
                            let uid = r.occurrence.clone();
                            std::thread::spawn(move || {
                                let identity =
                                    rune_notify::Identity::new("nz.tempo.clock", "Tempo");
                                if rune_notify::register(&identity).is_err()
                                    || !rune_notify::post(
                                        &rune_notify::Notification::new(uid, label)
                                            .body("Open Tempo to snooze or dismiss")
                                            .sound(false),
                                    )
                                {
                                    eprintln!("Notification unavailable")
                                }
                            });
                        }
                        let file = dir().join(format!("ring-{}.json", id()));
                        std::fs::write(&file, serde_json::to_vec(&r)?)?;
                        Command::new(std::env::current_exe()?)
                            .arg("--ring")
                            .arg(file)
                            .spawn()?;
                    }
                }
            } else {
                future.push(r);
            }
        }
        for mut r in plan(&events, &timeline, zone(), now.utc) {
            if r.alarm.is_none() {
                r.at -= offset;
            }
            if r.at > now.utc && !future.iter().any(|x| x.key == r.key) {
                future.push(r)
            }
        }
        let mut ack = serde_json::Map::new();
        if let Some(at) = future.iter().map(|r| r.at).min() {
            let due = (at + 11644473600000) * 10000;
            let armed = unsafe { SetWaitableTimer(timer, &due, 0, None, null(), 1) } != 0;
            let wake = unsafe { GetLastError() } != ERROR_NOT_SUPPORTED;
            db.set(
                "result",
                if !armed {
                    "Scheduling failed"
                } else if wake {
                    "Wake requested • power policy applies"
                } else {
                    "Scheduled • sleep wake unavailable"
                },
            )?;
            for r in future {
                ack.insert(r.version, serde_json::json!(if armed { r.at } else { -1 }));
            }
        } else {
            unsafe { CancelWaitableTimer(timer) };
        }
        let encoded = serde_json::to_string(&ack)?;
        if db.get("ack")? != encoded {
            db.set("ack", &encoded)?;
            signal_sync();
        }
        let result =
            unsafe { WaitForMultipleObjects(3, [stop, refresh, timer].as_ptr(), 0, INFINITE) };
        if result == WAIT_OBJECT_0 {
            db.set("ack", "{}")?;
            db.set("result", "Scheduler stopped")?;
            return Ok(());
        }
        anyhow::ensure!(result != WAIT_FAILED, "Wake wait failed");
    }
}

fn tray() -> anyhow::Result<rune::Tray> {
    use rune::{Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};
    let mut pixels = vec![];
    for y in -16i32..16 {
        for x in -16i32..16 {
            let r = x * x + y * y;
            let ink = (144..=225).contains(&r)
                || (x.abs() <= 1 && (-9..=0).contains(&y))
                || ((0..=7).contains(&x) && (y * 2 - x).abs() <= 2);
            pixels.extend_from_slice(&[187, 170, 255, if ink { 255 } else { 0 }]);
        }
    }
    let spec = TraySpec::new("nz.tempo.clock", "Tempo", TrayIcon::rgba(32, 32, pixels))
        .tooltip("Tempo • alarms running")
        .menu(vec![
            TrayItem::action("open", "Open Tempo"),
            TrayItem::action("stop", "Stop background alarms"),
        ]);
    let path = std::env::current_exe()?;
    Ok(Tray::new(spec, move |event| match event {
        TrayEvent::Menu(id) if id == "stop" => {
            if let Err(e) = notify("stop") {
                eprintln!("{e}")
            }
        }
        TrayEvent::Menu(_) | TrayEvent::Activate { .. } => {
            if let Err(e) = Command::new(&path).spawn() {
                eprintln!("{e}")
            }
        }
        _ => (),
    })?)
}

static SYNC: OnceLock<std::thread::Thread> = OnceLock::new();
fn signal_sync() {
    if let Some(thread) = SYNC.get() {
        thread.unpark()
    } else {
        unsafe {
            let h = OpenEventW(EVENT_MODIFY_STATE, 0, name("upload").as_ptr());
            if !h.is_null() {
                SetEvent(h);
                CloseHandle(h);
            }
        }
    }
}
pub fn activate() {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let h = FindWindowW(null(), wide("Tempo").as_ptr());
        if !h.is_null() {
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
        }
    }
}
fn main_open() -> bool {
    unsafe {
        let h = OpenMutexW(0x00100000, 0, name("window").as_ptr());
        if h.is_null() {
            return false;
        }
        CloseHandle(h);
        true
    }
}
fn sync_background() {
    let caller = std::thread::current();
    let wake = caller.clone();
    SYNC.get_or_init(|| caller);
    std::thread::spawn(move || unsafe {
        let h = CreateEventW(null(), 0, 0, name("upload").as_ptr());
        if !h.is_null() {
            while WaitForSingleObject(h, INFINITE) == WAIT_OBJECT_0 {
                wake.unpark()
            }
        }
    });
    let listening = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut backoff = 1;
    loop {
        let outcome = sync_once(&listening);
        let seconds = match outcome {
            Ok(ready) => {
                backoff = 1;
                if ready { 600 } else { 30 }
            }
            Err(_) => {
                backoff = (backoff * 2).min(120);
                backoff
            }
        };
        std::thread::park_timeout(Duration::from_secs(seconds));
    }
}
fn sync_once(listening: &std::sync::Arc<std::sync::atomic::AtomicBool>) -> anyhow::Result<bool> {
    use serde_json::{Value, json};
    use std::sync::atomic::Ordering;
    let db = open()?;
    let url = db.get("url")?;
    if url.is_empty() {
        return Ok(true);
    }
    if main_open() {
        return Ok(false);
    }
    let device = db.get("device")?;
    let cred = rune::credentials::Credentials::system()
        .read(&format!("nz.tempo/{url}/{device}"))?
        .ok_or_else(|| anyhow::anyhow!("Credential missing"))?;
    let token = std::str::from_utf8(cred.secret())?;
    let data = json!({"v":1,"command":"sync","input":"","name":"Windows","device":device,
 "cursor":db.get("rev")?.parse::<i64>().unwrap_or(0),"operations":db.queue()?,
 "ack":serde_json::from_str::<Value>(&db.get("ack")?).unwrap_or(json!({}))});
    let response: sync::Reply = serde_json::from_value(sync::send(&url, token, data)?)?;
    db.merge(
        response.rev,
        response.full,
        &response.events,
        &response.acked,
    )?;
    db.set("devices", &serde_json::to_string(&response.devices)?)?;
    db.set("last", &Utc::now().to_rfc3339())?;
    if !response.events.is_empty() {
        notify("refresh")?
    }
    if !db.queue()?.is_empty() {
        signal_sync()
    }
    if !main_open() && !listening.swap(true, Ordering::AcqRel) {
        let listener = listening.clone();
        let credential = token.to_string();
        std::thread::spawn(move || {
            if sync::socket_session(url, credential, signal_sync).is_err() {
                eprintln!("Background socket disconnected")
            }
            std::thread::sleep(Duration::from_secs(30));
            listener.store(false, Ordering::Release);
            signal_sync();
        });
    }
    Ok(listening.load(Ordering::Acquire))
}
