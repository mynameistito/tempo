import { runInDurableObject } from "cloudflare:test";
import { env } from "cloudflare:workers";
import { expect, it, vi } from "vitest";

import type { Env } from "../index";

it("skips record reads only for current incremental syncs and still updates the device", async () => {
  const stub = (env as Env).ACCOUNT.getByName("sync-test");
  await runInDurableObject(stub, async (account, state) => {
    const box = "Z".repeat(64);
    const post = (command: string, fields: object, token = "") =>
      account.fetch(
        new Request("https://private/v2", {
          method: "POST",
          headers: { authorization: "Bearer " + token },
          body: JSON.stringify({ v: 2, device: "test", command, ...fields }),
        })
      );
    const { token } = await (
      await post("create", {
        key: "d".repeat(64),
        box,
        name: box,
        grant: { lookup: "a".repeat(64), box },
      })
    ).json<{ token: string }>();
    const sync = async (
      cursor: number,
      operations: unknown[] = [],
      ack = box
    ) =>
      (
        await post(
          "sync",
          {
            epoch: 1,
            cursor,
            operations,
            ack,
            ackId: (ack === box ? "b" : "f").repeat(64),
          },
          token
        )
      ).json();
    const first = {
      key: "c".repeat(64),
      id: "one",
      parent: "",
      kind: "put",
      generation: 0,
      data: box,
    };
    const second = { ...first, key: "e".repeat(64), id: "two" };
    expect(await sync(0)).toMatchObject({ full: true, events: [] });
    await sync(0, [first]);
    expect(await sync(1, [second])).toMatchObject({
      full: true,
      events: [first, second],
    });
    expect(await sync(1)).toMatchObject({ full: false, events: [second] });
    expect(await sync(3)).toMatchObject({
      full: true,
      events: [first, second],
    });
    expect(await sync(2, [second])).toMatchObject({
      full: true,
      events: [first, second],
      acked: ["two"],
    });
    expect(await sync(2, [{ ...first, id: "conflict" }])).toMatchObject({
      full: true,
      conflicts: 1,
      events: [first, second],
    });
    const exec = vi.spyOn(state.storage.sql, "exec");
    try {
      const ack = "Y".repeat(64);
      expect(await sync(2, [], ack)).toMatchObject({
        rev: 2,
        full: false,
        events: [],
        devices: [{ id: "test", cursor: 2, ack }],
      });
      expect(exec.mock.calls.map(([query]) => query)).not.toContainEqual(
        expect.stringMatching(/\bfrom\s+records\b/i)
      );
    } finally {
      exec.mockRestore();
    }
  });
});
