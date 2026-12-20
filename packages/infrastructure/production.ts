import { readFile } from "node:fs/promises";

import alchemy, { type Context, Resource } from "alchemy";

// The scoped Workers Editor token can update this script but cannot list
// account subdomains. Use the script's settings as the deployment checkpoint.
function required(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error("Missing " + name);
  return value;
}
type Output = { script: string; namespace: string };
type Settings = {
  bindings: {
    name: string;
    type: string;
    class_name?: string;
    namespace_id?: string;
  }[];
};
const script = "tempo-clock";
const endpoint =
  "https://api.cloudflare.com/client/v4/accounts/" +
  required("CLOUDFLARE_ACCOUNT_ID") +
  "/workers/scripts/" +
  script;
const headers = { Authorization: "Bearer " + required("CLOUDFLARE_API_TOKEN") };
async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  const response = await fetch(endpoint + path, {
    ...init,
    headers:
      typeof init.body === "string"
        ? { ...headers, "Content-Type": "application/json" }
        : headers,
  });
  const result = (await response.json()) as {
    success: boolean;
    errors?: { code: number }[];
    result: T;
  };
  if (!response.ok || !result.success)
    throw new Error(
      "Cloudflare " +
        response.status +
        " codes " +
        result.errors?.map((e) => e.code).join(",")
    );
  return result.result;
}
async function namespace() {
  const settings = await request<Settings>("/settings");
  const binding = settings.bindings.find((b) => b.name === "ACCOUNT");
  if (
    binding &&
    (binding.type !== "durable_object_namespace" ||
      binding.class_name !== "Account" ||
      !binding.namespace_id)
  )
    throw new Error("Unexpected account binding");
  return binding?.namespace_id;
}
const deploy = Resource(
  "tempo::Worker",
  { alwaysUpdate: true },
  async function (
    this: Context<Output>,
    _id: string,
    _props: Record<string, never>
  ) {
    if (this.phase === "delete")
      throw new Error("Refusing to remove the personal account");
    const previous = await namespace();
    const bootstrap = required("TEMPO_BOOTSTRAP");
    if (bootstrap.length < 32) throw new Error("Invalid bootstrap");
    const fcm = required("FCM_ACCOUNT");
    if (JSON.parse(fcm).project_id !== "tempo-clock")
      throw new Error("Wrong messaging project");
    const data = new FormData();
    data.set(
      "metadata",
      JSON.stringify({
        main_module: "worker.mjs",
        compatibility_date: "2026-04-01",
        bindings: [
          {
            name: "ACCOUNT",
            type: "durable_object_namespace",
            class_name: "Account",
          },
          { name: "FCM_ACCOUNT", type: "secret_text", text: fcm },
          { name: "BOOTSTRAP", type: "secret_text", text: bootstrap },
        ],
        ...(previous
          ? {}
          : {
              migrations: {
                new_tag: "tempo-v1",
                new_sqlite_classes: ["Account"],
              },
            }),
      })
    );
    const source = await readFile("dist/worker.mjs", "utf8");
    data.set(
      "worker.mjs",
      new Blob([source], { type: "application/javascript+module" }),
      "worker.mjs"
    );
    await request("", { method: "PUT", body: data });
    const current = await namespace();
    if (!current || (previous && previous !== current))
      throw new Error("Namespace verification failed");
    await request("/subdomain", {
      method: "POST",
      body: JSON.stringify({ enabled: true, previews_enabled: false }),
    });
    return { script, namespace: current };
  }
);
const app = await alchemy("tempo", { stage: "production" });
await deploy("tempo-clock", {});
await app.finalize();
console.log("Verified Tempo Worker and account binding");
