// Live ticket events (authenticated WebSocket) and admin Web Push for new tickets.
// Ports: relay 8816 (inspector 9256), fake GitHub 8815, fake push service on a free loopback port.
import test from "node:test";
import assert from "node:assert/strict";
import http from "node:http";
import crypto from "node:crypto";
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import WebSocket from "ws";
import { startRelay } from "./wrangler.mjs";

const require = createRequire(import.meta.url);
const ece = require("http_ece");

const GITHUB_PORT = 8815;
const users = {
  "code-alice": { id: 301, login: "alice", name: "Alice" },
  "code-bob": { id: 302, login: "bob", name: "Bob" },
  "code-root": { id: 303, login: "root", name: "Root" },
  // Listed by login in SUPER_ADMIN_GITHUB_IDS: must not become admin.
  "code-mallory": { id: 304, login: "mallory", name: "Mallory" },
};

const github = http.createServer((req, res) => {
  const url = new URL(req.url, `http://127.0.0.1:${GITHUB_PORT}`);
  if (url.pathname === "/login/oauth/authorize") {
    const back = new URL(url.searchParams.get("redirect_uri"));
    back.searchParams.set("code", url.searchParams.get("login_hint"));
    back.searchParams.set("state", url.searchParams.get("state"));
    res.writeHead(302, { location: back.toString() }).end();
  } else if (url.pathname === "/login/oauth/access_token") {
    let raw = "";
    req.on("data", (c) => (raw += c));
    req.on("end", () => {
      const { code } = JSON.parse(raw);
      res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(users[code] ? { access_token: `tok-${code}` } : { error: "bad" }));
    });
  } else if (url.pathname === "/user") {
    const user = users[(req.headers.authorization || "").replace("Bearer tok-", "")];
    if (!user) return res.writeHead(401).end();
    res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ ...user, avatar_url: null }));
  } else res.writeHead(404).end();
});
await new Promise((resolve) => github.listen(GITHUB_PORT, "127.0.0.1", resolve));

/** Fake push service: answers with the status chosen by the path (/ok, /gone, /broken) and records requests. */
const pushes = [];
const pushService = http.createServer((req, res) => {
  const chunks = [];
  req.on("data", (c) => chunks.push(c));
  req.on("end", () => {
    pushes.push({ path: req.url, headers: req.headers, body: Buffer.concat(chunks) });
    res.writeHead(req.url.startsWith("/gone") ? 410 : req.url.startsWith("/broken") ? 500 : 201).end();
  });
});
await new Promise((resolve) => pushService.listen(0, "127.0.0.1", resolve));
const PUSH_ORIGIN = `http://127.0.0.1:${pushService.address().port}`;

const vapidKeys = crypto.generateKeyPairSync("ec", { namedCurve: "prime256v1" });
const vapidJwk = vapidKeys.privateKey.export({ format: "jwk" });
const VAPID_PUBLIC = Buffer.concat([Buffer.from([4]), Buffer.from(vapidJwk.x, "base64url"), Buffer.from(vapidJwk.y, "base64url")]).toString("base64url");

const relay = await startRelay(8816, 9256, {
  GITHUB_CLIENT_ID: "test-client",
  GITHUB_CLIENT_SECRET: "test-secret",
  ALLOWED_GITHUB_LOGINS: "alice,root,mallory",
  SUPER_ADMIN_GITHUB_IDS: "303, mallory",
  GITHUB_OAUTH_URL: `http://127.0.0.1:${GITHUB_PORT}`,
  GITHUB_API_URL: `http://127.0.0.1:${GITHUB_PORT}`,
  VAPID_PUBLIC_KEY: VAPID_PUBLIC,
  VAPID_PRIVATE_KEY: vapidJwk.d,
  TICKET_PUSH_TEST_ORIGIN: PUSH_ORIGIN,
});
const BASE = relay.base;
const WS_BASE = BASE.replace(/^http/, "ws");
const sockets = new Set();
test.after(() => {
  for (const ws of sockets) ws.terminate();
  relay.stop();
  github.close();
  pushService.close();
});

function sql(command) {
  const out = execFileSync("npx", ["wrangler", "d1", "execute", "claake-ask", "--local", "--persist-to", relay.state, "--json", "--command", command], {
    env: { ...process.env, WRANGLER_SEND_METRICS: "false", CI: "1" },
  });
  return JSON.parse(out)[0].results;
}

