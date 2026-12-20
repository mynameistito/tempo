import alchemy from "alchemy";
import { DurableObjectNamespace, Worker } from "alchemy/cloudflare";
const app = await alchemy("tempo");
if (!process.env.TEMPO_BOOTSTRAP || process.env.TEMPO_BOOTSTRAP.length < 32)
  throw new Error("Missing bootstrap secret");
const ACCOUNT = DurableObjectNamespace("personal", {
  className: "Account",
  sqlite: true,
});
await Worker("tempo-clock", {
  entrypoint: "./apps/worker/index.ts",
  compatibilityDate: "2026-04-01",
  bindings: {
    ACCOUNT,
    ...(process.env.FCM_ACCOUNT
      ? { FCM_ACCOUNT: alchemy.secret(process.env.FCM_ACCOUNT) }
      : {}),
    BOOTSTRAP: alchemy.secret(process.env.TEMPO_BOOTSTRAP),
  },
});
await app.finalize();
