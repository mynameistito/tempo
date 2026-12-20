# Tempo 0.5.2 · 20 December 2026

[Public source](https://github.com/mynameistito/tempo-downloads/tree/07b1dc462d032437eaf41ed323119af2db6da679) · [Downloads and checksums](https://github.com/mynameistito/tempo-downloads/releases/tag/v0.5.2) · [Requirements](requirements.md) · [Physical acceptance](acceptance.md)

## Windows alerts

The tray scheduler claims deadlines in SQLite and starts a windowless helper for each occurrence. This posts a high-priority WinRT alarm notification, plays local audio and waits for activation, removal, a shared action or expiry. Windows controls banners and lock-screen visibility. Check **Win+N** under Do Not Disturb. If Windows blocks notifications, right-click Tempo in the system tray and choose **Dismiss ringing alerts everywhere**. This stops all alerts already ringing on this PC. The normal Dismiss button affects just its own alert. Closing the main window leaves the scheduler running. Stopping the scheduler prevents new alerts.

Clicking a notification body, choosing Dismiss or removing the notification dismisses the occurrence across the group. Alarm notifications provide a snooze picker. Timer notifications offer an extra minute while snoozes remain. Scope for snooze follows Settings. Android provides **Dismiss everywhere** in the ringing activity and notification. When Android delivers a swipe/delete event, it follows the same path. Android can restrict dismissal of foreground service notifications.

A dismissal overrides snoozes for the same occurrence, including a local snooze. The next recurrence or a restarted timer has a different ID. The SQLite queue persists pending changes. Offline peers can keep ringing until they sync. Android needs an unlock to access network credentials after boot. While ringing and paired, the Android foreground service uses a short-lived authenticated socket for changes in addition to normal FCM hints. WorkManager fetches and applies the encrypted state. A disconnected socket or delayed work can delay dismissal.

## Pairing and layout

Windows **⋮ → Pair phone** shows a one-use invitation for five minutes. Scan from Android **⋮ → Scan pairing QR** and choose **Pair device**. The scanner uses local ZXing. If needed, enable sync on Windows first and store the recovery key privately. Pairing an existing phone with another group copies local data to the new group. Old data persists in the previous group. No scanner or pairing credential is needed for local use.

The main destinations are Alarm, Timer and Stopwatch. Settings is under **⋮**. Updated window, tray, installer and Android icons are included. Rune renders and element trees in [evidence](../tests/evidence) cover nine keypad dimensions including [1920 × 1009](../tests/evidence/v5-keypad-1920x1009.png) with Undo visible. At six sizes the automated regression checks the bottom key row against Play and starts a timer with the keypad. Prior visual records may show removed destinations or the old ringing window.

## Verification

- Windows 11 ran the release build and per-user installer. The installed executable matched the packaged SHA-256. A muted, isolated WinRT test checked actual alarm and timer XML in notification history, removal after a matching incoming action, and removal through the Windows history API creating an outbound shared dismissal. The follow-up below covers the shell button. Locked-session behaviour still needs testing.
- An earlier muted test encountered a busy database and delayed fixture cleanup with simultaneous alerts. Shared write transactions now reserve the writer before reading. A 12-connection race test verified six distinct dismissals, each enqueued once. The updated Windows scheduler passed four runs with two simultaneous timers, duplicate prevention, no extra window and both actions queued via the tray signal. Actual tray menu interaction and hardware sleep still require manual checks.
- 20 default Rust tests passed. See [Rust results](../tests/evidence/v52-rust.txt) and [delivery results](../tests/evidence/v52-delivery.txt). Four tests need dedicated environments. Both workerd tests passed in both creation and recovery phases. The ignored Android dismissal test ran separately with a fresh lab group on the deployed encrypted service. The older disabled-alarm QR test was not repeated for this patch.
- The signed 0.5.2 Android build on the disposable emulator received two separate 30-second timers from a Windows Rust test client. The test sent Home and requested ordinary background process termination with ADB. Both timers started the Android foreground service. The first stopped about 1.96 seconds after the Windows test client confirmed dismissal at the server. Android dismissed the second and the Windows client read the matching action. These are single observations with polling overhead. The lab preceded the final SQLite transaction change. The earlier 0.5.1 emulator run also passed a [deep idle test](../tests/evidence/v5-doze.txt).
- The Galaxy S21 Ultra was updated over wireless ADB and retained its installation. The installed APK hash matched the signed release. All three public binary downloads matched the local builds. It and Windows had paired at revision 25. A subsequent [physical dismissal check](../tests/evidence/v52-samsung-dismiss.txt) used a temporary 25-second timer. Removing its native Windows notification through the history API stopped Android alarm playback, the foreground service and notification on the paired Galaxy. Both devices synced the cleanup. Physical locked-screen, audible volume, overnight, reboot, offline and power tests remain open. Keep an independent wake alarm.
- The public snapshot omits private deployment configuration, real credentials, local evidence and repository history. Gitleaks reported the Cargo dependency name `crypto_secretbox`. The flagged line was inspected. Additional checks covered sensitive filenames, credential patterns and personal references. A diagnostic capture containing an earlier temporary invitation was deleted and the invitation expired. No invitations are published.

## Windows Dismiss button follow-up · 21 December 2026

The [physical timer run](../tests/evidence/windows-dismiss-button.txt) used Windows UI Automation to expand the uniquely labelled notification and invoke the Dismiss action beside +1 minute. The Galaxy S21 Ultra was running the signed 0.5.2 build with the UI in the background. Wireless ADB confirmed the active service, alarm audio playback and notification before dismissal. All three were absent 1.18 seconds after activation. This single observation includes polling overhead. The timer was deleted after verification.

In separate muted Windows tests the alarm appeared as a generic notification without action buttons. The previous picker exceeded [Microsoft's five-item selection limit](https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/app-notifications-schema#toastselectionbox). The local Windows fix preserves the configured snooze duration and limits the picker to five choices. The rebuilt installer was applied locally. Repeating both UI Automation button tests on that installed executable stopped the respective helper, removed the notification and queued exactly one shared dismissal per alert. This follow-up did not publish a release or run a live wake alarm on the phone.

To repeat the muted checks on an unlocked English-language Windows 11 desktop, leave Notification Center closed, then run `python tests/windows_notifications.py --dismiss-button`. The test uses a temporary database and the separate test notification identity. It opens Win+N and matches the labelled app action rather than the shell's corner X. Formatting, Clippy and 21 default Rust tests passed, with four environment-specific tests skipped.

## Commands

Run PowerShell 7 from the repository root with the dependencies in the [build instructions](../README.md). The signing environment is private. Use your own protected environment for a fork.

```powershell
cargo.exe fmt -p tempo -p tempo-domain -- --check
cargo.exe clippy --locked --workspace --all-targets --no-deps -- -D warnings
cargo.exe test --locked --workspace
node tests/workerd.mjs
./scripts/package.ps1 -Release
$env:TEMPO_TEST_BINARY=(Resolve-Path dist/Tempo.exe).Path
python tests/windows_notifications.py
python tests/windows.py
./scripts/native-android.ps1 -Release
2password env run .tools/signing.tpl -- pwsh -NoProfile -File scripts/sign-android.ps1
adb -s $phone install -r dist/Tempo.apk
adb -s $phone shell am start -W -n nz.tempo/.Main
./tests/doze.ps1 -QRLab -X 540 -Y 1980
```

For the Doze command the script is in the tests directory and requires the prepared lab AVD with 30 seconds entered. The phone variable is the pre-authorised wireless transport. The Android round trip ran the test executable built by `cargo.exe test --locked -p tempo --lib --no-run --message-format=json` with `android_dismiss_roundtrip --ignored --nocapture`. A local harness supplied the one-time invitation via stdin, then sent `dismiss` on the first ring, `next` after it stopped and `dismiss` after tapping Android's dismissal for the second ring. Use only a disposable empty group. Do not record the invitation.

Formatting the two workspace packages passed. A broader `cargo fmt --all` also traversed the external Rune checkout and exceeded Windows command length. Upstream Rune warnings were left intact.
