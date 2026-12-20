# Tempo internals

For public sync, [protocol v2](encrypted-sync.md) supersedes the original single-account transport, credential, wire format and server storage sections. The local alarm and timekeeping model still applies.

## Ownership and persistence

There is one owner and one named SQLite-backed Durable Object, `personal`. The Worker accepts no account selector and offers no public registration. Each installation has one SQLite file in its private app directory (Windows LocalAppData/Tempo, Android filesDir). Keep the file between upgrades. Clearing app data or uninstalling Android erases unuploaded changes. Revoking a lost device denies future service access but cannot erase its offline copies or cancel already-scheduled OS events.

Rust owns the Rune interface, preferences, alarm calculations, timer and stopwatch state machines, local storage, network transport and native reconciliation plan. The shared domain crate is independent of Rune. Platform adapters and the client live in the single binary/library package so Android can export Rune's JNI entry point. Alarm delivery is local. There is no cloud countdown or server job.

The [pinned Rune source](https://github.com/anomalyco/rune/tree/974f808cfceb4dee911c2a258c42007a3c206d69) uses a native Windows host and Android SurfaceView/Choreographer bridge. The Android host loads the same library as the Windows UI. Rune's view lifecycle cannot provide closed-process Android delivery. A manifest receiver, device-protected schedule and Kotlin service handle that. Windows uses a separate process with a kernel waitable timer, event handles, mutex, tray and one ringing process per claimed occurrence. The tray is owned by the helper. The normal close button closes the window. Stopping the helper suspends delivery until a launch or login registration starts it again.

## Time

UTC milliseconds represent instants. A running session stores a UTC anchor, boot marker, device ID, suspend-aware tick and previously accumulated milliseconds. On the originating boot it uses CLOCK_BOOTTIME on Android and GetTickCount64 on Windows. The boot marker uses the Android boot count and a rounded Windows boot-time estimate. Other devices and reboot recovery use the UTC delta clamped at zero. Paused sessions keep elapsed time. Remaining duration is derived, with negative values available as overtime. A timer that is already over cannot resume without an explicit restart. Reset/restart advances its generation. Stopwatch laps store cumulative milliseconds and splits are adjacent differences.

The foreground transport estimates server time from request midpoint and server response time, discards RTT above two seconds or negative samples and takes the median offset of up to five best recent RTTs. No OS clock edits. Offsets are persisted. UTC fallback can move with a large clock correction. There is no drift model or gradual slew. A running session anchored on a remote boot remains sensitive to wall-clock corrections. Windows boot detection can change after a manual time change and restart.

Alarm weekdays are a Monday-first bitmask. Zero selects one occurrence anchored to creation or a specific date. A blank zone follows the current device. Named zones use IANA rules. A nonexistent local time advances to the first valid minute within three hours. A repeated hour uses its earliest instant once. Skip advances the lower bound past that instant. A completed one-off remains available for editing but does not roll to tomorrow. Android recomputes wall events on broadcasts using java.time. Crossing unusual date-line transitions, travel with one-offs, Windows time changes while already waiting and differences between platform timezone databases need further testing.

## Local schema v2

[Migration](../crates/domain/src/schema.sql) uses SQLite user_version. Upgrading from v1 adds a confirmation table, retaining queued operations and local data. Later versions are rejected by older clients.

| Table | Purpose |
|---|---|
| state | Latest serialized event by entity key, including null tombstones |
| queue | Insertion sequence, unique operation ID and full event. Same transaction as local mutation. Limited to 10,000 outstanding operations |
| meta | Device ID, Worker origin, latest revision, measured offset, acknowledgements, devices, last sync, scheduler results and local Windows ring actions |
| confirmed | Last server-observed version by key and the response revision as a conservative upper bound. A device cursor at or beyond this bound indicates receipt, never proof of OS scheduling |
| delivery | Unique occurrence plus snooze count and local claim result for Windows |

The Android device-protected preferences hold delivery projections, notification state, handled IDs, local sound URI, and queued ringing actions. This allows delivery before unlock without copying the credential vault. Labels in these projections can be accessible before unlock. The main database is not stored there. Media bytes and OS permissions stay local. Never back up the credential store with the account export.

## Protocol v1

Production requires Cloudflare Access service authentication at the Worker hostname. The native client stores the service credential with the individually issued bearer in the platform vault. The same headers are supplied on HTTPS and WebSocket connections. The client refuses to forward an Access credential to an alternate origin. GET /health returns only the protocol and migration version. The synchronization endpoint is POST /v1. Each request includes v, device, command, input, name, cursor, operations and ack. Optional push registers an FCM token. Commands are join, invite, rename, revoke, rotate and sync. A successful join returns a random device bearer token once. Windows stores it in Credential Manager through Rune, Android uses RuneCredentials backed by Android Keystore with origin and device binding. The server stores only token and challenge digests. Invitations expire in five minutes. The DO allows twelve join attempts per minute across the account. This can temporarily block legitimate pairing. No production secrets are in the app.

The wire operation has id, key, parent and value. The value contains label, targets, sound and an externally tagged Alarm, Session, Action or Preferences. A null value is a delete. The server validates the envelope using Effect Schema. The loopback contract test uses Rust serialization, a real Worker, Rust deserialization and independent SQLite stores. Reply fields are events, acked, rev, full, conflicts, devices and server. An acknowledged ID means the server processed the operation. Conflicts return canonical state and a warning. Local queue entries are removed in the same transaction as merging the reply. Newer pending local edits are overlaid. A server response behind the current cursor cannot rewind local state.

The canonical SQLite tables are devices, push, invites, bootstrap, limits, migrations, current and changes. Device rows retain name, token digest, last seen, revocation, acknowledgement map and received revision. Changes assigns increasing revisions via SQLite. Current retains the latest operation including deletion markers. The most recent 1,024 changes are retained. A missing, out-of-range or conflicted cursor triggers a full snapshot. No expiry of tombstones or automated cleanup of old occurrence rows. Snapshots are currently single responses, so very large histories need pagination.

WebSocket upgrade at /live requires a bearer header. The object uses acceptWebSocket with device tags and serialized attachments. Notifications only invalidate local state. HTTPS retrieves the state after a hint. No second-by-second writes. Retry delay doubles to 120 seconds plus jitter on foreground HTTPS failure. Foreground periodic reconciliation is ten minutes with a live socket and one minute without it. Android also enqueues network-constrained WorkManager requests on backgrounding, boot, shared actions and optional FCM data messages. Android may defer those requests. Without configured FCM, a closed phone may not see a new alarm before reopening. Windows has a separate background connection. The deployed Windows helper has completed a live TLS sync. Phone pairing, push and reconnect testing on hardware are still pending.

## Ordering and conflicts

- Independent keys commit separately. On a shared key the first valid operation with the current parent wins. A later edit from that same base is rejected. This covers simultaneous edits, pause/resume, offline changes and preferences. Preferences are one record, so unrelated simultaneous preference edits can conflict.
- A deletion beats an existing edit even with a stale parent. Tombstones cannot be edited. Undo creates a fresh identity. A duplicate operation ID is skipped in retained history, and parent checks protect compacted entities.
- Session generations never decrease. An old start cannot cross a reset. Competing operations on the same base, including reset versus resume and concurrent laps, are first-accepted. Losing laps are not automatically merged. This is a known limitation.
- Alarm occurrences use definition ID plus scheduled UTC instant. Timer occurrences use key plus generation. Snooze count is part of the action key. Dismissal supersedes a conflicting snooze of the same occurrence and count. It cannot address tomorrow's alarm. Devices following different local zones can have distinct occurrence IDs.
- Acknowledgements map definition IDs to OS deadlines, or negative values on failure. Receipt of the entity alone cannot mark a phone armed. A stale or absent acknowledgement means waiting. Enabled alarms close to firing show an unconfirmed warning. Device acknowledgements are observations at scheduling time. Later revocation of permissions or OS intervention can invalidate them before the next update. Windows multiplexes all deadlines on the earliest waitable timer.
- A local Windows claim is written before launching a ringing child. This prevents duplicates but a crash in between can lose that alert. Android validates the PendingIntent token and removes its projection before delivery. These are not crash-proof exactly-once guarantees.
