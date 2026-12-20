# Tempo 0.3 compared with Google Clock

On 20 December 2026, I compared the installed Android apps on one API 34 Google Play x86_64 emulator. The reference was com.google.android.deskclock 7.4 (504317960) supplied in that image. This does not establish equivalence with later Play Store releases or a Samsung phone. The device was unpaired, muted and outside the production account.

## Results

- Opened Alarm, Clock, Timer, Stopwatch and Bedtime at the same navigation coordinates. Entered 1 and 00 and saw [one minute](../tests/evidence/v3/nz.tempo-one-minute.png) in both. Android Back cancelled the [picker](../tests/evidence/v3/nz.tempo-07-15.png) and returned to the [alarm list](../tests/evidence/v3/nz.tempo-back.png).
- The first run revealed an 18 px offset in the centre of Tempo's dial. It selected 07:16 from the 07:15 taps. I adjusted the layout and repeated the test. The reference app can retain minute focus, so the final test explicitly selects hours before replaying the same gestures. Both final screens show 07:15 AM. A separate Rune pointer test asserts the saved value is 435 minutes from midnight and that the timer runs for 60 seconds.
- I manually added an [08:30 alarm](../tests/evidence/v3/v3-alarm-set.png) and a 09:00 alarm on the disposable emulator. I selected weekdays and weekends respectively, disabled the alarms and verified the [populated screen](../tests/evidence/v3/nz.tempo-populated.png). The automated comparison starts with an empty Tempo database. Google Clock supplies two disabled example alarms. Tempo never adds them to the owner's account.
- [Pixel diagnostics](../tests/evidence/v3/comparison.txt) measure the fraction of pixels where the luminance of the absolute RGB difference exceeds 24 out of 255. The region excludes system bars. Backgrounds, sample data and timestamps affect this figure. It cannot measure functional parity. The screenshots were inspected separately. The tool keeps Google reference images in ignored local storage.
- The signed APK [verified](../tests/evidence/v3/signature.txt) and installed over the previous release. I entered 30 seconds, started it, sent Home and am kill, turned the display off and forced deep Doze. Android reported an exact wakeup, a foreground alarm notification with two actions and [focused ringing activity](../tests/evidence/v3-ring.png). Dismiss here ended the service. See the [trace](../tests/evidence/v3-doze.txt). Audible output, hardware wake and real FCM delivery remain unverified.
- [Rust and two workerd phases](../tests/evidence/v3/tests.txt) passed. The first test command excludes the live workerd test, then the Node harness executes it in both phases. [Windows tests](../tests/evidence/v3-windows.txt) covered two native claims, no duplicate on refresh, single instance, close with scheduler, reopen and a short idle sample. The installed Windows executable matched the artifact hash and its replacement helper connected over TLS.

## Differences and outstanding checks

Bedtime provides recurring alarms. OS sleep tracking is unavailable. The original illustration, typeface, status bar, transitions, dial background and spacing differ. Advanced recurrence, local and remote scheduling, sync, pairing and diagnostics are specific to Tempo. The expanded alarm editor uses a 24-hour keyboard field. The system ringing activity retains the explicit local and all-device controls. Verify Google Clock versions in use on hardware, accessibility, rotation and the [physical acceptance steps](acceptance.md) before daily use.

## Reproduction

Run from a Windows checkout with the prerequisites in the [README](../README.md). The comparison uses Python with Pillow and the isolated TempoRelease AVD on emulator-5578, set to 720×1800 and 320 dpi. Grant notifications in the lab and dismiss first-run overlays. Use the signing template described in the private operations guide. Do not use an enrolled phone for these tests.

```powershell
cargo.exe fmt -p tempo -p tempo-domain -- --check
cargo.exe clippy --locked --workspace --all-targets --no-deps -- -D warnings
cargo.exe test --locked --workspace
bun.exe build apps/worker/index.ts --target=browser --external cloudflare:workers --outfile=.tools/worker.mjs
node tests/workerd.mjs
cargo.exe build --locked --bin tempo
./scripts/render.ps1
./scripts/package.ps1 -Release
$env:TEMPO_TEST_BINARY=(Resolve-Path dist/Tempo.exe).Path
python tests/windows.py
./tests/desktop.ps1
./scripts/native-android.ps1 -Release
2password env run .tools/signing.tpl -- pwsh -NoProfile -File scripts/sign-android.ps1
adb -s emulator-5578 install -r -g dist/Tempo.apk
python tests/compare_clock.py
adb -s emulator-5578 shell 'input tap 360 1650; sleep 2; input tap 566 585; sleep 0.7; input tap 360 1210; sleep 1.5'
./tests/doze.ps1 -ReleaseLab
```
