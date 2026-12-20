# Tempo

A native clock for Android and Windows. Alarms, timers and stopwatches work offline. No account, email address or subscription is required.

[Download for Android](https://github.com/mynameistito/tempo-downloads/releases/latest/download/Tempo.apk) · [Download for Windows](https://github.com/mynameistito/tempo-downloads/releases/latest/download/Tempo-Setup.exe) · [All files and SHA-256 checksums](https://github.com/mynameistito/tempo-downloads/releases/latest)

## Installation

- **Android** supports ARM64 and x86_64 from Android 8. Install the signed APK. Allow notifications, check exact alarm and full-screen permissions, and test with the screen locked. Install future updates over the existing app.
- **Windows** supports Windows 11 x64. The installer and standalone executable are unsigned. The background scheduler continues after closing the main window. Enable startup in Settings if you want it to run after sign-in.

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

## Building from source

This repository contains a source snapshot of the Rust and Rune clients, Android host, TypeScript Cloudflare Worker, infrastructure code, build scripts and tests. The original signing keys, personal sync credentials, private deployment workflow and generated test captures are excluded. Forks must use their own signing materials and backend configuration. Camera frames are processed on the phone by ZXing. No camera permission is needed for manual pairing.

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

The Rune script fetches the exact upstream commit before Cargo runs. Use the included Gradle wrapper. A local debug build omits the production Firebase configuration. For self-hosting configure your own HTTPS origin in the Rust sync module and the Worker, then provision a new SQLite Durable Object binding. Never check in credentials, signed configuration, real invitations or recovery keys.
