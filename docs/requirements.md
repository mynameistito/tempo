# Requirements review · 20 December 2026

This is a test build. Each row applies the indicated status to the requirements in its scope. Verified means the narrow test named in that row ran. A local workerd run is separate from a deployed account, an Android emulator is separate from an S21 Ultra, and successful scheduling cannot guarantee audible delivery. See [execution records](testing.md), [platform acceptance steps](acceptance.md), [protocol and conflict rules](architecture.md) and [private deployment](cloudflare.md).

## Product and shared experience · sections 1–3, 8–10

| Scope | Status | Evidence, impact and outstanding work |
|---|---|---|
| Windows x64 executable, Android x86_64, Rune pin and native hosts | Implemented and verified | Built and launched on Windows and the API 34 emulator. Real Rune UI and native delivery adapters. |
| Galaxy ARM64 and other API levels | Blocked by an identified external dependency | ARM64 built into the APK. S21 Ultra and other OS images were not exercised. Run the Android acceptance matrix on each target. |
| Personal ownership, no public sign-up, one canonical account, additional devices | Implemented and verified | Local Worker consumed bootstrap once, paired a second device and rejected reuse. |
| Persistent local state, shared settings, timers, alarms, watch and laps | Implemented and verified | SQLite reopening, Worker restart, two independent stores, Android app upgrade. Live Windows activation and background sync also succeeded. Phone pairing remains outstanding. OS capabilities and credentials remain local. |
| Digital clock, analogue mode, calendar, default world clocks, time differences, empty states, sync label | Implemented and verified | Rune headless scenes and installed phone captures. |
| Seconds, 12/24 display, named city search, removal, next alarm countdown and active sessions | Implemented but runtime verification pending | Test all combinations with half-hour zones, AM/PM, large font and short windows. The dial supports AM/PM and 24-hour selection. Keyboard entry uses 24 hours. |
| Auckland timezone, travel and en-NZ | Partially implemented | Auckland fallback and NZ-style date, system local zone and named zones supported. English formatting is not a complete locale engine. Verify travel while open. |
| Alarms, validation, one-off, specific date, recurrence, weekdays, skip, stable occurrences, snooze and dismiss isolation | Implemented and verified | Domain fixtures, Rune form test, real Android one-off and countdown, simulated delayed action and next recurrence. |
| Alarm labels, presets, duplicate, edit, enable, delete, undo, device selection, silence, snooze duration and limit | Implemented but runtime verification pending | Test each expanded row and defaults on both platforms. Undo recreates an item with a fresh identity. |
| Alarm and timer sound selection, preview, import, gradual gain, vibration | Partially implemented | Two bundled WAVs. Android has a local audio URI, fallback, vibration and ramp. Windows lacks file import and ramp. Imported bytes do not roam. Test device playback, revoked file access and DND. |
| Ringing screens, time, identity, snooze, dismiss here or everywhere and configurable default | Partially implemented | Android notification actions and activity, Rune screen and isolated occurrence logic tested. Notification actions are local. Verify simultaneous native rings, remote snoozes and remote dismissal during sleep. |
| Independent countdowns, elapsed and remaining, pause, resume, expiry, restart, persistence | Implemented and verified | Rust state changes, two-client controls, real phone countdown and reboot, simultaneous Windows claims. |
| Custom durations, labels, eight quick presets, saved and recent durations, add, subtract, duplicate, reset, delete, overtime, progress and end time | Implemented but runtime verification pending | Quick 30 seconds, saved state and progress exercised. Test remaining controls and every duration boundary on both devices. |
| Stopwatch start, pause, resume, resets, laps, hundredths, elapsed after restart | Implemented and verified | Rust and real-workerd recovery tests, running Rune watch scene. |
| Stopwatch sessions, splits, lap comparisons, statistics, CSV | Partially implemented | Independent named sessions persist. Reset clears laps, with no automatic archive. Verify CSV and statistics on device. Android export currently stays in app-private storage. |
| Google Clock layout, dark and light, responsive rail and tabs, large digits, FAB, touch and keyboard | Implemented and verified | Sixty Rune renders and trees, keyboard and pointer tests, and the [Google Clock comparison](clock-comparison.md). |
| Google Clock feature parity | Partially implemented | Bedtime uses recurring alarm events. No sleep tracking, Assistant routines, Digital Wellbeing integration, soundscapes or system-wide bedtime mode. Confirm the bedtime reminder and wake alarm together on hardware. |
| System theme, accent, reduced motion, accessibility, fonts, Android system back, insets, landscape and haptics | Partially implemented | Theme and accent stored, native chrome follows selection, semantic labels and keyboard actions exist. Full TalkBack, Narrator, reduced-motion behaviour, Android Back and haptics need review and remaining adaptation. Test the accessibility steps. |
| Windows controls, resizable window, on-top, DPI, monitors, login, tray | Implemented but runtime verification pending | Window lifecycle ran. Test pin restoration, live registration, tray menu and mixed DPI outside the isolated harness. |
| Compact mini window and configurable minimise to tray | Not implemented | Normal close leaves the tray helper active. A secondary compact view and distinct minimise policy still need UI and lifecycle tests. |
| Settings for globals, local options, sync, devices, defaults, export and restore | Partially implemented | Globals sync as one preference record. JSON exports and missing-entry restore are local. Timers restore paused and alarms disabled. Add Android file picker export and verify restore on a blank installation. |


