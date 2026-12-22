# Tempo 0.4.0 · accountless sync

This is the historical rollout record. See [0.5.2](windows-and-pairing.md) for the current public source, scanner and notification behaviour.

## Installation and recovery

[Official binaries and checksums](https://github.com/mynameistito/tempo/releases/tag/v0.4.0) are available without signing in. At the time of this release, only downloads and instructions were public. The release APK upgrades the signed 0.3 installation. Keep a backup wake alarm while completing [hardware acceptance](acceptance.md).

An unpaired installation works offline. Open **⋮ → Sync & devices**. Choose **Enable sync** once per group, then store the recovery key in a password manager. On a connected device choose **Pair another**. On the new device choose **Scan pairing QR** on Android or type the invitation, then tap **Pair device**. Manual entry also works without Google Play services. Check the roster on both devices and the exact alarm revision on the target before relying on it. Local data merges on enrollment. Avoid creating separate groups for devices that belong together.

The owner's Windows installation is already enrolled. Use it to invite the phone. The owner recovery backup is **Tempo Personal Recovery** in 1Password. This is personal material and must never enter GitHub Actions or app builds. For recovery use the recovery key in the pairing field of a fresh installation. Revoking a device replaces the recovery key. Update the backup after every replacement. Recovery without any device or backup key is unavailable.

For an existing private v1 installation, create the new group on one device and join it on the others. The local transition queues live items transactionally. It leaves the old server data behind Access. The two protocols do not exchange subsequent edits. The one-time Windows migration used an empty outbox, a single legacy member and a verified password manager backup.

## Protocol and storage

The app sends version 2 JSON via HTTPS POST to `/v2`. The WSS endpoint at the same path sends refresh hints. The older `/v1`, `/live` and `/health` paths remain behind Access. The Worker selects a separate SQLite Durable Object per server-generated group ID, with a separate directory for invitation routing. The existing namespace and legacy object remain in place.

- The directory has `routes` for lookup, group, owner and expiry, and `budget` for rate limits. Each group has `room` for encryption epoch, roster revision and sync revision, `members` for device identity, bearer digest, public key, encrypted key envelope, name, cursor, acknowledgment, last seen, push target and revocation, `grants` for wrapped keys, `records` for the latest event per hashed key, `recent` for duplicate suppression and `budget`. Table creation is idempotent.
- The Rust client generates a random 256-bit group key and a per-device X25519 keypair. Each active member has a sealed group key using crypto_box. AES-256-GCM protects record payloads, names and acknowledgments with random 96-bit nonces and context-specific authenticated data. Clients compare clear routing metadata with the decrypted event. Device credentials are kept in platform storage.
- An invitation contains 128 random bits and expires after five minutes. Recovery contains 256 random bits and remains valid until replaced. Separate domain-prefixed SHA-256 derivations provide lookup and wrapping keys. The service receives a lookup and encrypted grant. Joining consumes single-use invitations in a transaction. Member requests require the group header and a unique bearer. Every paired device can administer membership.
- Revocation checks epoch, roster and cursor before replacing ciphertext and survivor envelopes, removes all old grants, drops the removed bearer and push address, and closes the removed device's sockets. A new recovery grant is issued. Revocation cannot erase prior copies or local schedules.
- A batch carries up to 32 operations. The server orders accepted mutations and returns authoritative state on conflicts, writes or stale cursors. Matching parent IDs serialize concurrent edits. Deletes dominate edits to existing records. Tombstones prevent resurrection. Dismissal dominates a snooze on the same occurrence. Lower session generations cannot overwrite newer sessions. The last 1,024 accepted IDs suppress duplicates. Timestamps and remaining times render locally.
- Group limits are 10 active members, 32 retained revocations, 3,000 current records including tombstones and 1,800,000 serialized record characters. Creation is limited to 5 per IP and 100 globally per hour. Combined lookups and joins allow 80 per IP and 3,000 globally per hour. Each group permits 600 POSTs and 20 push batches per minute. Large histories can exhaust the quota. Local edits remain queued on failure.
- The public service sees IP addresses, routing, operation and membership metadata, revision counts, timing, payload sizes and push tokens. The public-key directory is trusted. No independent audit, automatic inactive-group cleanup, group deletion UI or remote wipe is provided. Local data and exports are outside transport encryption. [Cost estimates](cloudflare.md) model personal usage only. Public traffic and retained group data can increase usage. Rate limits do not cap infrastructure bills.

## Deployment record · 20 December 2026

The production Worker `tempo-clock` on Cloudflare Personal serves version `271b0e78-df2d-4596-b6f6-1efd195f2d0f` at 100%. Compared with `a12900cb-7d73-4e44-806d-b079201e21ca`, the ACCOUNT namespace and both server secret bindings were retained. Use the official cf CLI with the intended account selected. The original Alchemy provisioning files remain for reference. The manual private workflow now uses cf with the existing scoped token. The runner permissions and unattended update still need a live workflow run.

```powershell
bun.exe build apps/worker/index.ts --target=browser --external cloudflare:workers --outfile=dist/worker.mjs
node scripts/cf-output.mjs
cf deploy --prebuilt --dry-run
cf workers versions create --prebuilt --dry-run
cf workers versions create --prebuilt --message "Tempo encrypted groups v2"
# Set $id to the new version after inspecting the upload.
cf workers versions get $id --worker tempo-clock
$versions = ConvertTo-Json -InputObject @(@{version_id=$id;percentage=100}) -Compress
cf workers deployments create --worker tempo-clock --strategy percentage --versions $versions --dry-run
cf workers deployments create --worker tempo-clock --strategy percentage --versions $versions
cf workers deployments list --worker tempo-clock
2password env run .tools/health.tpl -- node scripts/health.mjs
```

The Access application **Tempo public sync v2** was created once with `cf zero-trust access applications create --body $body` after a dry run. Its self-hosted domain is exactly `tempo-clock.mynameistito.workers.dev/v2` with a bypass policy for everyone and application-level authentication. Do not duplicate this rule or broaden its scope. Health checks verified anonymous rejection on private paths, authenticated SQLite health, public validation and missing group rejection. Before rolling back, account for v2 users losing access if a legacy Worker is restored. Keep the existing Durable Object binding.

## Build and test record

```powershell
cargo.exe fmt -p tempo -p tempo-domain -- --check
cargo.exe clippy --locked --workspace --all-targets --no-deps -- -D warnings
cargo.exe test --locked --workspace
bun.exe run format
bun.exe run lint
bun.exe run check
bun.exe run test
bun.exe build apps/worker/index.ts --target=browser --external cloudflare:workers --outfile=.tools/worker.mjs
node tests/workerd.mjs
./scripts/native-android.ps1 -Release
2password env run .tools/signing.tpl -- pwsh -NoProfile -File scripts/sign-android.ps1
./scripts/package.ps1 -Release
./tests/doze.ps1 -ReleaseLab
```

An additional operator test ran with TEMPO_TEST_ORIGIN set to the deployed HTTPS origin using `cargo.exe test --locked -p tempo --lib workerd_clients_encrypted -- --ignored`. This creates persistent synthetic groups. Keep routine CI on local workerd. For the disposable Android lab, the Windows test binary ran `android_qr_roundtrip --ignored --nocapture` with a single-use lab invitation decoded from ADB in memory and supplied over stdin. Never use a personal group for this test.

- [Results](../tests/evidence/v4-tests.txt) cover 16 regular Rust tests, both Worker Vitest cases, two local workerd phases and an encrypted production round trip. Legacy recovery used retained SQLite after restart. The encrypted test used new groups in each phase. The race test admitted exactly one of two concurrent joins. Production tests covered isolation, revocation, recovery replacement, old-key denial and surviving member decryption.
- The [signed APK](../tests/evidence/v4-signature.txt) upgraded 0.3 on an Android 14 x86_64 emulator. [Setup](../tests/evidence/v4-setup.png) and [connected state](../tests/evidence/v4-connected.png) were captured. Windows paired from the Android invitation, read both disabled alarms and opened WSS. The emulator received a new disabled alarm in the background and [displayed it after an offline cold start](../tests/evidence/v4-synced-offline.png). WorkManager succeeded. This did not isolate FCM from WSS.
- A muted 30-second timer [fired in deep Doze](../tests/evidence/v4-doze.txt) with the UI closed and displayed the [ring activity](../tests/evidence/v4-ring.png). Local dismissal stopped the service. Physical audibility, Samsung battery restrictions, physical QR scanning and first-unlock behaviour still need [device acceptance](acceptance.md). The Windows installer ran and the installed helper synced. Windows signing remains unavailable.
- Anonymous downloads of the APK, Windows installer and standalone executable matched local SHA-256 checksums. Source was private at release. Deployment, signing and FCM credentials are held separately from personal recovery material.
