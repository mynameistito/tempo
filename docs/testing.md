# Tempo test record · 20 December 2026 NZDT

The following record covers the initial test phase. See the [subsequent deployment](production.md) for the authorized live setup and new build. All development tests used disposable local state. The only Android installation was on the isolated TempoLab emulator. No personal alarms were created, no production secrets were used and no infrastructure was deployed.

## Environment and commands

Windows 11 x64, PowerShell 7, Rust MSVC stable, Bun 1.5, Node, Android SDK 36, NDK 27.2.12479018, JDK 21, Gradle 8.11.1. The [build guide](../README.md) includes prerequisites. Run from the repository root. Install the pinned Rune checkout first. The Rust unit tests do not require a Worker. The test annotated with ignore needs a running workerd and is executed separately by the Node harness in two phases.

```powershell
./scripts/rune.ps1
cargo.exe fmt -p tempo -p tempo-domain -- --check
cargo.exe clippy --locked --workspace --all-targets --no-deps -- -D warnings
cargo.exe test --workspace --locked
bun.exe install --frozen-lockfile
bun.exe run format
bun.exe run lint
bun.exe run check
bun.exe run test
bun.exe build apps/worker/index.ts --target=browser --external cloudflare:workers --outfile=.tools/worker.mjs
node tests/workerd.mjs
cargo.exe build --locked --bin tempo
python tests/windows.py
./scripts/render.ps1
./scripts/package.ps1 -Release
./tests/desktop.ps1
$env:TEMPO_TEST_BINARY = (Resolve-Path dist/Tempo.exe).Path
python tests/windows.py
Remove-Item Env:TEMPO_TEST_BINARY
./scripts/android.ps1
```

[verify.ps1](../scripts/verify.ps1) runs the combined checks through rendering, excluding the formatting rewrite. The [complete verification run](../tests/evidence/verification.txt) was followed by [final Rust and Worker recovery tests](../tests/evidence/final.txt), [APK installation](../tests/evidence/android-build.txt), a repeated deep idle run and both Windows tests on the release binary. Do not run the two Windows process tests concurrently. The scheduler mutex is scoped to the test environment. Android assembly runs the following from the root and then strips the two shared libraries with the NDK before running the wrapper from apps/android.

```powershell
cargo.exe ndk --platform 26 -t x86_64 -t arm64-v8a -o apps/android/src/main/jniLibs build -p tempo --lib
Push-Location apps/android
./gradlew.bat assembleDebug
Pop-Location
```

## What passed

