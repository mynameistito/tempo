//! The per-occurrence ring process owns the toast, its callbacks and the audio.
//! Windows never reschedules it independently of Tempo's persistent scheduler.
use super::*;
use anyhow::Context;
use std::sync::mpsc::{self, RecvTimeoutError};
use windows::{
    Data::Xml::Dom::XmlDocument,
    Foundation::{DateTime, IPropertyValue, PropertyValue, TypedEventHandler},
    UI::Notifications::*,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::{HSTRING, IInspectable, Interface},
};

pub fn enabled() -> bool {
    std::env::var_os("TEMPO_HOME").is_none()
        || std::env::var_os("TEMPO_TEST_NOTIFICATIONS").is_some()
}

struct Apartment;
impl Apartment {
    fn enter() -> anyhow::Result<Self> {
        // Windows and Rune cache WinRT factories for the lifetime of the process.
        // Keep the MTA alive for callbacks and subsequent notifications.
        static MTA: OnceLock<Result<usize, windows::core::HRESULT>> = OnceLock::new();
        if let Err(hr) = MTA.get_or_init(|| {
            let mut cookie = null_mut();
            let hr = unsafe { windows_sys::Win32::System::Com::CoIncrementMTAUsage(&mut cookie) };
            windows::core::HRESULT(hr)
                .ok()
                .map(|()| cookie as usize)
                .map_err(|e| e.code())
        }) {
            anyhow::bail!("Cannot retain Windows notification apartment: {hr:?}")
        }
        // Balance each successful per-thread initialization separately.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

fn identity() -> (&'static str, &'static str) {
    if std::env::var_os("TEMPO_HOME").is_some() {
        ("nz.tempo.clock.lab", "Tempo Test")
    } else {
        ("nz.tempo.clock", "Tempo")
    }
}

fn notifier() -> anyhow::Result<ToastNotifier> {
    let (app, title) = identity();
    let icon = dir().join("tempo-icon.png");
    if !icon.exists() {
        std::fs::write(&icon, include_bytes!("../../icons/tempo-128.png"))?;
    }
    rune_notify::register(&rune_notify::Identity::new(app, title).icon(icon))
        .map_err(anyhow::Error::msg)?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&app.into())
        .context("Create notifier")?;
    match notifier.Setting() {
        Ok(NotificationSetting::Enabled) => (),
        // Windows creates the per-app setting on first delivery.
        Err(e) if e.code() == windows::core::HRESULT::from_win32(ERROR_NOT_FOUND) => (),
        Ok(_) => anyhow::bail!("Disabled in Windows"),
        Err(e) => return Err(e).context("Notification permission"),
    }
    Ok(notifier)
}

fn status(db: &Db, text: &str) {
    if let Err(e) = db.set("notification_status", text) {
        eprintln!("Could not save notification status: {e}");
    }
}
pub fn report(db: &Db) {
    match Apartment::enter().and_then(|_apt| notifier().map(drop)) {
        Ok(()) => status(db, "Windows notifications enabled"),
        Err(e) => status(db, &format!("Windows notifications unavailable • {e:#}")),
    }
}

fn choices(default: u32) -> Vec<u32> {
    // A Windows toast selection box supports at most five items. Reserve
    // one for the configured duration so defaultInput always has a match.
    let mut options = vec![1, 5, 10, 15];
    options.push(if options.contains(&default) {
        30
    } else {
        default
    });
    options.sort_unstable();
    options
}
fn xml(r: &Ring, time: &str) -> String {
    use std::fmt::Write;
    let title = if r.alarm.is_some() {
        "Alarm"
    } else {
        "Timer finished"
    };
    let label = r
        .label
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}'))
        .take(160)
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let mut actions = String::new();
    if r.count < r.sound.limit {
        if r.alarm.is_some() {
            write!(
                actions,
                r#"<input id="minutes" type="selection" defaultInput="{}">"#,
                r.sound.snooze
            )
            .unwrap();
            for min in choices(r.sound.snooze) {
                let unit = if min == 1 { "minute" } else { "minutes" };
                write!(actions, r#"<selection id="{min}" content="{min} {unit}"/>"#).unwrap();
            }
            actions.push_str(r#"</input><action content="Snooze" arguments="snooze"/>"#);
        } else {
            actions.push_str(r#"<action content="+1 minute" arguments="extend"/>"#);
        }
    }
    format!(
        r#"<toast scenario="alarm" launch="dismiss"><visual><binding template="ToastGeneric"><text>{title} · {time}</text><text>{label}</text></binding></visual><actions>{actions}<action content="Dismiss" arguments="dismiss"/></actions><audio silent="true"/></toast>"#
    )
}

#[derive(Debug, PartialEq)]
enum Action {
    Open,
    Snooze(u32),
    Dismiss,
    Close,
    Center,
    Failed(String),
}
fn activated(args: &IInspectable) -> windows::core::Result<Action> {
    let args = args.cast::<ToastActivatedEventArgs>()?;
    Ok(match args.Arguments()?.to_string().as_str() {
        "dismiss" => Action::Dismiss,
        "extend" => Action::Snooze(1),
        "snooze" => args
            .UserInput()?
            .Lookup(&HSTRING::from("minutes"))?
            .cast::<IPropertyValue>()?
            .GetString()?
            .to_string()
            .parse()
            .map(Action::Snooze)
            .unwrap_or(Action::Open),
        _ => Action::Open,
    })
}

fn current(s: &State, r: &Ring) -> anyhow::Result<bool> {
    let key = format!("action-{}-{}", r.occurrence, r.count);
    if !s.db.get(&key)?.is_empty() {
        return Ok(false);
    }
    Ok(s.db.0.query_row(
        "SELECT EXISTS(SELECT 1 FROM state WHERE key=?1 AND json_extract(body,'$.id')=?2)
         AND NOT EXISTS(SELECT 1 FROM state WHERE key=?3 OR
           (key=?4 AND json_type(body,'$.value.item.Action.until')='null'))",
        [
            &r.key,
            &r.version,
            &key,
            &format!("action-{}-0", r.occurrence),
        ],
        |row| row.get(0),
    )?)
}

pub fn dismiss_ringing() -> anyhow::Result<()> {
    open()?.set("tray_dismiss", &id())?;
    Ok(())
}

fn live(s: &State, r: &Ring, end: i64) -> anyhow::Result<bool> {
    Ok(Utc::now().timestamp_millis() < end && current(s, r)?)
}

fn show(s: &State, tray: &str, end: i64) -> anyhow::Result<Option<Action>> {
    let r = s.ring.as_ref().unwrap();

    let _apt = Apartment::enter()?;
    let notifier = notifier()?;
    let doc = XmlDocument::new()?;
    doc.LoadXml(&xml(r, &ui::clock(s, r.at, s.zone, false)).into())?;
    let toast = ToastNotification::CreateToastNotification(&doc).context("Create notification")?;
    toast.SetTag(&id()[..16].into())?;
    toast.SetGroup(&"rings".into())?;
    toast.SetPriority(ToastNotificationPriority::High)?;
    toast.SetExpiresOnReboot(true)?;

    let expiry = PropertyValue::CreateDateTime(DateTime {
        UniversalTime: (end + 11644473600000) * 10000,
    })?;
    toast.SetExpirationTime(&expiry.cast::<windows::Foundation::IReference<DateTime>>()?)?;
    let (tx, rx) = mpsc::channel();
    let activate = tx.clone();
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        move |_, args| {
            let action = args.ok().and_then(activated).unwrap_or(Action::Open);
            let _closed = activate.send(action);
            Ok(())
        },
    ))?;
    let dismiss = tx.clone();
    toast.Dismissed(&TypedEventHandler::<
        ToastNotification,
        ToastDismissedEventArgs,
    >::new(move |_, args| {
        let reason = args.ok().and_then(|e| e.Reason());
        let action = match reason {
            Ok(ToastDismissalReason::UserCanceled) => Action::Close,
            Ok(ToastDismissalReason::TimedOut) => Action::Center,
            _ => Action::Failed(format!("Dismissal {reason:?}")),
        };
        let _closed = dismiss.send(action);
        Ok(())
    }))?;
    toast.Failed(
        &TypedEventHandler::<ToastNotification, ToastFailedEventArgs>::new(move |_, args| {
            let code = args.ok().and_then(|v| v.ErrorCode());
            let _closed = tx.send(Action::Failed(format!("Delivery {code:?}")));
            Ok(())
        }),
    )?;
    notifier.Show(&toast).context("Show notification")?;
    status(&s.db, "Windows notification posted");
    let wait = || -> anyhow::Result<Option<Action>> {
        let mut missing = false;
        let mut seen_in_center = false;
        let tag = toast.Tag()?;
        loop {
            let result = rx.recv_timeout(Duration::from_millis(500));
            if !live(s, r, end)? {
                return Ok(None);
            }
            if s.db.get("tray_dismiss")? != tray {
                return Ok(Some(Action::Dismiss));
            }
            match result {
                Ok(Action::Center) => {
                    // Do Not Disturb can skip the banner and deliver directly to Win+N.

                    status(&s.db, "Windows posted to Notification Center • Win+N");
                }
                Ok(a) => return Ok(Some(a)),
                Err(RecvTimeoutError::Timeout) => {
                    // The shell can clear a visible banner from history without a
                    // Dismissed event. Never infer dismissal before seeing our tag.
                    // Give activation callbacks priority over a history change.
                    let history = ToastNotificationManager::History()?
                        .GetHistoryWithId(&identity().0.into())?;
                    let mut retained = false;
                    for toast in history {
                        if toast.Tag()? == tag {
                            retained = true;
                            break;
                        }
                    }
                    if missing && !retained {
                        return Ok(Some(Action::Close));
                    }
                    seen_in_center |= retained;
                    missing = seen_in_center && !retained;
                }
                Err(e) => return Err(e.into()),
            }
        }
    };
    let action = wait();
    if let Err(e) = notifier.Hide(&toast) {
        eprintln!("Could not clear Windows notification: {e}");
    }
    action
}

// Keep audio and tray dismissal available when Windows blocks notifications.
// A tray click changes one nonce. Only alerts already ringing observe that change.
fn run(s: &mut State) -> anyhow::Result<()> {
    let tray = s.db.get("tray_dismiss")?;
    let r = s.ring.as_ref().unwrap();
    let end = r.at + i64::from(r.sound.silence) * 60000;
    if !live(s, r, end)? {
        return Ok(());
    }
    // Refresh on ring and retry missed hints only while the alert is alive.
    // This process exits with the alert, including when the UI is closed.
    if std::env::var_os("TEMPO_HOME").is_none() && !s.db.get("url")?.is_empty() {
        std::thread::spawn(|| {
            for delay in [0, 4, 8, 16, 32] {
                std::thread::sleep(Duration::from_secs(delay));
                signal_sync();
            }
        });
    }
    let action = if enabled() {
        match show(s, &tray, end) {
            Ok(Some(Action::Failed(message))) => {
                status(&s.db, &message);
                None
            }
            Ok(action) => action,
            Err(e) => {
                status(
                    &s.db,
                    &format!("Notifications unavailable • Dismiss in tray • {e:#}"),
                );
                None
            }
        }
    } else {
        None
    };
    let action = if let Some(action) = action {
        action
    } else {
        while live(s, r, end)? && s.db.get("tray_dismiss")? == tray {
            std::thread::sleep(Duration::from_millis(500));
        }
        if !live(s, r, end)? {
            return Ok(());
        }
        Action::Dismiss
    };
    let all = !matches!(action, Action::Snooze(_)) || s.prefs.all;
    match action {
        Action::Open | Action::Center => (),
        Action::Failed(message) => anyhow::bail!("{message}"),
        Action::Snooze(minutes) => {
            anyhow::ensure!(
                r.count < r.sound.limit && choices(r.sound.snooze).contains(&minutes),
                "Invalid snooze"
            );
            s.ring.as_mut().unwrap().sound.snooze = minutes;
        }
        Action::Dismiss | Action::Close => (),
    }
    s.now = moment(&s.now.device);
    if s.ring.as_ref().is_some_and(|r| r.alarm.is_none()) {
        s.now.utc += s.offset;
    }
    s.respond(matches!(action, Action::Snooze(_)), all)?;
    Ok(())
}
pub fn present() {
    let mut state = init();
    if let Err(e) = run(&mut state) {
        status(&state.db, &format!("Alert failed • {e:#}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snooze_picker_fits_windows_and_preserves_the_default() {
        for minutes in 1..=120 {
            let options = choices(minutes);
            assert_eq!(options.len(), 5);
            assert!(options.contains(&minutes));
            assert!(options.windows(2).all(|pair| pair[0] < pair[1]));
        }
    }

    #[test]
    fn native_actions_match_the_live_occurrence_and_snooze_limit() {
        let _apt = Apartment::enter().unwrap();
        let mut state = init();
        state.page = 1;
        state.edit(None);
        state.submit(None).unwrap();
        let mut r = plan(&state.items, &state.now, state.zone, state.now.utc).remove(0);
        r.label = "Wake <early> & go\u{0}".into();
        r.sound.snooze = 7;
        let body = xml(&r, "7 AM");
        assert_eq!(body.matches("<selection ").count(), 5);
        let doc = XmlDocument::new().unwrap();
        doc.LoadXml(&body.as_str().into()).unwrap();
        let toast = ToastNotification::CreateToastNotification(&doc).unwrap();
        assert!(toast.Content().is_ok());
        assert!(body.contains("Wake &lt;early&gt; &amp; go"));
        assert!(body.contains("defaultInput=\"7\""));
        assert!(body.contains("arguments=\"snooze\""));
        r.alarm = None;
        let timer = xml(&r, "8 PM");
        assert!(timer.contains("+1 minute") && !timer.contains("<input"));
        r.count = r.sound.limit;
        let final_alert = xml(&r, "8 PM");
        assert!(final_alert.contains("Dismiss") && !final_alert.contains("+1 minute"));
        assert!(current(&state, &r).unwrap());
        state.ring = Some(r.clone());
        state.respond(false, false).unwrap();
        assert!(!current(&state, &r).unwrap());
        let mut next = r.clone();
        next.occurrence = id();
        assert!(current(&state, &next).unwrap());
        next.version = id();
        assert!(!current(&state, &next).unwrap());
    }
}
