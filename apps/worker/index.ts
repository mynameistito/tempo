import { DurableObject } from "cloudflare:workers";
import { Effect, Schema } from "effect";

import { Room, createTables, directory, routeGrant, route } from "./public";
import { hintDevices } from "./push";
export interface Env {
  ACCOUNT: DurableObjectNamespace<Account>;
  BOOTSTRAP: string;
  FCM_ACCOUNT?: string;
}
const identifier = Schema.String.pipe(Schema.pattern(/^[a-zA-Z0-9_-]{1,160}$/));
const integer = Schema.Number.pipe(Schema.int());
const sound = Schema.Struct({
  name: Schema.String,
  vibrate: Schema.Boolean,
  ramp: Schema.Boolean,
  snooze: integer,
  limit: integer,
  silence: integer,
});
const targets = Schema.Array(identifier);
const moment = Schema.Struct({
  utc: integer,
  tick: integer,
  boot: Schema.String,
  device: identifier,
});
const item = Schema.Union(
  Schema.Struct({
    Alarm: Schema.Struct({
      minute: integer,
      days: integer,
      date: Schema.NullOr(Schema.String),
      zone: Schema.String,
      enabled: Schema.Boolean,
      after: integer,
    }),
  }),
  Schema.Struct({
    Session: Schema.Struct({
      phase: Schema.Union(
        Schema.Literal("Idle", "Paused", "Finished"),
        Schema.Struct({ Running: moment })
      ),
      elapsed: integer,
      generation: integer,
      duration: Schema.NullOr(integer),
      laps: Schema.Array(integer),
    }),
  }),
  Schema.Struct({
    Preferences: Schema.Struct({
      seconds: Schema.Boolean,
      twelve: Schema.Boolean,
      zones: Schema.Array(Schema.String),
      sound,
      all: Schema.Boolean,
      presets: Schema.Array(integer),
      targets,
      zone: Schema.String,
      overtime: Schema.Boolean,
      theme: Schema.optional(Schema.Literal(0, 1, 2)),
      accent: Schema.optional(Schema.Literal(0, 1, 2, 3)),
      analogue: Schema.optional(Schema.Boolean),
      recent: Schema.optional(Schema.Array(integer)),
      timer_sound: Schema.optional(sound),
    }),
  }),
  Schema.Struct({
    Action: Schema.Struct({
      occurrence: identifier,
      until: Schema.NullOr(integer),
      count: integer,
    }),
  })
);
const operation = Schema.Struct({
  key: identifier,
  id: identifier,
  parent: Schema.Union(identifier, Schema.Literal("")),
  value: Schema.NullOr(
    Schema.Struct({ label: Schema.String, sound, targets, item })
  ),
});
type Op = typeof operation.Type;
const request = Schema.Struct({
  v: Schema.Literal(1),
  push: Schema.optional(Schema.String.pipe(Schema.maxLength(4096))),
  device: identifier,
  command: Schema.Literal(
    "join",
    "sync",
    "invite",
    "revoke",
    "rename",
    "rotate"
  ),
  input: Schema.String,
  name: Schema.String,
  cursor: integer,
  operations: Schema.Array(operation).pipe(Schema.maxItems(32)),
  ack: Schema.Record({ key: identifier, value: integer }),
});
type Body = typeof request.Type;
const fail = (status: number) => new Response(null, { status });
const ok = (value: unknown) =>
  Response.json(value, { headers: { "cache-control": "no-store" } });
