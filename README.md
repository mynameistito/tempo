# Tempo

A native clock for Android and Windows. Alarms, timers and stopwatches work offline. No account, email address or subscription is required.

[Download for Android](https://github.com/mynameistito/tempo/releases/latest/download/Tempo.apk) · [Download for Windows](https://github.com/mynameistito/tempo/releases/latest/download/Tempo-Setup.exe) · [All files and SHA-256 checksums](https://github.com/mynameistito/tempo/releases/latest)

## Installation

- **Android** supports ARM64 and x86_64 from Android 8. Install the signed APK. Allow notifications, check exact alarm and full-screen permissions, and test with the screen locked. Install future updates over the existing app.
- **Windows** supports Windows 11 x64. The installer and standalone executable are unsigned. Before updating, close the main window and select **Stop background alarms** from the Tempo tray menu. Reopen Tempo after installation. The background scheduler continues after closing the main window. Enable startup in Settings if you want it to run after sign-in.

**Early release. Keep a backup wake-up alarm.** Test on your own hardware, including reboot and offline use. Power-off, force-stop, volume, sleep settings, missing permissions and battery restrictions can prevent alerts.

## Optional encrypted sync

1. On a new Windows installation, open **⋮ → Sync & devices → Enable sync** once. Save the recovery key privately.
2. Choose **⋮ → Pair phone** on Windows. On Android open Tempo, choose **⋮ → Scan pairing QR**, allow camera use and point at the Windows screen. Tap **Pair device** to confirm. You can also enter the code manually. The code expires in five minutes and works once.
3. Check both device lists and verify the schedule acknowledgement on the intended phone. Pairing an already connected Android installation switches its sync group and uploads local data. The previous group keeps a copy. Keep its recovery key if you need to return.

Only pair devices you trust. Every paired device can manage the group and create invitations. Anyone with the recovery key can join. To recover, enter it in the pairing field. If you lose every device and the recovery key, the operator cannot restore access. Removing a device rotates the group key and replaces the recovery key. Save the replacement. The removed device retains local copies and may still ring.

## Privacy and limits

Cloud sync is optional. When enabled, the clients encrypt alarm definitions, labels, timers, stopwatch data, preferences, device names and scheduling acknowledgements before upload. Cloudflare hosts the service. Device identifiers, public keys, membership, revisions, some operation metadata, encrypted sizes, traffic timing and push routing information remain visible to the service. The network providers process connection information including IP addresses. Local app data and exported backups are not encrypted by this sync layer. Android uses Firebase Cloud Messaging for refresh hints where available. Hints contain no alarm details. No ads or analytics.

The service supports up to ten active devices per group and limits requests, retained records and encrypted storage. There is no guaranteed service availability, external security audit, automatic expiry of inactive groups or self-service group deletion in this version. Deleting a record syncs a tombstone. Uninstalling the app does not remove synced data. Use local-only mode if these limits do not suit you.

## Using Tempo

Switch between Alarm, Timer and Stopwatch with the navigation bar or Alt+1 through Alt+3 on Windows. Settings is under the three-dot menu. On Windows, look for the alarm or timer notification in Win+N if Do Not Disturb hides the banner. Check Settings → System → Notifications in Windows. The background process must be running to deliver new alerts.

Dismiss stops the same occurrence on all paired devices as they sync. This includes the Windows notification body, Dismiss button and removal from Notification Center. Windows never opens a separate ringing window. If Windows blocks notifications, right-click the Tempo tray icon and choose **Dismiss ringing alerts everywhere**. This affects every alert currently ringing on the PC. Snooze has a separate setting.

See the [0.5.2 verification record](docs/windows-and-pairing.md), [protocol notes](docs/encrypted-sync.md) and [hardware checks](docs/acceptance.md).

## Platform notes

- On Windows run `dist/Tempo-Setup.exe` to install into the current user's Programs folder and create a Start menu shortcut. Alternatively launch `dist/Tempo.exe` directly. These local builds are unsigned. Under Settings choose **Run at login** if you want alarm delivery after signing back in. Closing the window leaves a separate scheduler running. **Exit fully** stops it. Stop the scheduler before updating.
- On Android install the release with `adb -s SERIAL install -r dist/Tempo.apk`. This universal APK includes arm64-v8a and x86_64. Allow notifications and review Settings → Alarm reliability. Allow full-screen alerts and exact alarms where shown. Check alarm volume and battery restrictions. Use the debug package only for isolated development.
- [Deployment and recovery](docs/encrypted-sync.md) covers the existing installation. FCM is configured for the signed APK and the production Worker. There is no Cloudflare service credential in the binary.

## What follows you

After pairing, all clients use one private sync group. Alarms, timers, stopwatch sessions and laps, appearance, time format, timer presets, recent durations, sound choices, snooze defaults and default targets persist locally and sync. Device targeting controls where an event rings. It does not hide the event on other devices. The empty target list includes future devices. A new or edited alarm only shows **scheduled** for a device after that specific version receives a future deadline.

OS permissions, imported audio files, login and window behaviour, device credentials and local snoozes stay on the relevant device. An offline edit waits in that device's database until it can sync. A phone cannot ring a new alarm it has yet to receive. If you change the same item or preferences on two offline devices, the first accepted version wins. See the [conflict rules](docs/architecture.md).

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

The Rune checkout is pinned and deliberately excluded from source control. Run the pin script before any Cargo command in a new checkout. Android uses the Kotlin host from exactly that checkout. See [deployment](docs/encrypted-sync.md) for the current procedure. Windows signing supports an external TEMPO_SIGN_CERT_SHA1 certificate with SignTool on PATH. Windows binaries are currently unsigned.

[Architecture and protocol](docs/architecture.md) · [Test run](docs/testing.md) · [Requirements and gaps](docs/requirements.md) · [Actual Rune renders](tests/visual) · [Runtime evidence](tests/evidence)
