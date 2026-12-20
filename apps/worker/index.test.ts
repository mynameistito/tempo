import { SELF } from "cloudflare:test";
import { expect, it } from "vitest";
const origin = "https://tempo.test";
const send = (
  device: string,
  command: string,
  token = "",
  input = "",
  extra: Record<string, unknown> = {}
) =>
  SELF.fetch(origin + "/v1", {
    method: "POST",
    headers: { authorization: "Bearer " + token },
    body: JSON.stringify({
      v: 1,
      device,
      command,
      input,
      name: device,
      cursor: 0,
      operations: [],
      ack: {},
      ...extra,
    }),
  });
async function read(response: Response) {
  expect(response.status).toBe(200);
  return response.json<{
    token: string;
    code: string;
    events: unknown[];
    acked: string[];
    rev: number;
    full: boolean;
    conflicts: number;
    devices: { id: string; ack: Record<string, number> }[];
  }>();
}
it("pairs once, orders offline changes, confirms only the scheduled revision and revokes active devices", async () => {
  expect(await (await SELF.fetch(origin + "/health")).json()).toEqual({
    protocol: 1,
    schema: 1,
  });
  const first = await read(
    await send("desktop", "join", "", "test-only-initial-code")
  );
  expect(
    (await send("other", "join", "", "test-only-initial-code")).status
  ).toBe(403);
  const invite = await read(await send("desktop", "invite", first.token));
  const phone = await read(await send("phone", "join", "", invite.code));
  expect((await send("other", "join", "", invite.code)).status).toBe(403);
  const ws = (
    await SELF.fetch(origin + "/live", {
      headers: { upgrade: "websocket", authorization: "Bearer " + phone.token },
    })
  ).webSocket!;
  ws.accept();
  const hint = new Promise((resolve) =>
    ws.addEventListener("message", (e) => resolve(e.data), { once: true })
  );
  const alarm = {
    key: "wake",
    id: "one",
    parent: "",
    value: {
      label: "Wake",
      sound: {
        name: "Dawn",
        vibrate: true,
        ramp: true,
        silence: 10,
        snooze: 5,
        limit: 3,
      },
      targets: ["phone"],
      item: {
        Alarm: {
          minute: 420,
          days: 31,
          date: null,
          zone: "Pacific/Auckland",
          enabled: true,
          after: 0,
        },
      },
    },
  };
  const push = (operations: unknown[], cursor = 0) =>
    send("desktop", "sync", first.token, "", { operations, cursor }).then(read);
  const initial = await push([alarm]);
  expect(initial.rev).toBe(1);
  expect(initial.devices.find((d) => d.id === "phone")?.ack).toEqual({});
  expect(await hint).toBe("refresh");
  expect((await push([alarm])).rev).toBe(1);
  expect((await read(await send("phone", "sync", phone.token))).events).toEqual(
    [alarm]
  );
  await send("phone", "sync", phone.token, "", {
    cursor: 1,
    ack: { one: 123 },
  });
  expect(
    (await push([], 1)).devices.find((d) => d.id === "phone")?.ack.one
  ).toBe(123);
  const edits = await Promise.all(
    ["two", "three"].map((id) => push([{ ...alarm, id, parent: "one" }], 1))
  );
  expect(edits.map((r) => r.conflicts).sort()).toEqual([0, 1]);
  const tombstone = { key: "wake", id: "removed", parent: "one", value: null };
  expect((await push([tombstone], 1)).rev).toBe(3);
  expect(
    (await push([{ ...alarm, id: "stale", parent: "one" }])).events
  ).toEqual([tombstone]);
  expect((await push([], 3)).events).toEqual([]);
  expect((await push([], 999)).full).toBe(true);
  const close = new Promise((resolve) =>
    ws.addEventListener("close", () => {
      ws.close();
      resolve(true);
    })
  );
  await send("desktop", "revoke", first.token, "phone");
  expect(await close).toBe(true);
  expect((await send("phone", "sync", phone.token)).status).toBe(401);
  expect(
    (await send("desktop", "sync", first.token, "", { v: 2 })).status
  ).toBe(400);
  for (let i = 0; i < 12; i++) await send("bad", "join", "", "wrong");
  expect((await send("bad", "join", "", "wrong")).status).toBe(429);
}, 30000);

it("v2 isolates groups and requires a valid invitation and device credential", async () => {
  const post = (command: string, fields = {}, group = "", token = "") =>
    SELF.fetch(origin + "/v2", {
      method: "POST",
      headers: {
        "X-Tempo-Group": group,
        authorization: "Bearer " + token,
      },
      body: JSON.stringify({ v: 2, device: "test", command, ...fields }),
    });
  expect((await post("bootstrap")).status).toBe(400);
  expect((await post("keys")).status).toBe(401);
  const box = "Z".repeat(64);
  const make = async (n: string) => {
    const response = await post("create", {
      key: "d".repeat(64),
      box,
      name: box,
      grant: { lookup: n.repeat(64), box },
    });
    expect(response.status).toBe(200);
    return response.json<{ group: string; token: string }>();
  };
  const first = await make("a");
  const second = await make("b");
  expect(first.group).not.toBe(second.group);
  expect((await post("keys", {}, second.group, first.token)).status).toBe(401);
  expect((await post("keys", {}, first.group, first.token)).status).toBe(200);
  const lookup = "c".repeat(64);
  expect((await post("lookup", { lookup })).status).toBe(401);
  expect(
    (
      await post(
        "invite",
        { epoch: 1, grant: { lookup, box } },
        first.group,
        first.token
      )
    ).status
  ).toBe(200);
  const join = (device: string) =>
    post("join", { device, lookup, key: "e".repeat(64), box, name: box });
  const replies = await Promise.all([join("desktop"), join("phone")]);
  expect(replies.map((r) => r.status).sort()).toEqual([200, 401]);
  expect((await post("lookup", { lookup })).status).toBe(401);
}, 30000);