- The minimal Rune program built for both Android ABIs and Windows. A Windows headless snapshot and emulator launch succeeded. Rune was inspected at the [pinned revision](https://github.com/anomalyco/rune/tree/974f808cfceb4dee911c2a258c42007a3c206d69). The Windows DX12 renderer reported an NVIDIA GeForce RTX 5060 Ti. Android used the Rune Kotlin host.
- Rust formatting and Clippy passed for both project crates. Upstream Rune emits dependency warnings. Four application tests cover real Rune pointer and keyboard navigation, invalid and valid alarm edits, timer presets, stopwatch creation, 20 long-label timers, snooze, dismissal, schedule confirmation, expiry and failure. Eight domain tests cover clocks, overlapping timers, laps, suspension, reboot, Auckland gaps and folds, date, skip, one-off expiry, a year of recurrence, offsets, database recovery, stale writes, property tests and seeded simulation. See [Rust tests](../crates/domain/tests/reliability.rs) and [UI tests](../apps/desktop/src/tests.rs).
- Oxlint, TypeScript and one Workers Vitest integration test passed. The test runs inside the Workers pool and checks authenticated socket invalidation, bootstrap, replay, edits, schema rejection, deletion, snapshots, rate limiting and socket revocation. The installed pool reports an upstream rename to vitest-plugin. See [test](../apps/worker/index.test.ts).
- [Two Rust clients](../apps/desktop/src/workerd_clients.rs) used independent SQLite files, device IDs, connections and the actual Worker bundled under Miniflare. The harness shut down workerd, restarted from its persisted SQLite storage and ran fresh client processes. Pairing, alarm delivery to the client, failed and successful simulated scheduler reports, phone start, Windows pause, phone resume, remote lap, shared preferences, restart, competing dismiss/snooze, reset against a stale lap, recovery after 1,056 missed changes and revocation passed. The foreground UI, credential vault, actual FCM and TLS are outside that harness.
- The seeded test ran 2,400 iterations against a simplified in-memory server with separate SQLite clients, withheld transfers, duplicate replies, stale snapshots and final convergence. The one-year calendar test traverses daily deadlines including the first day, week and month. These are accelerated tests. They do not establish overnight battery reliability.
- [Windows scheduler](../tests/windows.py) used the real native helper, two concurrent six-second timer deadlines, a second helper launch, refresh and SQLite claim inspection. Two ring files and two distinct claims were recorded, with no duplicate after refresh. Audio, tray and toast side effects were disabled for isolation. The installer extracted a file with the same SHA-256 as the release executable in an isolated directory. The sandbox bypasses Start menu creation.
- Rune produced [40 PNGs and 40 element trees](../tests/visual) covering Clock, alarm list, alarm editor, timers, stopwatch, settings, ringing and light appearance. Sizes were 360×800, 412×915 at 2×, 800×600, 1280×720 and 1920×1080. The runtime test also varies DPI and uses a 1.25 text scale on the 412 layout. Visual inspection led to smaller controls on narrow views, a revised navigation layout and overflow handling. Images use isolated scenes with synthetic data. Android screenshots under [evidence](../tests/evidence) are captures from the installed application.

## Android execution

Android 14 / API 34 x86_64 Google Play image, WHPX and software graphics, 720×1800 at 320 dpi. The installed SDK's AVD manager lacked its device definitions. A separate AVD configuration was created with the installed image and fresh data. Use a disposable emulator only. The following commands show the sequence used in separate runs. Put the device on the relevant screen and arm a disposable alarm or timer before the destructive lifecycle steps. The coordinates in the Doze helper depend on the test layout. Never run the reboot or permission steps against a real phone.

```powershell
emulator -avd TempoLab -port 5576 -no-window -no-audio -no-snapshot -gpu swiftshader
$d = "emulator-5576"
adb -s $d emu avd name
adb -s $d install -r dist/Tempo-debug.apk
adb -s $d shell pm grant nz.tempo android.permission.POST_NOTIFICATIONS
adb -s $d shell am start -W nz.tempo/.Main
adb -s $d shell dumpsys alarm
adb -s $d shell input keyevent 3
adb -s $d shell am kill nz.tempo
adb -s $d shell input keyevent 223
adb -s $d shell dumpsys activity services nz.tempo
adb -s $d shell dumpsys window
adb -s $d shell dumpsys notification
adb -s $d shell pm revoke nz.tempo android.permission.POST_NOTIFICATIONS
adb -s $d shell pm grant nz.tempo android.permission.POST_NOTIFICATIONS
adb -s $d shell dumpsys package nz.tempo
adb -s $d reboot
adb -s $d wait-for-device
adb -s $d shell dumpsys alarm
./tests/doze.ps1 -Y 1053
```

- A Rune-created alarm at 15:26 registered an exact RTC_WAKEUP and show intent. With the UI closed the receiver launched the foreground service and ringing activity. [Alarm dump](../tests/evidence/android-alarm.txt) and [screen](../tests/evidence/alarm.png).
- The countdown registered an exact ELAPSED_WAKEUP. After Home, background process termination request and screen off, a foreground alarm notification exposed two actions. Snooze scheduled another deadline five minutes later. After re-ring, dismissal removed the service. [Timer](../tests/evidence/android-timer.txt) and [snooze](../tests/evidence/snoozed.txt). Ordinary am kill is different from force-stop.
- The first attempt to enter deep idle stopped at INACTIVE. The [retest](../tests/doze.ps1) simulated unplugging and confirmed mState=IDLE, screen off and no charging, then an active alarm service and focused ringing window. It restored battery and idle state. See [ADB evidence](../tests/evidence/doze.txt). The [final repeat](../tests/evidence/doze-final.txt) also passed on the rebuilt APK. After [the ringing activity appeared](../tests/evidence/final-ring.png), tapping Dismiss here stopped the service.
- Reboot during a countdown restored its deadline with about 73 seconds remaining. The ringing activity gained focus after expiry. See [reboot trace](../tests/evidence/reboot.txt) and [capture](../tests/evidence/reboot.png). The emulator did not have a secure first-unlock PIN.
- [Notification denial and restoration](../tests/evidence/notification-permission.txt) changed package permission flags. A process restart and APK replacement retained the analogue preference and timer records. [Post-upgrade capture](../tests/evidence/upgrade.png). Tests cover successive debug builds. The entire lifecycle matrix has not been repeated on the final binary.

## Limits and failed attempts

Cargo fmt --all on this Windows checkout exceeded the command-line limit by traversing Rune path dependencies. Selecting both project packages resolved it. Cargo-ndk required --platform 26. Early workerd tests encountered ESM configuration and prohibited SQLite PRAGMA usage, corrected by module bundling and a migrations table. A keyboard fixture lacked its Rune key handler. A test reused a moved Rust string after extending failure reporting. Both were corrected. One Windows close test timed out with reused test data and simultaneous builds. The harness now creates an isolated directory per invocation. The release executable did not run the attempted headless frame benchmark. Use the debug renderer for scene capture.

Live Cloudflare provisioning, internet round trips, forced hibernation, FCM, Android physical audibility and hardware vibration, Samsung battery restrictions, authentication before first unlock, Windows login, locked-workstation notifications and sleep wake, signing and remote CI were not verified. See the [acceptance procedure](acceptance.md). The emulator had no audio output. Do not treat a foreground-service trace as proof of audible wake-up.

## Measurements

The local real-workerd stopwatch test measured one push plus one pull at 15.38 ms with a computed display difference of 3 ms. A subsequent run measured 21.77 ms and 6 ms. Both clients shared the same computer clock. This is neither a WAN latency bound nor a display capture. The final run measured 16.71 ms and 12 ms. A ten-second sample after a 20-second warmup measured 15.6 ms CPU in the [Windows release main process](../tests/evidence/windows-release.txt) launched with the hidden-window flag. The [separate release rerun](../tests/evidence/windows-final.txt) measured 1,234.4 ms over ten wall seconds. This variation warrants profiling. The helper and GPU are excluded. Rendering load varies with visibility and other activity. An earlier release sample measured 1,187.5 ms while other work was active. No sustained 60 FPS, battery, foreground latency percentile or long-term idle network measurement is available.
