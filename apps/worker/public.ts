import { Schema } from "effect";

import type { Env } from "./index";
import { hintDevices } from "./push";

const id = Schema.String.pipe(Schema.pattern(/^[A-Za-z0-9_-]{1,160}$/));
const proof = Schema.String.pipe(Schema.pattern(/^[0-9a-f]{64}$/));
const ciphertext = Schema.String.pipe(
  Schema.pattern(/^[A-Za-z0-9_-]{38,320000}$/)
);
const small = ciphertext.pipe(Schema.maxLength(512));
const counter = Schema.Number.pipe(Schema.int(), Schema.nonNegative());
const record = Schema.Struct({
  key: proof,
  id,
  parent: Schema.Union(id, Schema.Literal("")),
  kind: Schema.Literal("put", "delete", "dismiss", "session"),
  generation: counter,
  data: ciphertext,
});
const member = Schema.Struct({ id, box: small, name: small });
const slot = Schema.Struct({ lookup: proof, box: small });
const limits = Schema.Struct({ device: id, v: Schema.Literal(2) });
const operation = Schema.Union(
  Schema.Struct({
    ...limits.fields,
    command: Schema.Literal("create"),
    key: proof,
    box: small,
    name: small,
    grant: slot,
  }),
  Schema.Struct({
    ...limits.fields,
    command: Schema.Literal("lookup"),
    lookup: proof,
  }),
  Schema.Struct({
    ...limits.fields,
    command: Schema.Literal("join"),
    lookup: proof,
    key: proof,
    box: small,
    name: small,
  }),
  Schema.Struct({ ...limits.fields, command: Schema.Literal("keys") }),
  Schema.Struct({
    ...limits.fields,
    command: Schema.Literal("invite", "recovery"),
    epoch: counter,
    grant: slot,
  }),
  Schema.Struct({
    ...limits.fields,
    command: Schema.Literal("rename"),
    epoch: counter,
    name: small,
  }),
  Schema.Struct({
    ...limits.fields,
    command: Schema.Literal("revoke"),
    epoch: counter,
    target: id,
    roster: counter,
    cursor: counter,
    members: Schema.Array(member).pipe(Schema.maxItems(10)),
    events: Schema.Array(record).pipe(Schema.maxItems(3000)),
    grant: slot,
  }),
  Schema.Struct({
    ...limits.fields,
    command: Schema.Literal("sync"),
    epoch: counter,
    cursor: counter,
    ack: ciphertext,
    ackId: proof,
    push: Schema.optional(Schema.String.pipe(Schema.maxLength(4096))),
    operations: Schema.Array(record).pipe(Schema.maxItems(32)),
  })
);
type Op = typeof operation.Type;
type Sealed = typeof record.Type;
const json = (data: unknown) =>
  Response.json(data, { headers: { "cache-control": "no-store" } });
const fail = (status: number) => new Response(null, { status });
const random = () =>
  crypto.randomUUID().replaceAll("-", "") +
  crypto.randomUUID().replaceAll("-", "");
