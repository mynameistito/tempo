# Cloudflare operations

**Use [v2 deployment and pairing](encrypted-sync.md) for Tempo 0.4 and later.** The commands for Alchemy and the Access credential below record the original 0.2 installation. Do not rerun bootstrap or the old deploy for v2. The public route uses a path-specific Access exception. The historical cost example covers one small group only.

## Original private deployment

The production Worker is **tempo-clock** in Cloudflare Personal, on the workers.dev host prefilled by the apps. The account-wide wildcard Access application is unchanged. A more specific Access application covers only this hostname. Its Service Auth policy accepts the dedicated Tempo service identity. Anonymous requests return 401. HTTPS and WebSocket clients additionally authenticate to the Durable Object with their own device credentials. The Access credential alone cannot pair or fetch personal data. It is kept alongside the device token in the platform vault. Secrets are never placed in query strings.

The native endpoint requires both the Access credential and a personal invitation. Revoke a lost device in Settings. Rotate the gateway credential if it may also have been extracted. A gateway rotation requires reprovisioning clients, so keep a working recovery path. The Access token expires in December 2028. Renew the FCM public certificate and matching private key before December 2028 as well.

**Billing notice.** The Personal dashboard displayed an outstanding balance during provisioning. Deployment and subsequent update succeeded. Billing was not modified. Service interruption could stop sync, though previously scheduled local alarms remain local.

## Original operations

The original installation used the **Private deployment** Actions workflow on main. Select the Worker or signed APK explicitly. Push and pull-request CI receive no production secrets. The Worker job builds and tests the module, then runs [the production Alchemy resource](../packages/infrastructure/production.ts) using a Workers Editor token limited to this script. The standard provider reads the account's subdomain, outside this token's scope. The production resource instead reads settings for the single script, creates the SQLite namespace only on first binding, verifies the same namespace after every update, disables preview URLs and refuses destruction. Keep the script and binding names unchanged. The original [general Alchemy example](../packages/infrastructure/alchemy.run.ts) is for a separate new account only. Do not run it against the live account.

The repository has encrypted Actions secrets for the Cloudflare account identifier, scoped deploy credential, Access health probe, Alchemy password, bootstrap, messaging key, SDK configuration, signing keystore and signing password. Corresponding secret items are in the **github-actions** vault under **Tempo**. The account identifier is non-secret. Never commit resolved files or enable untrusted workflows with secret access. Only the repository owner can manually dispatch signing and deployment jobs from main. Review changes before running them. Logs and uploaded artifacts are public. The Android signing job materializes the signing key in the ephemeral runner directory and removes it in a finally block. A persistent local copy is in the owner's TempoSigning directory under LocalAppData. Keep the 1Password backup for upgrades.

For manual maintenance, use the reference names in the example environment template. Provide CLOUDFLARE_ACCOUNT_ID through the process environment and use separate templates for deployment, health, Windows enrollment and signing. Commands used from the root are below. The dot-tools templates contain references only and are excluded from Git.

```powershell
bun.exe install --frozen-lockfile
bun.exe run lint
bun.exe run check
bun.exe run test
bun.exe build apps/worker/index.ts --target=browser --external cloudflare:workers --outfile=dist/worker.mjs
2password env run .tools/deploy.tpl -- bun.exe packages/infrastructure/production.ts
2password env run .tools/health.tpl -- node scripts/health.mjs
./scripts/package.ps1 -Release
2password env run .tools/desktop.tpl -- ./dist/Tempo.exe --enroll-windows
./scripts/native-android.ps1 -Release
2password env run .tools/signing.tpl -- pwsh -NoProfile -File scripts/sign-android.ps1
```

Only the first trusted Windows installation needs the enrollment command. Normal installations use an invitation. Windows enrollment stores the issued credential in Credential Manager and persists the Worker address in the user's database. The one-time bootstrap is consumed. To recover after losing every device, replace the bootstrap with a fresh unique 1Password value, update the corresponding Actions secret, redeploy the same namespace, enroll a fresh installation, then revoke lost devices. A paired installation with a lost credential needs a fresh local identity. Back up unsynced data before replacing an installation.

## Push

The Firebase project **tempo-clock** is on Spark, with Analytics and Gemini disabled at creation. Its Android registration is **nz.tempo**. The dedicated sender has only the Firebase Cloud Messaging API Admin role. A temporary app-registration role was unassigned after setup. The Worker authenticates with a server-only credential. Google accepted a validation-only FCM send. A real phone must be paired to test push delivery. No Firebase database or Firebase authentication is used.

The backend sends a collapsible normal-priority data hint after state mutations. A hint contains no alarm contents. WorkManager pulls authoritative state with the device credential. Normal-priority messages can be delayed during Doze. A push cannot guarantee that a newly created alarm reaches the phone. Rely on local scheduling and check acknowledgements. See [FCM server authentication](https://firebase.google.com/docs/cloud-messaging/auth-server) and [message priority](https://firebase.google.com/docs/cloud-messaging/android/message-priority).

## Monthly operating estimate in USD

The figures below are a planning model, not metered use. On the Workers Free plan the modeled incremental bill is **$0/month** if all daily and per-invocation limits are met. An account already on Workers Paid has a plan charge, typically $5/month minimum. Pricing references are [Workers](https://developers.cloudflare.com/workers/platform/pricing/) and [SQLite-backed Durable Objects](https://developers.cloudflare.com/durable-objects/platform/pricing/). Check rates and eligibility before deploying.

Assume five devices, thirty days, up to 200 state changes per day across the account, four recipient fetches and four scheduling reports per change, one hundred socket connections per day, and a conservative extra 1,000 catch-up requests per day. This gives about 2,900 requests per day or 87,000 per month. Bad networks, retries and public traffic can increase this significantly.

| Meter | Planning quantity | Free allowance or treatment |
|---|---|---|
| Worker requests | 87,000/month | 100,000/day. Free CPU allowance 10 ms per invocation, not measured in production |
| Durable Object requests | Roughly 87,000/month | 100,000/day |
| Active duration | At 0.125 GB and 0.1 active seconds per request, about 1,088 GB-s/month | 13,000 GB-s/day. Hibernated time excluded |
| SQLite reads | 100 rows per request gives 8.7 million/month | 5 million/day |
| SQLite writes | 10 rows per request including indexes gives 870,000/month | 100,000/day |
| SQLite storage | Example budget under 100 MB for personal history | 5 GB total |
| WebSockets | 3,000 upgrades included above. Outbound refresh hints only | Incoming messages billed at 20 to 1 for DO requests. No outgoing message charge |
| Other services | No Cron, R2, D1 or paid messaging service required | Optional FCM transport. No SMS |

These estimates assume modest snapshots and limited reconnects. Logs, unbounded user history, storage growth, CPU use and malicious traffic need monitoring. This implementation uses [WebSocket hibernation](https://developers.cloudflare.com/durable-objects/best-practices/websockets/). Foreground clocks render from stored anchors. No per-second sync is needed. Cleanup runs with mutations and invitation creation. Durable Object alarms would add wakeups without improving local alarm delivery, so none are provisioned.