async function digest(s: string) {
  const bytes = await crypto.subtle.digest(
    "SHA-256",
    new TextEncoder().encode(s)
  );
  return Array.from(new Uint8Array(bytes), (v) =>
    v.toString(16).padStart(2, "0")
  ).join("");
}
const secret = () => crypto.randomUUID() + crypto.randomUUID();
export class Account extends DurableObject<Env> {
  private sql = this.ctx.storage.sql;
  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    createTables(ctx.storage.sql);
    this.sql
      .exec(`CREATE TABLE IF NOT EXISTS devices(id TEXT PRIMARY KEY,name TEXT,token TEXT UNIQUE,seen INTEGER,revoked INTEGER DEFAULT 0,ack TEXT DEFAULT '{}',cursor INTEGER DEFAULT 0);
 CREATE TABLE IF NOT EXISTS invites(hash TEXT PRIMARY KEY,expires INTEGER,creator TEXT);
 CREATE TABLE IF NOT EXISTS limits(id INTEGER PRIMARY KEY,slot INTEGER,hits INTEGER);
 CREATE TABLE IF NOT EXISTS current(key TEXT PRIMARY KEY,id TEXT UNIQUE,body TEXT,rev INTEGER);
 CREATE TABLE IF NOT EXISTS changes(rev INTEGER PRIMARY KEY AUTOINCREMENT,id TEXT UNIQUE,key TEXT);
 CREATE TABLE IF NOT EXISTS bootstrap(hash TEXT PRIMARY KEY);
 CREATE TABLE IF NOT EXISTS push(id TEXT PRIMARY KEY,token TEXT);
 CREATE TABLE IF NOT EXISTS migrations(version INTEGER PRIMARY KEY); INSERT OR IGNORE INTO migrations VALUES(1);`);
  }
  directory(ip: string, action: string, lookup: string) {
    return directory(this.sql, ip, action, lookup);
  }
  routeGrant(group: string, lookup: string, owner: string) {
    return routeGrant(this.sql, group, lookup, owner);
  }
  private broadcast(except: string) {
    for (const ws of this.ctx.getWebSockets()) {
      if (ws.deserializeAttachment() !== except && ws.readyState === 1)
        ws.send("refresh");
    }
  }
  private join(
    b: Body,
    hash: string,
    admin: string,
    token: string,
    credential: string
  ) {
    const now = Date.now();
    const slot = Math.floor(now / 60000);
    const { hits } = this.sql
      .exec(
        "INSERT INTO limits VALUES(1,?,1) ON CONFLICT(id) DO UPDATE SET hits=CASE WHEN slot=? THEN hits+1 ELSE 1 END,slot=? RETURNING hits",
        slot,
        slot,
        slot
      )
      .one();
    if (Number(hits) > 12) return fail(429);
    const bootstrap =
      hash === admin &&
      this.env.BOOTSTRAP.length >= 20 &&
      !this.sql.exec("SELECT 1 FROM bootstrap WHERE hash=?", hash).toArray()
        .length;
    if (
      !bootstrap &&
      !this.sql
        .exec(
          "DELETE FROM invites WHERE hash=? AND expires>? RETURNING hash",
          hash,
          now
        )
        .toArray().length
    )
      return fail(403);
    if (
      this.sql.exec("SELECT 1 FROM devices WHERE id=?", b.device).toArray()
        .length
    )
      return fail(409);
    if (bootstrap) this.sql.exec("INSERT INTO bootstrap VALUES(?)", hash);
    this.sql.exec(
      "INSERT INTO devices(id,name,token,seen) VALUES(?,?,?,?)",
      b.device,
      b.name.slice(0, 64),
      credential,
      now
    );
    return ok({ token });
  }
  private sync(b: Body, oldAck: string) {
    const acked: string[] = [];
    const touched = new Set<string>();
    let conflicts = 0;
    const last = () =>
      Number(
        this.sql.exec("SELECT coalesce(max(rev),0) AS rev FROM changes").one()
          .rev
      );
    const start = last();
    for (const op of b.operations) {
      acked.push(op.id);
      touched.add(op.key);
      const previous = this.sql
        .exec("SELECT body FROM current WHERE key=?", op.key)
        .toArray()[0];
      const prev: Op | undefined = previous
        ? JSON.parse(String(previous.body))
        : undefined;
      if (
        prev?.id === op.id ||
        this.sql.exec("SELECT 1 FROM changes WHERE id=?", op.id).toArray()
          .length
      )
        continue;
      const before = prev?.value?.item;
      const after = op.value?.item;
      const dismiss =
        before &&
        after &&
        "Action" in before &&
        "Action" in after &&
        before.Action.occurrence === after.Action.occurrence &&
        after.Action.until === null;
      if (
        prev?.value === null ||
        ((prev?.id ?? "") !== op.parent && op.value !== null && !dismiss) ||
        (!prev && op.value === null) ||
        (before &&
          after &&
          "Session" in before &&
          "Session" in after &&
          after.Session.generation < before.Session.generation)
      ) {
        conflicts++;
        continue;
      }
      const rev = this.sql
        .exec(
          "INSERT INTO changes(id,key) VALUES(?,?) RETURNING rev",
          op.id,
          op.key
        )
        .one().rev;
      this.sql.exec(
        "INSERT OR REPLACE INTO current VALUES(?,?,?,?)",
        op.key,
        op.id,
        JSON.stringify(op),
        rev
      );
    }
    const rev = last();
    const full =
      b.cursor === 0 ||
      b.cursor > rev ||
      b.cursor < rev - 1024 ||
      conflicts > 0;
    if (rev !== start)
      this.sql.exec("DELETE FROM changes WHERE rev<=?", rev - 1024);
    if (b.push)
      this.sql.exec(
        "INSERT OR REPLACE INTO push VALUES(?,?)",
        b.device,
        b.push
      );
    const ack = JSON.stringify(b.ack);
    this.sql.exec(
      "UPDATE devices SET cursor=?,seen=?,ack=? WHERE id=?",
      Math.min(b.cursor, rev),
      Date.now(),
      ack,
      b.device
    );
    const devices = this.sql
      .exec("SELECT id,name,seen,revoked,ack,cursor FROM devices")
      .toArray()
      .map((d) => ({ ...d, ack: JSON.parse(String(d.ack)) }));
    const events = this.sql
      .exec(
        "SELECT body,key FROM current WHERE rev>? ORDER BY rev",
        full ? 0 : b.cursor
      )
      .toArray()
      .map((x) => {
        touched.delete(String(x.key));
        return JSON.parse(String(x.body));
      });
    for (const key of touched) {
      const e = this.sql
        .exec("SELECT body FROM current WHERE key=?", key)
        .toArray()[0];
      if (e) events.push(JSON.parse(String(e.body)));
    }
    return {
      response: ok({
        events,
        acked,
        devices,
        rev,
        full,
        conflicts,
        server: Date.now(),
      }),
      mutated: rev !== start,
      changed: rev !== start || oldAck !== ack,
    };
  }
  override async fetch(req: Request): Promise<Response> {
    if (new URL(req.url).pathname === "/v2")
      return new Room(this.ctx, this.env).handle(req);
    if (req.method === "GET" && new URL(req.url).pathname === "/health") {
      const row = this.sql
        .exec("SELECT max(version) AS version FROM migrations")
        .one();
      return ok({ protocol: 1, schema: row.version });
    }
    const auth = await digest(
      (req.headers.get("authorization") ?? "").replace(/^Bearer /, "")
    );
    const token = secret();
    const credential = await digest(token);
    const path = new URL(req.url).pathname;
    if (
      path === "/live" &&
      req.headers.get("Upgrade")?.toLowerCase() === "websocket"
    ) {
      const d = this.sql
        .exec("SELECT id FROM devices WHERE token=? AND revoked=0", auth)
        .toArray()[0];
      if (!d) return fail(401);
      const [client, server] = Object.values(new WebSocketPair());
      this.ctx.acceptWebSocket(server, [String(d.id)]);
      server.serializeAttachment(d.id);
      return new Response(null, { status: 101, webSocket: client });
    }
    if (path !== "/v1" || req.method !== "POST") return fail(404);
    if (Number(req.headers.get("content-length")) > 262144) return fail(413);
    const parsed = await Effect.runPromise(
      Effect.either(
        Effect.flatMap(
          Effect.tryPromise(() => req.json()),
          Schema.decodeUnknown(request)
        )
      )
    );
    if (parsed._tag === "Left") return fail(400);
    const b = parsed.right;
    if (b.command === "join") {
      const [hash, admin] = await Promise.all([
        digest(b.input),
        digest(this.env.BOOTSTRAP),
      ]);
      const result = this.ctx.storage.transactionSync(() =>
        this.join(b, hash, admin, token, credential)
      );
      if (result.ok) this.broadcast(b.device);
      return result;
    }
    const code = crypto.randomUUID().replaceAll("-", "").slice(0, 12);
    const invitation = await digest(code);
    const d = this.sql
      .exec(
        "SELECT ack FROM devices WHERE id=? AND token=? AND revoked=0",
        b.device,
        auth
      )
      .toArray()[0];
    if (!d) return fail(401);
    switch (b.command) {
      case "invite":
        this.sql.exec(
          "DELETE FROM invites WHERE expires<=? OR creator=?",
          Date.now(),
          b.device
        );
        this.sql.exec(
          "INSERT INTO invites VALUES(?,?,?)",
          invitation,
          Date.now() + 300000,
          b.device
        );
        return ok({ code });
      case "revoke":
        this.sql.exec(
          "UPDATE devices SET revoked=?,token=NULL,ack='{}' WHERE id=?",
          Date.now(),
          b.input
        );
        this.sql.exec("DELETE FROM invites WHERE creator=?", b.input);
        this.sql.exec("DELETE FROM push WHERE id=?", b.input);
        for (const ws of this.ctx.getWebSockets(b.input))
          ws.close(4001, "Revoked");
        break;
      case "rename":
        this.sql.exec(
          "UPDATE devices SET name=? WHERE id=?",
          b.input.slice(0, 64),
          b.device
        );
        break;
      case "rotate":
        this.sql.exec(
          "UPDATE devices SET token=? WHERE id=?",
          credential,
          b.device
        );
        return ok({ token });
      case "sync": {
        const result = this.ctx.storage.transactionSync(() =>
          this.sync(b, String(d.ack))
        );
        if (result.changed) this.broadcast(b.device);
        if (result.mutated && this.env.FCM_ACCOUNT) {
          const targets = this.sql
            .exec(
              "SELECT push.token AS token FROM push JOIN devices ON devices.id=push.id WHERE devices.revoked=0 AND devices.id<>?",
              b.device
            )
            .toArray()
            .map((d) => String(d.token));
          if (targets.length)
            this.ctx.waitUntil(
              hintDevices(this.env.FCM_ACCOUNT, targets).catch(() =>
                console.warn("FCM hint unavailable")
              )
            );
        }
        return result.response;
      }
    }
    this.broadcast(b.device);
    return ok({});
  }
  override webSocketMessage(ws: WebSocket) {
    ws.close(1003, "Use HTTPS for operations");
  }
  override webSocketClose(ws: WebSocket, code: number) {
    if (ws.readyState === 1) ws.close(code);
  }
}
export default {
  fetch(req: Request, env: Env) {
    if (new URL(req.url).pathname === "/v2") return route(req, env);
    return env.ACCOUNT.getByName("personal").fetch(req);
  },
} satisfies ExportedHandler<Env>;