async function hash(value: string) {
  const bytes = await crypto.subtle.digest(
    "SHA-256",
    new TextEncoder().encode(value)
  );
  return Array.from(new Uint8Array(bytes), (v) =>
    v.toString(16).padStart(2, "0")
  ).join("");
}
class Rejected extends Error {
  constructor(readonly status: number) {
    super("Request declined");
  }
}
function check(ok: unknown, status = 409): asserts ok {
  if (!ok) throw new Rejected(status);
}
function consume(sql: SqlStorage, key: string, period: number, cap: number) {
  const now = Date.now();
  sql.exec("DELETE FROM budget WHERE until<=?", now);
  const used = sql
    .exec(
      "INSERT INTO budget VALUES(?,?,1) ON CONFLICT(k) DO UPDATE SET hits=hits+1 RETURNING hits",
      key,
      now + period
    )
    .one().hits;
  return Number(used) <= cap;
}
export function createTables(sql: SqlStorage) {
  sql.exec(`CREATE TABLE IF NOT EXISTS budget(k TEXT PRIMARY KEY,until INTEGER,hits INTEGER);
 CREATE TABLE IF NOT EXISTS routes(lookup TEXT PRIMARY KEY,room TEXT,until INTEGER,owner TEXT);
 CREATE INDEX IF NOT EXISTS routesRoom ON routes(room);
 CREATE TABLE IF NOT EXISTS grants(lookup TEXT PRIMARY KEY,box TEXT,until INTEGER,owner TEXT);
 CREATE TABLE IF NOT EXISTS members(id TEXT PRIMARY KEY,auth TEXT UNIQUE,pub TEXT,name TEXT,box TEXT,seen INTEGER,revoked INTEGER DEFAULT 0,ack TEXT,ackId TEXT,cursor INTEGER DEFAULT 0,push TEXT);
 CREATE TABLE IF NOT EXISTS room(id INTEGER PRIMARY KEY,epoch INTEGER,roster INTEGER,rev INTEGER);
 CREATE TABLE IF NOT EXISTS records(k TEXT PRIMARY KEY,id TEXT UNIQUE,body TEXT,rev INTEGER);
 CREATE TABLE IF NOT EXISTS recent(id TEXT PRIMARY KEY,rev INTEGER);`);
}
// Only callable by the Worker on its private namespace binding.
export function directory(
  sql: SqlStorage,
  ip: string,
  action: string,
  lookup: string
) {
  const create = action === "create";
  if (
    !consume(sql, create ? "create" : "lookup", 3600000, create ? 100 : 3000) ||
    !consume(sql, (create ? "c" : "l") + ip, 3600000, create ? 5 : 80)
  )
    return "limited";
  if (create) return "new";
  return String(
    sql
      .exec(
        "SELECT room FROM routes WHERE lookup=? AND until>?",
        lookup,
        Date.now()
      )
      .toArray()[0]?.room ?? ""
  );
}
export function routeGrant(
  sql: SqlStorage,
  room: string,
  lookup: string,
  owner: string
) {
  const now = Date.now();
  sql.exec(
    "DELETE FROM routes WHERE until<=? OR (room=? AND owner=?)",
    now,
    room,
    owner
  );
  sql.exec(
    "INSERT INTO routes VALUES(?,?,?,?)",
    lookup,
    room,
    owner === "recovery" ? Number.MAX_SAFE_INTEGER : now + 300000,
    owner
  );
}
function roomFor(env: Env, group: string) {
  if (!/^[a-f0-9]{64}$/.test(group)) return;
  try {
    env.ACCOUNT.idFromString(group);
  } catch {
    return;
  }
  return env.ACCOUNT.getByName("v2-" + group);
}
export async function route(req: Request, env: Env) {
  const directoryStub = env.ACCOUNT.getByName("v2-directory");
  let group = req.headers.get("X-Tempo-Group") ?? "";
  if (
    req.method === "GET" &&
    req.headers.get("Upgrade")?.toLowerCase() === "websocket"
  ) {
    return roomFor(env, group)?.fetch(req) ?? fail(401);
  }
  if (req.method !== "POST") return fail(405);
  const length = Number(req.headers.get("content-length"));
  if (!length || length > 4000000 || req.headers.get("content-encoding"))
    return fail(413);
  let op: Op;
  try {
    op = Schema.decodeUnknownSync(operation)(await req.json());
  } catch {
    return fail(400);
  }
  if (
    op.command === "create" ||
    op.command === "lookup" ||
    op.command === "join"
  ) {
    const ip = await hash(req.headers.get("cf-connecting-ip") ?? "local");
    const resolved = await directoryStub.directory(
      ip,
      op.command,
      op.command === "create" ? "" : op.lookup
    );
    if (resolved === "limited") return fail(429);
    group =
      resolved === "new" ? env.ACCOUNT.newUniqueId().toString() : resolved;
  }
  const instance = roomFor(env, group);
  if (!instance) return fail(401);
  const response = await instance.fetch("https://private/v2", {
    method: "POST",
    headers: {
      authorization: req.headers.get("authorization") ?? "",
      "X-Tempo-Group": group,
    },
    body: JSON.stringify(op),
  });
  if (response.ok && "grant" in op) {
    await directoryStub.routeGrant(
      group,
      op.grant.lookup,
      op.command === "invite" ? "d-" + op.device : "recovery"
    );
  }
  return response;
}