async function api(method, path, { token, cookie, origin, data, headers = {} } = {}) {
  const res = await fetch(`${BASE}${path}`, {
    method,
    headers: {
      ...(token ? { authorization: `Bearer ${token}` } : {}),
      ...(cookie ? { cookie } : {}),
      ...(origin ? { origin } : {}),
      ...(data !== undefined ? { "content-type": "application/json" } : {}),
      ...headers,
    },
    body: data === undefined ? undefined : JSON.stringify(data),
  });
  return { status: res.status, body: await res.json().catch(() => null) };
}

async function githubCallback(login, query = "") {
  const start = await fetch(`${BASE}/v1/auth/github/start${query}`, { redirect: "manual" });
  const stateCookie = start.headers.getSetCookie().find((c) => c.startsWith("claake_oauth_state="));
  const authorize = new URL(start.headers.get("location"));
  authorize.searchParams.set("login_hint", `code-${login}`);
  const fromGithub = await fetch(authorize, { redirect: "manual" });
  return fetch(fromGithub.headers.get("location"), { redirect: "manual", headers: { cookie: stateCookie.split(";")[0] } });
}

/** Desktop account: returns the Bearer token. */
async function signIn(login) {
  const nonce = crypto.randomBytes(16).toString("hex");
  const back = new URL((await githubCallback(login, `?client=desktop&port=54321&nonce=${nonce}`)).headers.get("location"));
  const res = await api("POST", "/v1/auth/desktop/token", { data: { code: back.searchParams.get("code"), nonce } });
  assert.equal(res.status, 200);
  return res.body.data;
}

/** Web app (Ask) session: returns the cookie header value. */
async function webSession(login) {
  const callback = await githubCallback(login);
  const session = callback.headers.getSetCookie().find((c) => c.startsWith("claake_session="));
  assert.ok(session, `no session for ${login}`);
  return session.split(";")[0];
}

async function upgradeTicketWithExpiry(token) {
  const res = await api("POST", "/v1/tickets/events/token", { token });
  assert.equal(res.status, 200);
  assert.match(res.body.data.ticket, /^[A-Za-z0-9_-]{43}$/);
  assert.ok(res.body.data.expiresAtMs > Date.now() && res.body.data.expiresAtMs <= Date.now() + 61_000);
  return res.body.data;
}

const upgradeTicket = async (token) => (await upgradeTicketWithExpiry(token)).ticket;

/** Opens a socket; resolves with { ws, frames, closed } once the server says ready, or { status } when the upgrade is refused. */
function openSocket(ticket) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(`${WS_BASE}/v1/tickets/events?ticket=${encodeURIComponent(ticket)}`);
    sockets.add(ws);
    const frames = [];
    const closed = new Promise((done) => ws.on("close", (code) => {
      sockets.delete(ws);
      done(code);
    }));
    ws.on("unexpected-response", (_req, res) => {
      sockets.delete(ws);
      resolve({ status: res.statusCode });
      ws.terminate();
    });
    ws.on("error", (err) => (ws.readyState === WebSocket.CONNECTING ? undefined : reject(err)));
    ws.on("message", (data) => {
      const frame = JSON.parse(data.toString());
      frames.push(frame);
      if (frame.type === "ready") resolve({ ws, frames, closed });
    });
  });
}

async function connect(token) {
  const socket = await openSocket(await upgradeTicket(token));
  assert.ok(socket.ws, `upgrade refused: ${socket.status}`);
  return socket;
}

async function waitFor(socket, predicate, ms = 5000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    const found = socket.frames.find(predicate);
    if (found) return found;
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
  throw new Error(`no matching frame; got ${JSON.stringify(socket.frames)}`);
}

const changed = (id) => (frame) => frame.type === "ticket_changed" && frame.ticketId === id;
const settle = () => new Promise((resolve) => setTimeout(resolve, 400));
let counter = 0;
const device = () => ({ "x-claake-device": `device-${Date.now()}-${counter++}`, "cf-connecting-ip": `10.8.${counter}.${counter}` });
const bug = (description = "Secret: plante au démarrage") => ({ kind: "bug", description, appVersion: "0.6.0", os: "macOS 15", logs: "log line" });

const alice = await signIn("alice");
const bob = await signIn("bob");
const root = await signIn("root");
// Issued now and used by the last test, once its 60 s have really passed.
const stale = await upgradeTicketWithExpiry(alice.token);

test("the upgrade ticket needs a valid desktop Bearer, without cookie or anonymous fallback", async () => {
  assert.equal((await api("POST", "/v1/tickets/events/token")).status, 401);
  assert.equal((await api("POST", "/v1/tickets/events/token", { token: "not-a-token" })).status, 401);
  const cookie = await webSession("root");
  assert.equal((await api("POST", "/v1/tickets/events/token", { cookie })).status, 401);
  assert.equal((await api("POST", "/v1/tickets/events/token", { token: "not-a-token", cookie })).status, 401);
  assert.equal((await api("GET", "/v1/tickets/events/token", { token: alice.token })).status, 404);
});