## Native reliability, time and synchronization · sections 4–7

| Scope | Status | Evidence, impact and outstanding work |
|---|---|---|
| Android AlarmManager, setAlarmClock, exact elapsed timer, receiver, immutable PendingIntent, foreground service, notification actions and full-screen wake | Implemented and verified | API 34 RTC and elapsed dumps, foreground notification, screen off, deep idle, snooze, re-ring and dismissal. See [evidence](../tests/evidence). |
| Offline process loss, reboot and device-protected rescheduling | Implemented and verified | Local-only emulator test with Home, am kill, screen sleep and countdown across reboot. Explicit removal from Recents and secure Direct Boot remain separate checks. |
| Locked Boot before unlock, update, travel, manual time, automatic silence, permission restoration, concurrent rings and recurrence | Implemented but runtime verification pending | Broadcast handling and device-protected projections exist. Exercise with a PIN, exact access toggles on API 31–32, several overlapping deadlines, travel, reboot and package replacement. |
| Android capability UI, channels, exact alarms, full-screen, notifications, battery, volume, next local event and last result | Partially implemented | Notification permission denied and restored. Diagnostics report platform state and Samsung guidance. Verify refresh after every settings change, channel downgrade, battery saver, Do Not Disturb and full-screen denial. No automatic OEM exemption. |
| Samsung restrictions, real speakers, vibration and locked delivery on ARM64 | Blocked by an identified external dependency | No physical S21 Ultra available. Test overnight, offline and with Bluetooth, OEM sleeping policies and battery restrictions per acceptance guide. |
| Powered-off delivery, Android force-stop, forbidden alarms or guaranteed wake under unsupported power policies | Unsupported by the operating system | Restore permissions, power on and relaunch after force-stop. Recheck schedule before relying on delivery. |
| Windows waitable timer, separate background helper, single scheduler, duplicate claim suppression, close and reopen | Implemented and verified | Muted Windows native test scheduled two independent deadlines and reissued refresh. Window test confirmed singleton, helper survival and reopening. |
| Windows wake timers, locked workstation, minimized, sleep/resume, login restart, audible playback and tray activation | Implemented but runtime verification pending | Helper requests wake where allowed. Test on AC and battery using powercfg, verify after login and at lock screen. Requires an active user session. |
| Windows toast activation, native actions and missed policy | Partially implemented | Toast plus a separate ringing window. No direct toast action buttons. One or ten minute catch-up with SQLite claims and limited lookback. Verify missed record after sleep, longer gaps and native activation. A crash between claim and launch can lose a ring. |
| Time library, UTC anchors, monotonic timing, reboot, local and fixed IANA recurrence, NZ DST, offsets | Implemented and verified | Domain and property tests for suspend, jumps, reboot, fold, gap, nearest valid time, dated occurrences, skipped days, negative durations and RTT rejection. |
| Drift, manual clock change, extended outage and travel | Partially implemented | Median offset and fallback UTC recovery are implemented. Remote clocks can jump with large corrections. No gradual slew. Test time changes during native waits and travel with one-off alarms. |
| SQLite migrations, protocol v1, transactional outbox, snapshots, revision order, duplicate suppression, tombstones, compacted log | Implemented and verified | Android v1 upgrade, independent Rust clients with real workerd DO SQLite, 1,056 missed revisions, restart and snapshot recovery. Tombstones and action records remain indefinitely. Large histories need pagination and retention testing. |
| WebSocket hibernation interface, invalidation, HTTPS requests and foreground backoff | Partially implemented | Authenticated WebSocket invalidation and close tested in Workers runtime. Windows used live TLS. Hibernation eviction, network switches and stale sockets need deployed tests. Background retries have different timing. |
| Android WorkManager and FCM, Windows background sync | Implemented but runtime verification pending | The endpoint is deployed. Google validated the sender, and the installed Windows helper synced. Test a paired physical phone with no foreground process. Unpaired builds remain standalone. No timely remote delivery guarantee. |
| Local, uploaded, received, failed, waiting and imminent alarm warnings | Implemented and verified | SQLite watermarks, matching revision and expiry tests, simulated phone negative and positive receipts. A stale receipt cannot confirm a new revision. Verify OS permission revocation on real paired devices separately. |
| Conflicting edits, pause/resume, reset, concurrent laps, delete, stale commands, dismiss/snooze | Partially implemented | First valid parent wins for concurrent updates, deletes fence edits and dismiss beats snooze. Same-session competing laps and independent fields of one settings record can lose the later change. Add per-field and lap reconciliation, exercise all simultaneous races. |
| One-use bootstrap, expiring invitations, device tokens, limits, revoke and reconnect | Implemented and verified | Local authenticated Vitest and Rust client tests include reuse, rate limit, revoke and restart. Expiry time boundary and real credential storage require separate tests. |
| Android Keystore, Windows Credential Manager, QR, renaming, last seen, list, recovery | Implemented but runtime verification pending | Use [pairing procedure](cloudflare.md) on actual devices. QR needs an external reader. Recovery rotates the bootstrap through the same private deployment. |
| Credential rotation and loss recovery UI | Partially implemented | Server rotation command exists. No automatic rotation or in-app recovery wizard. Verify token replacement and old-session closure before enabling automated rotation. |