export class Room {
  private sql: SqlStorage;
  constructor(
    private ctx: DurableObjectState,
    private env: Env
  ) {
    this.sql = ctx.storage.sql;
  }
  private broadcast(except: string, push: boolean) {
    for (const ws of this.ctx.getWebSockets()) {
      if (ws.deserializeAttachment() !== except && ws.readyState === 1)
        ws.send("refresh");
    }
    if (push && this.env.FCM_ACCOUNT && consume(this.sql, "push", 60000, 20)) {
      const tokens = this.sql
        .exec(
          "SELECT push FROM members WHERE revoked=0 AND push IS NOT NULL AND id<>?",
          except
        )
        .toArray()
        .map((row) => String(row.push));
      if (tokens.length)
        this.ctx.waitUntil(
          hintDevices(this.env.FCM_ACCOUNT, tokens).catch(() =>
            console.warn("FCM hint unavailable")
          )
        );
    }
  }
  async handle(req: Request) {
    const auth = await hash(req.headers.get("authorization") ?? "");
    const group = req.headers.get("X-Tempo-Group");
    if (req.method === "GET") {
      const device = this.sql
        .exec("SELECT id FROM members WHERE auth=? AND revoked=0", auth)
        .toArray()[0];
      if (!device) return fail(401);
      const tag = String(device.id);
      if (this.ctx.getWebSockets(tag).length >= 6) return fail(429);
      const [client, server] = Object.values(new WebSocketPair());
      this.ctx.acceptWebSocket(server, [tag]);
      server.serializeAttachment(tag);
      return new Response(null, { status: 101, webSocket: client });
    }
    const op = await req.json<Op>();
    const token = random();
    const credential = await hash("Bearer " + token);
    if (!consume(this.sql, "requests", 60000, 600)) return fail(429);
    try {
      const result = this.ctx.storage.transactionSync(() =>
        this.apply(op, auth, credential)
      );
      if (op.command === "revoke")
        for (const ws of this.ctx.getWebSockets(op.target))
          ws.close(4001, "Revoked");
      if (result.changed) this.broadcast(op.device, !!result.push);
      if (op.command === "join" || op.command === "create")
        return json({ group, token });
      return json(result.data);
    } catch (e) {
      if (e instanceof Rejected) return fail(e.status);
      throw e;
    }
  }
  private addGrant(grant: typeof slot.Type, owner: string) {
    this.sql.exec(
      "DELETE FROM grants WHERE owner=? OR until<=?",
      owner,
      Date.now()
    );
    this.sql.exec(
      "INSERT INTO grants VALUES(?,?,?,?)",
      grant.lookup,
      grant.box,
      owner === "recovery" ? Number.MAX_SAFE_INTEGER : Date.now() + 300000,
      owner
    );
  }
  private apply(
    op: Op,
    auth: string,
    credential: string
  ): { data?: unknown; changed?: boolean; push?: boolean } {
    const sql = this.sql;
    const now = Date.now();
    if (op.command === "lookup") {
      const row = sql
        .exec(
          "SELECT box FROM grants WHERE lookup=? AND until>?",
          op.lookup,
          now
        )
        .toArray()[0];
      check(row, 401);
      return { data: row };
    }
    if (op.command === "create" || op.command === "join") {
      if (op.command === "create") {
        check(!sql.exec("SELECT id FROM room").toArray().length);
        sql.exec("INSERT INTO room VALUES(1,1,0,0)");
        this.addGrant(op.grant, "recovery");
      } else {
        const row = sql
          .exec(
            "SELECT owner FROM grants WHERE lookup=? AND until>?",
            op.lookup,
            now
          )
          .toArray()[0];
        check(row, 401);
        if (row.owner !== "recovery")
          sql.exec("DELETE FROM grants WHERE lookup=?", op.lookup);
      }
      check(
        Number(
          sql.exec("SELECT count(*) AS n FROM members WHERE revoked=0").one().n
        ) < 10,
        429
      );
      check(
        !sql.exec("SELECT id FROM members WHERE id=?", op.device).toArray()
          .length
      );
      sql.exec(
        "INSERT INTO members(id,auth,pub,box,name,seen) VALUES(?,?,?,?,?,?)",
        op.device,
        credential,
        op.key,
        op.box,
        op.name,
        now
      );
      sql.exec("UPDATE room SET roster=roster+1");
      return { changed: true };
    }
    const device = sql
      .exec(
        "SELECT box,ackId FROM members WHERE id=? AND auth=? AND revoked=0",
        op.device,
        auth
      )
      .toArray()[0];
    check(device, 401);
    const { epoch, roster, rev } = sql
      .exec("SELECT epoch,roster,rev FROM room")
      .one();
    if (op.command === "keys")
      return { data: { epoch, roster, box: device.box } };
    check(epoch === op.epoch);
    switch (op.command) {
      case "invite":
      case "recovery": {
        this.addGrant(
          op.grant,
          op.command === "invite" ? "d-" + op.device : "recovery"
        );
        return { data: {} };
      }
      case "rename": {
        sql.exec("UPDATE members SET name=? WHERE id=?", op.name, op.device);
        sql.exec("UPDATE room SET roster=roster+1");
        return { data: {}, changed: true };
      }
      case "revoke": {
        check(
          op.cursor === rev && op.roster === roster && op.target !== op.device
        );
        check(
          sql
            .exec("SELECT id FROM members WHERE id=? AND revoked=0", op.target)
            .toArray().length
        );
        const changes = new Map(op.events.map((e) => [e.id, e]));
        const members = new Map(op.members.map((m) => [m.id, m]));
        sql.exec(
          "UPDATE members SET revoked=?,auth=NULL,push=NULL,box=NULL,ack=NULL,name=NULL WHERE id=?",
          now,
          op.target
        );
        for (const row of sql
          .exec("SELECT id FROM members WHERE revoked=0")
          .toArray()) {
          const m = members.get(String(row.id));
          check(m);
          sql.exec(
            "UPDATE members SET box=?,name=?,ack=NULL,ackId=NULL WHERE id=?",
            m.box,
            m.name,
            m.id
          );
        }
        for (const row of sql.exec("SELECT id,body FROM records").toArray()) {
          const e = changes.get(String(row.id));
          check(e);
          const original = JSON.parse(String(row.body)) as Sealed;
          sql.exec(
            "UPDATE records SET body=? WHERE id=?",
            JSON.stringify({ ...original, data: e.data }),
            e.id
          );
        }
        sql.exec("DELETE FROM grants");
        this.addGrant(op.grant, "recovery");
        sql.exec("UPDATE room SET epoch=epoch+1,roster=roster+1");
        sql.exec(
          "DELETE FROM members WHERE revoked>0 AND id NOT IN (SELECT id FROM members WHERE revoked>0 ORDER BY revoked DESC LIMIT 32)"
        );
        this.quota();
        return { data: {}, changed: true, push: true };
      }
      case "sync":
        return this.sync(
          op,
          Number(rev),
          Number(roster),
          device.ackId !== op.ackId
        );
    }
  }
  private quota() {
    const usage = this.sql
      .exec("SELECT count(*) AS n, sum(length(body)) AS size FROM records")
      .one();
    check(Number(usage.n) <= 3000 && Number(usage.size) <= 1800000, 413);
  }
  private sync(
    op: Extract<Op, { command: "sync" }>,
    start: number,
    roster: number,
    ackChanged: boolean
  ) {
    const sql = this.sql;
    let rev = start,
      conflicts = 0;
    const acked: string[] = [];
    for (const e of op.operations) {
      acked.push(e.id);
      if (sql.exec("SELECT 1 FROM recent WHERE id=?", e.id).toArray().length)
        continue;
      const row = sql
        .exec("SELECT body FROM records WHERE k=?", e.key)
        .toArray()[0];
      const prev = row ? (JSON.parse(String(row.body)) as Sealed) : undefined;
      if (prev?.id === e.id) continue;
      if (
        prev?.kind === "delete" ||
        (prev?.kind === "dismiss" && e.kind !== "delete") ||
        (e.kind === "delete" && !prev) ||
        ((prev?.id ?? "") !== e.parent &&
          e.kind !== "delete" &&
          e.kind !== "dismiss") ||
        (prev?.kind === "session" &&
          e.kind === "session" &&
          e.generation < prev.generation) ||
        sql.exec("SELECT 1 FROM records WHERE id=?", e.id).toArray().length
      ) {
        conflicts++;
        continue;
      }
      rev++;
      sql.exec(
        "INSERT OR REPLACE INTO records VALUES(?,?,?,?)",
        e.key,
        e.id,
        JSON.stringify(e),
        rev
      );
      sql.exec("INSERT INTO recent VALUES(?,?)", e.id, rev);
    }
    if (start !== rev) {
      this.quota();
      sql.exec("UPDATE room SET rev=?", rev);
      sql.exec("DELETE FROM recent WHERE rev<=?", rev - 1024);
    }
    sql.exec(
      "UPDATE members SET ack=?,ackId=?,cursor=?,seen=?,push=coalesce(?,push) WHERE id=?",
      op.ack,
      op.ackId,
      Math.min(op.cursor, rev),
      Date.now(),
      op.push || null,
      op.device
    );
    const full =
      op.cursor === 0 ||
      op.cursor > rev ||
      op.cursor < rev - 1024 ||
      conflicts > 0 ||
      op.operations.length > 0;
    const events =
      !full && op.cursor === rev
        ? []
        : sql
            .exec(
              "SELECT body FROM records WHERE rev>? ORDER BY rev",
              full ? 0 : op.cursor
            )
            .toArray()
            .map((row) => JSON.parse(String(row.body)));
    const devices = sql
      .exec("SELECT id,name,pub,ack,seen,revoked,cursor FROM members")
      .toArray();
    return {
      data: {
        rev,
        roster,
        full,
        events,
        acked,
        devices,
        conflicts,
        server: Date.now(),
      },
      changed: start !== rev || ackChanged,
      push: start !== rev,
    };
  }
}