test("the socket refuses missing, unknown and replayed upgrade tickets, and a Bearer in the URL", async () => {
  for (const ticket of ["", "short", "x".repeat(43), alice.token]) {
    assert.equal((await openSocket(ticket)).status, 401, `ticket ${ticket.slice(0, 8)}`);
  }
  const plain = await fetch(`${BASE}/v1/tickets/events?ticket=${await upgradeTicket(alice.token)}`);
  assert.equal(plain.status, 426, "a plain GET does not consume or open anything");

  const ticket = await upgradeTicket(alice.token);
  const first = await openSocket(ticket);
  assert.ok(first.ws);
  assert.deepEqual(first.frames, [{ type: "ready" }]);
  assert.equal((await openSocket(ticket)).status, 401, "replayed ticket");
  first.ws.close();
});

test("the events route offers no way to publish: client frames and other paths are ignored", async () => {
  for (const [method, path] of [["POST", "/v1/tickets/events"], ["GET", "/v1/tickets/events/publish"], ["POST", "/v1/tickets/events/publish"]]) {
    assert.equal((await api(method, path, { token: root.token })).status, 404, `${method} ${path}`);
  }
  const bobSocket = await connect(bob.token);
  const aliceSocket = await connect(alice.token);
  bobSocket.ws.send(JSON.stringify({ type: "ticket_changed", ticketId: "tkt_forged", updatedAtMs: 1 }));
  bobSocket.ws.send(JSON.stringify({ type: "ping" }));
  await waitFor(bobSocket, (f) => f.type === "pong");
  bobSocket.ws.send('{ "type": "ping" }'); // Not the exact keepalive: answered by the object itself.
  await waitFor(bobSocket, () => bobSocket.frames.filter((f) => f.type === "pong").length === 2);
  await settle();
  assert.equal(aliceSocket.frames.some((f) => f.type === "ticket_changed"), false);
  assert.equal(bobSocket.frames.some((f) => f.type === "ticket_changed"), false);
  bobSocket.ws.close();
  aliceSocket.ws.close();
});

test("changes reach the owner and the admin only, as metadata hints", async () => {
  const [a, b, admin] = await Promise.all([connect(alice.token), connect(bob.token), connect(root.token)]);

  const created = await api("POST", "/v1/tickets", { token: alice.token, data: bug() });
  assert.equal(created.status, 201);
  const id = created.body.data.ticket.id;
  const createdFrame = await waitFor(a, changed(id));
  assert.deepEqual(Object.keys(createdFrame).sort(), ["ticketId", "type", "updatedAtMs"]);
  assert.equal(createdFrame.updatedAtMs, created.body.data.ticket.updatedAtMs);
  await waitFor(admin, changed(id));

  const anonymous = await api("POST", "/v1/tickets", { data: bug(), headers: device() });
  assert.equal(anonymous.status, 201);
  await waitFor(admin, changed(anonymous.body.data.ticket.id));

  // Admin opens it: new -> seen.
  const seenBefore = a.frames.filter(changed(id)).length;
  const detail = await api("GET", `/v1/admin/tickets/${id}`, { token: root.token });
  assert.equal(detail.body.data.ticket.status, "seen");
  await waitFor(a, (f) => changed(id)(f) && a.frames.filter(changed(id)).length > seenBefore);

  // Status change, messaging, then one message each way.
  const patched = await api("PATCH", `/v1/admin/tickets/${id}`, { token: root.token, data: { status: "in_progress", messagingEnabled: true } });
  assert.equal(patched.status, 200);
  await waitFor(a, (f) => changed(id)(f) && f.updatedAtMs === patched.body.data.ticket.updatedAtMs);
  const fromAlice = await api("POST", `/v1/tickets/${id}/messages`, { token: alice.token, data: { text: "Toujours là" } });
  assert.equal(fromAlice.status, 201);
  await waitFor(admin, (f) => changed(id)(f) && f.updatedAtMs === fromAlice.body.data.message.createdAtMs);
  const fromAdmin = await api("POST", `/v1/admin/tickets/${id}/messages`, { token: root.token, data: { text: "Corrigé bientôt" } });
  await waitFor(a, (f) => changed(id)(f) && f.updatedAtMs === fromAdmin.body.data.message.createdAtMs);

  await settle();
  assert.equal(b.frames.some((f) => f.type === "ticket_changed"), false, "bob sees nothing of other tickets");
  assert.equal(a.frames.some(changed(anonymous.body.data.ticket.id)), false, "alice does not see the anonymous ticket");
  const raw = JSON.stringify([...a.frames, ...admin.frames]);
  for (const secret of ["plante", "Toujours", "Corrigé", "log line", "accessKey"]) assert.ok(!raw.includes(secret), secret);

  // Bob's own ticket reaches bob and the admin, not alice.
  const bobTicket = await api("POST", "/v1/tickets", { token: bob.token, data: bug() });
  await waitFor(b, changed(bobTicket.body.data.ticket.id));
  await waitFor(admin, changed(bobTicket.body.data.ticket.id));
  await settle();
  assert.equal(a.frames.some(changed(bobTicket.body.data.ticket.id)), false);
  for (const s of [a, b, admin]) s.ws.close();
});

