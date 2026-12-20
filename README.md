# Tempo

A native clock for Android and Windows. Alarms, timers and stopwatches work offline. No account, email address or subscription is required.

[Download for Android](https://github.com/mynameistito/tempo-downloads/releases/latest/download/Tempo.apk) · [Download for Windows](https://github.com/mynameistito/tempo-downloads/releases/latest/download/Tempo-Setup.exe) · [All files and SHA-256 checksums](https://github.com/mynameistito/tempo-downloads/releases/latest)

## Installation

- **Android** supports ARM64 and x86_64 from Android 8. Install the signed APK. Allow notifications, check exact alarm and full-screen permissions, and test with the screen locked. Install future updates over the existing app.
- **Windows** supports Windows 11 x64. The installer and standalone executable are unsigned. The background scheduler continues after closing the main window. Enable startup in Settings if you want it to run after sign-in.

**Early release. Keep a backup wake-up alarm.** Test on your own hardware, including reboot and offline use. Power-off, force-stop, volume, sleep settings, missing permissions and battery restrictions can prevent alerts.

## Optional encrypted sync

1. On your first device open the three-dot menu → Sync & devices → Enable sync. Save the recovery key in a password manager.
2. Choose Pair another. On the second device open Sync & devices and scan the QR code on Android or enter the code manually. Tap Pair device. The code works once for five minutes.
3. Check both device lists. An alarm intended for another device needs its scheduling confirmation. Unconfirmed alarms may only ring locally.

Only pair devices you trust. Every paired device can manage the group and create invitations. Anyone with the recovery key can join. To recover, enter it in the pairing field. If you lose every device and the recovery key, the operator cannot restore access. Removing a device rotates the group key and replaces the recovery key. Save the replacement. The removed device retains local copies and may still ring.

## Privacy and limits

Cloud sync is optional. When enabled, the clients encrypt alarm definitions, labels, timers, stopwatch data, preferences, device names and scheduling acknowledgements before upload. Cloudflare hosts the service. Device identifiers, public keys, membership, revisions, some operation metadata, encrypted sizes, traffic timing and push routing information remain visible to the service. The network providers process connection information including IP addresses. Local app data and exported backups are not encrypted by this sync layer. Android uses Firebase Cloud Messaging for refresh hints where available. Hints contain no alarm details. No ads or analytics.

The service supports up to ten active devices per group and limits requests, retained records and encrypted storage. There is no guaranteed service availability, external security audit, automatic expiry of inactive groups or self-service group deletion in this version. Deleting a record syncs a tombstone. Uninstalling the app does not remove synced data. Use local-only mode if these limits do not suit you.
