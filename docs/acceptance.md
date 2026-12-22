# Physical-device acceptance

Use disposable test alarms, keep a separate trusted alarm and record OS version, build, local timezone, battery policy, observed ring time and result for each check. The emulator and a muted desktop test do not certify audibility.

## Galaxy S21 Ultra

- [ ] Install the intended signed ARM64 build. Check exact alarms, notification permission, channel priority, full-screen special access and alarm stream volume. Deny and restore each available capability. Confirm warnings and recovery.
- [ ] In Samsung Battery → Background usage limits remove Tempo from Sleeping and Deep sleeping apps. Compare unrestricted and default policies. Confirm DND allows alarms. Test Bluetooth connected and disconnected.
- [ ] Arm an alarm for five minutes ahead while online. Enable airplane mode, remove the UI from recents and lock the phone. Verify screen wake, label, actual time, sound, progressive volume, vibration and both notification buttons.
- [ ] Repeat while unplugged in battery saver, then overnight in Doze. Test ordinary process death independently from a deliberate force-stop. After force-stop reopen Tempo and confirm rescheduling before relying on it.
- [ ] Arm repeating and dated alarms plus overlapping timers. Reboot a PIN-protected phone without first unlocking. Verify Direct Boot delivery, then unlock and check that no duplicates occur. Repeat after package update.
- [ ] Revoke access to imported media and verify the bundled fallback. Check automatic silence, snooze limit, two concurrent rings and delayed actions against a future recurrence.
- [ ] Test a local 07:00 and fixed Pacific/Auckland 07:00 after travel and manual time correction. Check a running countdown across clock correction, reboot and DST.
- [ ] Test portrait, landscape, high font scaling, TalkBack, keyboard dismissal, system back and display cutouts. Confirm a cold relaunch retains settings, labels and history.

## Windows 11

- [ ] Verify the Start menu shortcut, single instance, tray reopening, complete exit and registration at next login. Stop the tray scheduler before replacing binaries.
- [ ] Check audible delivery with the main window open, minimized, closed and workstation locked. Verify native Windows notification, dismiss, snooze and simultaneous deadlines. Confirm no extra window opens. Clear a notification, then dismiss using the button. Confirm both stop the matching phone alert. Block Windows notifications and use the tray to dismiss ringing alerts. Verify the following recurrence is still scheduled.
- [ ] Check supported sleep states with `powercfg /a` and armed wake timers with `powercfg /waketimers`. Test on AC and battery. Test resume inside and outside the missed-alarm interval. Verify the missed record. Do not assume powered-off delivery.
- [ ] Move the clock between monitors at different DPI settings. Check resizing, keyboard shortcuts, pinning and assistive technology.

## Personal account

- [ ] Pair both devices, try reusing and expiring a challenge, revoke one and recover. Verify no token or code appears in logs or backups.
- [ ] Create a phone-only alarm while that phone is disconnected. Verify waiting, imminent warning, failed-schedule status on denial and confirmation only after the matching revision is scheduled.
- [ ] Exercise cross-device pause, resume, resets, laps, offline edits, competing actions and deletes. Restart both devices and the deployed object. Check convergence including preferences.
- [ ] Check FCM while the phone is backgrounded, delayed and offline. Verify subsequent catch-up without a hint. Measure elapsed-time agreement and command latency on the actual network.
- [ ] Keep the fallback alarm in service until all critical delivery, permission and recovery scenarios pass on the intended hardware.

## Google Clock interaction checks

- [ ] Install over the previous signed Tempo APK. Verify existing preferences, pairing and schedules survive. Confirm the three-dot menu opens Settings.
- [ ] With a backup alarm in place, compare the AM/PM picker and the inner and outer 24-hour rings. Drag through individual minutes and verify the stored time matches the display. Cancel with Android Back and confirm no alarm was created.
- [ ] Confirm the repeat days and target devices on each new alarm. Confirm the next occurrence remains scheduled after dismissal. Check Bedtime and Wake up separately with the phone locked. Bedtime is an audible alarm.
- [ ] On Timer enter 1 and 00, start, pause, add one minute, resume and reset. Check the presets under the three-dot menu. On Stopwatch start, lap, pause, reset and switch sessions from the menu.

## Encrypted sync on a physical phone

- [ ] Update the signed APK in place. Open Sync & devices, scan a disposable invitation and tap Pair device. Confirm that a second device cannot reuse that code. Check manual entry after the scanner is cancelled.
- [ ] Confirm both rosters, edit a disabled alarm, and verify it persists on both devices through a reboot. Arm a disposable timer with the phone offline. Confirm Windows shows pending until the phone acknowledges the exact revision.
- [ ] With the Android UI closed and the WebSocket disconnected, check that an FCM hint triggers WorkManager and native scheduling. Repeat with delayed hints and verify foreground catch-up.
- [ ] In a disposable test group, revoke an offline device. Check closed sockets and stale credentials, old recovery key rejection, replacement key recovery, and decryption by a retained device. Cancel local alarms on the removed device manually.
