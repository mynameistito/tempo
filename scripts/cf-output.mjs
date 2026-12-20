import { mkdir, writeFile, copyFile } from "node:fs/promises";
const root = ".cloudflare/output/v1";
const dir = root + "/workers/default";
await mkdir(dir + "/bundle", { recursive: true });
await writeFile(
  root + "/config.json",
  JSON.stringify({ buildContext: { isPreview: false } })
);
await writeFile(
  dir + "/worker.config.json",
  JSON.stringify({
    name: "tempo-clock",
    compatibilityDate: "2026-04-01",
    workersDev: true,
    previewUrls: false,
    env: {
      ACCOUNT: {
        type: "durable-object",
        worker: "tempo-clock",
        exportName: "Account",
      },
    },
    exports: { Account: { type: "durable-object", storage: "sqlite" } },
    manifest: {
      type: "complete",
      mainModule: "worker.mjs",
      modules: { "worker.mjs": { type: "esm" } },
    },
  })
);
await copyFile("dist/worker.mjs", dir + "/bundle/worker.mjs");
