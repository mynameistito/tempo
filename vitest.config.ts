import { cloudflareTest } from "@cloudflare/vitest-pool-workers";
import { defineConfig } from "vitest/config";
export default defineConfig({
  plugins: [
    cloudflareTest({
      main: "./apps/worker/index.ts",
      miniflare: {
        compatibilityDate: "2026-04-01",
        compatibilityFlags: ["nodejs_compat"],
        bindings: { BOOTSTRAP: "test-only-initial-code" },
        durableObjects: { ACCOUNT: { className: "Account", useSQLite: true } },
      },
    }),
  ],
  test: { include: ["apps/worker/**/*.test.ts"] },
});