test("logout closes the sockets of that token; signing in again reconnects", async () => {
  const laptop = await signIn("alice");
  const other = await connect(alice.token);
  const doomed = await connect(laptop.token);
  assert.equal((await api("POST", "/v1/auth/desktop/logout", { token: laptop.token })).status, 200);
  assert.equal(await doomed.closed, 4001);
  assert.equal((await api("POST", "/v1/tickets/events/token", { token: laptop.token })).status, 401);

  // The other device of the same account keeps receiving, and a fresh sign-in reconnects.
  const again = await signIn("alice");
  const fresh = await connect(again.token);
  const created = await api("POST", "/v1/tickets", { token: again.token, data: bug() });
  await waitFor(fresh, changed(created.body.data.ticket.id));
  await waitFor(other, changed(created.body.data.ticket.id));
  fresh.ws.close();
  other.ws.close();
});

/* ── Admin push ── */

function browserSubscription(path) {
  const ua = crypto.createECDH("prime256v1");
  ua.generateKeys();
  const auth = crypto.randomBytes(16);
  return {
    ua, auth,
    json: { endpoint: `${PUSH_ORIGIN}${path}`, keys: { p256dh: ua.getPublicKey().toString("base64url"), auth: auth.toString("base64url") } },
  };
}

test("push setup is admin only, checked by numeric id, with same-origin cookie writes and allowed endpoints", async () => {
  const path = "/v1/admin/tickets/push";
  const sub = browserSubscription("/ok-setup").json;
  assert.equal((await api("GET", path)).status, 401);
  const aliceCookie = await webSession("alice");
  assert.equal((await api("GET", path, { cookie: aliceCookie })).status, 403);
  assert.equal((await api("POST", path, { cookie: aliceCookie, origin: BASE, data: { subscription: sub } })).status, 403);
  const mallory = await signIn("mallory");
  assert.equal(mallory.user.isAdmin, false, "a login in the admin list is not an admin");
  assert.equal((await api("GET", path, { token: mallory.token })).status, 403);
  assert.equal((await api("GET", path, { cookie: await webSession("mallory") })).status, 403);
  assert.equal((await api("POST", path, { token: alice.token, data: { subscription: sub } })).status, 403);

  const rootCookie = await webSession("root");
  assert.deepEqual((await api("GET", path, { cookie: rootCookie })).body.data, { enabled: false });
  assert.equal((await api("GET", path, { token: "bad", cookie: rootCookie })).status, 401, "a bad Bearer never falls back to the cookie");
  const noOrigin = await api("POST", path, { cookie: rootCookie, data: { subscription: sub } });
  assert.equal(noOrigin.status, 403);
  assert.equal(noOrigin.body.error.code, "bad_origin");
  assert.equal((await api("POST", path, { cookie: rootCookie, origin: "https://evil.example", data: { subscription: sub } })).status, 403);
  assert.equal((await api("DELETE", path, { cookie: rootCookie, origin: "https://evil.example", data: { endpoint: sub.endpoint } })).status, 403);

  for (const endpoint of ["http://169.254.169.254/latest", "https://evil.example/push", "https://web.push.apple.com:8443/x", "https://user:pw@web.push.apple.com/x", `${PUSH_ORIGIN.replace("127.0.0.1", "127.0.0.2")}/x`]) {
    const res = await api("POST", path, { cookie: rootCookie, origin: BASE, data: { subscription: { ...sub, endpoint } } });
    assert.equal(res.status, 400, endpoint);
  }
  assert.equal((await api("POST", path, { cookie: rootCookie, origin: BASE, data: { subscription: { endpoint: sub.endpoint, keys: { p256dh: "AAAA", auth: "AAAA" } } } })).status, 400);

  const registered = await api("POST", path, { cookie: rootCookie, origin: BASE, data: { subscription: sub } });
  assert.deepEqual(registered.body.data, { enabled: true }, JSON.stringify(registered.body));
  assert.deepEqual((await api("GET", path, { cookie: rootCookie })).body.data, { enabled: true });
  assert.deepEqual((await api("GET", path, { token: root.token })).body.data, { enabled: true });
  assert.deepEqual((await api("DELETE", path, { cookie: rootCookie, origin: BASE, data: { endpoint: sub.endpoint } })).body.data, { enabled: false });
  assert.deepEqual((await api("GET", path, { cookie: rootCookie })).body.data, { enabled: false });
});