## Engineering, tests and distribution · sections 10–18

| Scope | Status | Evidence, impact and outstanding work |
|---|---|---|
| Workspace structure, locks, pinned Rune, native bridge, Rust, Bun, TypeScript, Effect, DO SQLite, Alchemy, Vitest | Implemented and verified | Local builds, frozen install, Worker bundle, schema round-trip, typecheck and test logs. Related Rust modules share two crates. |
| Format and lint | Implemented and verified | rustfmt and Clippy for project code, Oxfmt with Ultracite and Oxlint. Upstream dependency warnings remain. |
| Typed errors, structured logs, dependency injection, bounded queues, contracts | Partially implemented | Typed storage errors, state machines, injectable time, isolated databases, 10,000-operation cap, 32-operation batches and Rust/Effect round trip. Some platform failures use plain diagnostics. Transport and scheduler test seams are not universal. Improve observability and large-payload handling. |
| Deterministic and random simulation | Partially implemented | See scenario table. Independent storage, clocks as data, synthetic scheduling and a real Worker restart. A single arbitrary fault simulator combining all platform and network events is missing. |
| UI testing, image evidence and physical checklist | Implemented and verified | Headless renders, trees, keyboard, pointer, large labels and real emulator interactions. The physical checklist is supplied, not executed. |
| Idle cost, 60 FPS, subsecond controls, battery, timing under network skew and multi-day soak | Partially implemented | [Measured samples](testing.md) cover local loopback and Windows process CPU. Run sustained frame, network traffic, Android battery and hardware soak measurements before making performance claims. |
| Windows installer, x64 binary, debug APK with ARM64 and x86_64, Worker module | Implemented and verified | Files built locally, sandbox installer hash comparison, emulator installation, Worker executed locally. Windows package is a per-user EXE installer. |
| CI automation, signing and artifact publication | Implemented but runtime verification pending | GitHub Actions configured with read-only access. Private GitHub workflows include a manual production update and Android signing. Check the remote runs before relying on CI. Windows is unsigned. No public release. |
| Cloudflare, Access, Alchemy production update and Windows enrollment | Implemented and verified | Deployment succeeded, namespace stayed stable on update, anonymous traffic was rejected and the private health probe read SQLite. One active Windows enrollment was verified. |
| Firebase Android registration, FCM authorization, signing materials | Implemented and verified | Registered nz.tempo and confirmed a Google validate-only send. The dedicated signing key was stored and verified with 1Password. |
| Physical push, Windows-to-phone pairing and background receipt | Blocked by an identified external dependency | The S21 Ultra is not connected. Use the signed package with the owner’s invitation and run the physical acceptance checks. |
| Cost model, deployment, protocol, schema, build, results, limitations, acceptance documents | Implemented and verified | Local documentation and test outputs included. Pricing is a model based on published rates. Actual usage depends on hosting and traffic. |
| Final review and daily-use readiness | Partially implemented | Local requirements review completed. No independent external reviewer or physical acceptance. Maintain a separate wake alarm until delivery and recovery are verified. |

## Scenario coverage from section 12

| Scenario | Status | Boundary and remaining test |
|---|---|---|
| 1–2 Windows alarm to phone, schedule report | Implemented and verified | Two Rust clients and real workerd, synthetic phone scheduler. |
| 3 Both disconnected and local execution | Partially implemented | Each OS delivery tested independently. Repeat with both clients actually paired, then offline. |
| 4–7 Cross-platform pause, resume, lap and client restart | Implemented and verified | Rust simulation through workerd with separate SQLite stores and restarted processes. |
| 8–9 Offline desktop receives phone dismissal | Implemented and verified | Simulated clients, competing snooze and later reconciliation. |
| 10 Conflicts while offline | Implemented and verified | Simulated reset and stale lap plus competing edits in the Worker integration. |
| 11–12 Revoke device, replay edit after deletion | Implemented and verified | Worker tests reject authenticated access and preserve tombstone. |
| 13 Delayed dismissal across recurrences | Implemented and verified | Rust occurrence scope and planning tests. |
| 14 Auckland seasonal transitions | Implemented and verified | Gap, fold, travel and year tests. |
| 15 Object restart | Implemented and verified | Miniflare disposed and recreated with persisted DO SQLite. |
| 16–18 Imminent or unreachable phone and failure | Implemented and verified | UI status function and simulated acknowledgements, including missing, expired and negative values. |
| 19 Lost FCM and reconciliation | Partially implemented | Forced full recovery after missed hints. No actual FCM service tested. |
| 20 Simultaneous timers and alarms | Partially implemented | Concurrent Windows timers and synthetic claims tested. Repeat with mixed alarms, simultaneous Android sound and actions. |
