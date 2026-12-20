# Tempo

A private, local-first clock for Windows 11 and Android 8+. The primary interface is Rust and Rune. A Kotlin receiver and service handle phone alarms without loading the main UI. The sync backend is a single Cloudflare Durable Object for one owner.

**Keep an independent alarm until your phone has passed the [acceptance tests](docs/acceptance.md).** The private Worker is deployed and protected by a dedicated Cloudflare Access service policy. Windows is enrolled. No phone has been enrolled automatically.

See the [Google Clock comparison and 0.3 test results](docs/clock-comparison.md).

## Start on your phone

1. Install the signed **Tempo.apk** from the private repository's Releases page or from the local dist folder. The debug APK has a different signing identity. Export any data before removing a debug build. Future updates must use the same release signing key.
2. On Windows open Tempo from Start. In Settings → Devices choose **Pair another**. The code is single-use and expires in five minutes.
3. On the phone tap the three dots at top right, then **Settings → Devices**. Leave the prefilled Worker address intact. From 1Password's **github-actions** vault, paste **Tempo Access Gateway** into the first masked field. Enter the Windows invitation in the second field, then select **Pair device**. The QR represents the invitation only. Both devices should show the other under Devices.
4. Check Alarm reliability, notification settings, full-screen access and volume. Keep the phone online for its first sync. Create a disposable timer and confirm receipt on both devices before scheduling a real alarm. The [acceptance checklist](docs/acceptance.md) covers offline and locked-screen delivery.


## Install

- On Windows run `dist/Tempo-Setup.exe` to install into the current user's Programs folder and create a Start menu shortcut. Alternatively launch `dist/Tempo.exe` directly. These local builds are unsigned. Under Settings choose **Run at login** if you want alarm delivery after signing back in. Closing the window leaves a separate scheduler running. **Exit fully** stops it. Stop the scheduler before updating.
- On Android install the private release with `adb -s SERIAL install -r dist/Tempo.apk`. This universal APK includes arm64-v8a and x86_64. Allow notifications and review Settings → Alarm reliability. Allow full-screen alerts and exact alarms where shown. Check alarm volume and battery restrictions. Use the debug package only for isolated development.
- [Deployment and recovery](docs/cloudflare.md) covers the existing installation. FCM is configured for the signed APK and the production Worker. There is no Cloudflare service credential in the binary.

## What follows you

After pairing, all clients use the same private account. Alarms, timers, stopwatch sessions and laps, world clocks, appearance, time format, timer presets, recent durations, sound choices, snooze defaults and default targets persist locally and sync. Device targeting controls where an event rings. It does not hide the event on other devices. The empty target list includes future devices. A new or edited alarm only shows **scheduled** for a device after that specific version receives a future deadline.

OS permissions, imported audio files, login and window behaviour, device credentials, local dismissals and local snoozes stay on the relevant device. An offline edit waits in that device's database until it can sync. A phone cannot ring a new alarm it has yet to receive. If you change the same item or preferences on two offline devices, the first accepted version wins. See the [conflict rules](docs/architecture.md).

## Use

Use the navigation rail or bottom tabs. The plus button adds a world city, alarm, timer or stopwatch. Select an alarm's time to edit it. Expand a row to skip, duplicate, save a preset, export laps or delete. Empty target lists mean all paired devices. Check the schedule status for each target. Pending changes remain in SQLite until accepted. If an alarm is important, check the phone directly while it is offline.

Tap **Alarm → +**, select the hour and minute, check AM or PM and choose OK. Tap the keyboard icon for the full editor, which takes 24-hour input. Expand an alarm to change its repeat, sound or targets. Bedtime uses separately confirmed recurring wake and reminder alarms. For timers, enter digits from right to left and tap play. The three-dot menu contains presets, timer options, stopwatch sessions and Settings. Enter an IANA zone such as Pacific/Auckland or leave it blank to follow the device. Enter a date or select weekdays. The full editor starts the week on Monday. Expanded rows start on Sunday. Tap a world city to remove it. Use Alt+1 through Alt+5 or Escape on desktop.

## Build and verify

PowerShell 7 on Windows x64, Visual Studio C++ build tools and Windows SDK, Rust stable MSVC with Clippy and rustfmt, CMake, NASM, Python 3, Bun and Node 24. For Android use JDK 21 and set ANDROID_HOME. The versioned Gradle wrapper builds the APK.

```powershell
./scripts/rune.ps1
rustup target add aarch64-linux-android x86_64-linux-android
cargo.exe install cargo-ndk --version 4.1.2 --locked
sdkmanager "platforms;android-36" "build-tools;35.0.0" "ndk;27.2.12479018"
bun.exe install --frozen-lockfile
./scripts/verify.ps1
./scripts/package.ps1 -Release
./scripts/android.ps1
```

The Rune checkout is pinned and deliberately excluded from source control. Run the pin script before any Cargo command in a new checkout. Android uses the Kotlin host from exactly that checkout. The release procedure is in [deployment](docs/cloudflare.md). Windows signing supports an external TEMPO_SIGN_CERT_SHA1 certificate with SignTool on PATH. Windows binaries are currently unsigned.

[Architecture and protocol](docs/architecture.md) · [Test run](docs/testing.md) · [Requirements and gaps](docs/requirements.md) · [Actual Rune renders](tests/visual) · [Runtime evidence](tests/evidence)