test("a new ticket sends a generic encrypted push; expired subscriptions are removed and failures keep the ticket", async () => {
  const path = "/v1/admin/tickets/push";
  const good = browserSubscription("/ok-1");
  const gone = browserSubscription("/gone-1");
  const broken = browserSubscription("/broken-1");
  for (const s of [good, gone]) assert.equal((await api("POST", path, { token: root.token, data: { subscription: s.json } })).status, 200);
  const rootCookie = await webSession("root");
  assert.equal((await api("POST", path, { cookie: rootCookie, origin: BASE, data: { subscription: broken.json } })).status, 200);
  pushes.length = 0;

  const anonymous = await api("POST", "/v1/tickets", { data: bug("Mon email est a@b.c, détail privé"), headers: device() });
  assert.equal(anonymous.status, 201, "push failures do not undo the ticket");
  const id = anonymous.body.data.ticket.id;
  assert.equal((await api("GET", `/v1/admin/tickets/${id}`, { token: root.token })).status, 200);
  assert.deepEqual(pushes.map((p) => p.path).sort(), ["/broken-1", "/gone-1", "/ok-1"]);

  const delivered = pushes.find((p) => p.path === "/ok-1");
  assert.equal(delivered.headers["content-encoding"], "aes128gcm");
  assert.match(delivered.headers.authorization, new RegExp(`^vapid t=[\\w-]+\\.[\\w-]+\\.[\\w-]+, k=${VAPID_PUBLIC}$`));
  const payload = JSON.parse(ece.decrypt(delivered.body, { version: "aes128gcm", privateKey: good.ua, authSecret: good.auth.toString("base64url") }).toString("utf8"));
  assert.equal(payload.ticketId, id);
  assert.equal(payload.title, "Claake Code");
  assert.equal(payload.body, "Un nouveau ticket est disponible.");
  assert.ok(!JSON.stringify(payload).includes("privé") && !JSON.stringify(payload).includes("a@b.c"));

  const left = sql("SELECT endpoint FROM ticket_push_subscriptions ORDER BY endpoint").map((r) => r.endpoint);
  assert.deepEqual(left, [broken.json.endpoint, good.json.endpoint], "410 removes the subscription, 500 keeps it");

  // An account ticket notifies too.
  pushes.length = 0;
  assert.equal((await api("POST", "/v1/tickets", { token: bob.token, data: bug() })).status, 201);
  assert.deepEqual(pushes.map((p) => p.path).sort(), ["/broken-1", "/ok-1"]);
  for (const s of [good, broken]) await api("DELETE", path, { token: root.token, data: { endpoint: s.json.endpoint } });
  assert.deepEqual(sql("SELECT endpoint FROM ticket_push_subscriptions"), []);
});

test("a subscription stays with the admin who registered it", async () => {
  const sub = browserSubscription("/ok-owned").json;
  const path = "/v1/admin/tickets/push";
  assert.equal((await api("POST", path, { token: root.token, data: { subscription: sub } })).status, 200);
  // Same admin, other credential: allowed and idempotent.
  const rootCookie = await webSession("root");
  assert.equal((await api("POST", path, { cookie: rootCookie, origin: BASE, data: { subscription: sub } })).status, 200);
  assert.equal(sql("SELECT COUNT(*) AS n FROM ticket_push_subscriptions")[0].n, 1);
  await api("DELETE", path, { token: root.token, data: { endpoint: sub.endpoint } });
});

test("an unused upgrade ticket expires after 60 s", { timeout: 90_000 }, async () => {
  await new Promise((resolve) => setTimeout(resolve, Math.max(0, stale.expiresAtMs + 1000 - Date.now())));
  assert.equal((await openSocket(stale.ticket)).status, 401);
  // Reconnecting simply takes a fresh ticket.
  const fresh = await connect(alice.token);
  fresh.ws.close();
});
