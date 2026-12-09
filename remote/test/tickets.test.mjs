// Desktop accounts and support tickets: desktop sign-in (fake GitHub), Bearer tokens, admin, limits, redaction.
import test from "node:test";
import assert from "node:assert/strict";
import http from "node:http";
import { randomBytes } from "node:crypto";
import { startRelay } from "./wrangler.mjs";

const GITHUB_PORT = 8795;
const users = {
  "code-alice": { id: 201, login: "alice", name: "Alice" },
  "code-bob": { id: 202, login: "bob", name: "Bob" },
  "code-root": { id: 203, login: "root", name: "Root" },
  "code-stranger": { id: 204, login: "stranger", name: "Stranger" },
};

const github = http.createServer((req, res) => {
  const url = new URL(req.url, `http://127.0.0.1:${GITHUB_PORT}`);
  if (url.pathname === "/login/oauth/authorize") {
    const back = new URL(url.searchParams.get("redirect_uri"));
    back.searchParams.set("code", url.searchParams.get("login_hint") || "code-alice");
    back.searchParams.set("state", url.searchParams.get("state"));
    res.writeHead(302, { location: back.toString() }).end();
  } else if (url.pathname === "/login/oauth/access_token") {
    let raw = "";
    req.on("data", (c) => (raw += c));
    req.on("end", () => {
      const { code, client_secret } = JSON.parse(raw);
      const ok = users[code] && client_secret === "test-secret";
      res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(ok ? { access_token: `tok-${code}` } : { error: "bad_verification_code" }));
    });
  } else if (url.pathname === "/user") {
    const user = users[(req.headers.authorization || "").replace("Bearer tok-", "")];
    if (!user) return res.writeHead(401).end();
    res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ ...user, avatar_url: null }));
  } else res.writeHead(404).end();
});
await new Promise((resolve) => github.listen(GITHUB_PORT, "127.0.0.1", resolve));

const relay = await startRelay(8796, 9236, {
  GITHUB_CLIENT_ID: "test-client",
  GITHUB_CLIENT_SECRET: "test-secret",
  ALLOWED_GITHUB_LOGINS: "alice",
  SUPER_ADMIN_GITHUB_IDS: "203, 999",
  GITHUB_OAUTH_URL: `http://127.0.0.1:${GITHUB_PORT}`,
  GITHUB_API_URL: `http://127.0.0.1:${GITHUB_PORT}`,
});
const BASE = relay.base;
test.after(() => {
  relay.stop();
  github.close();
});

/** Desktop sign-in by hand: returns the loopback redirect, including this attempt's nonce. */
async function desktopCode(login, port = 54321, nonce = randomBytes(16).toString("hex")) {
  const start = await fetch(`${BASE}/v1/auth/github/start?client=desktop&port=${port}&nonce=${nonce}`, { redirect: "manual" });
  assert.equal(start.status, 302);
  const stateCookie = start.headers.getSetCookie().find((c) => c.startsWith("claake_oauth_state="));
  const authorize = new URL(start.headers.get("location"));
  assert.ok(authorize.searchParams.get("state").endsWith(`.d.${port}.${nonce}`));
  authorize.searchParams.set("login_hint", `code-${login}`);
  const fromGithub = await fetch(authorize, { redirect: "manual" });
  const callback = await fetch(fromGithub.headers.get("location"), { redirect: "manual", headers: { cookie: stateCookie.split(";")[0] } });
  const back = new URL(callback.headers.get("location"));
  assert.equal(back.searchParams.get("nonce"), nonce);
  assert.ok(!callback.headers.getSetCookie().some((c) => c.startsWith("claake_session=")));
  return back;
}

async function api(method, path, { token, data, headers = {} } = {}) {
  const res = await fetch(`${BASE}${path}`, {
    method,
    headers: { ...(token ? { authorization: `Bearer ${token}` } : {}), ...(data !== undefined ? { "content-type": "application/json" } : {}), ...headers },
    body: data === undefined ? undefined : JSON.stringify(data),
  });
  return { status: res.status, body: await res.json() };
}

async function signIn(login) {
  const back = await desktopCode(login);
  const res = await api("POST", "/v1/auth/desktop/token", { data: { code: back.searchParams.get("code"), nonce: back.searchParams.get("nonce") } });
  assert.equal(res.status, 200);
  return res.body.data;
}

let counter = 0;
const device = () => ({ "x-claake-device": `device-${Date.now()}-${counter++}`, "cf-connecting-ip": `10.0.${counter}.${counter}` });
const bug = (extra = {}) => ({ kind: "bug", description: "Ça plante", appVersion: "0.6.0", os: "macOS 15", ...extra });
const PNG = Buffer.from("fake png").toString("base64");

test("desktop sign-in gives a one-time code, then a Bearer token, then logout revokes it", async () => {
  const back = await desktopCode("alice", 54321);
  assert.equal(back.origin, "http://127.0.0.1:54321");
  assert.equal(back.pathname, "/auth/callback");
  const code = back.searchParams.get("code");
  const nonce = back.searchParams.get("nonce");
  const res = await api("POST", "/v1/auth/desktop/token", { data: { code, nonce } });
  assert.equal(res.status, 200);
  const { token, user } = res.body.data;
  assert.equal(user.login, "alice");
  assert.equal(user.isAdmin, false);

  assert.equal((await api("POST", "/v1/auth/desktop/token", { data: { code, nonce } })).status, 400, "the code works once");
  assert.equal((await api("POST", "/v1/auth/desktop/token", { data: { code: "nope", nonce } })).status, 400);

  const me = await api("GET", "/v1/me", { token });
  assert.equal(me.status, 200);
  assert.equal(me.body.data.user.login, "alice");
  assert.equal((await api("GET", "/v1/me", { token: "wrong" })).status, 401);

  assert.equal((await api("POST", "/v1/auth/desktop/logout", { token })).status, 200);
  assert.equal((await api("GET", "/v1/me", { token })).status, 401);
});

test("the desktop sign-in rejects a bad port and accepts any GitHub login", async () => {
  const bad = await fetch(`${BASE}/v1/auth/github/start?client=desktop&port=80`, { redirect: "manual" });
  assert.equal(bad.headers.get("location"), "/?auth_error=bad_port");
  const stranger = await signIn("stranger"); // not in ALLOWED_GITHUB_LOGINS
  assert.equal(stranger.user.login, "stranger");
});

test("desktop start requires a correctly formatted nonce", async () => {
  for (const suffix of ["", "&nonce=", "&nonce=short", "&nonce=" + "g".repeat(32), "&nonce=" + "a".repeat(33)]) {
    const start = await fetch(`${BASE}/v1/auth/github/start?client=desktop&port=54321${suffix}`, { redirect: "manual" });
    assert.equal(start.headers.get("location"), "/?auth_error=bad_nonce");
    assert.equal(start.headers.getSetCookie().length, 0);
  }
});

test("the callback rejects a desktop nonce changed in the OAuth state", async () => {
  const nonce = randomBytes(16).toString("hex");
  const start = await fetch(`${BASE}/v1/auth/github/start?client=desktop&port=54321&nonce=${nonce}`, { redirect: "manual" });
  const stateCookie = start.headers.getSetCookie().find((c) => c.startsWith("claake_oauth_state="));
  const authorize = new URL(start.headers.get("location"));
  const state = authorize.searchParams.get("state");
  const wrongNonce = randomBytes(16).toString("hex");
  const changedState = state.slice(0, -nonce.length) + wrongNonce;
  const callback = await fetch(`${BASE}/v1/auth/github/callback?code=code-alice&state=${changedState}`, {
    redirect: "manual", headers: { cookie: stateCookie.split(";")[0] },
  });
  assert.equal(callback.headers.get("location"), "/?auth_error=state");
});

test("a desktop code requires its own nonce, not a nonce from another flow", async () => {
  const first = await desktopCode("alice");
  const second = await desktopCode("bob");
  const code = first.searchParams.get("code");
  const nonce = first.searchParams.get("nonce");
  const post = (data) => api("POST", "/v1/auth/desktop/token", { data });
  for (const data of [{ code }, { code, nonce: "" }, { code, nonce: 42 }]) {
    const invalid = await post(data);
    assert.equal(invalid.status, 400);
    assert.equal(invalid.body.error.code, "invalid_field");
  }
  const swapped = await post({ code, nonce: second.searchParams.get("nonce") });
  assert.equal(swapped.status, 400);
  assert.equal(swapped.body.error.code, "invalid_code");
  const valid = await post({ code, nonce });
  assert.equal(valid.status, 200, "a mismatch does not consume the real code");
  assert.equal(valid.body.data.user.login, "alice");
  const other = await post({ code: second.searchParams.get("code"), nonce: second.searchParams.get("nonce") });
  assert.equal(other.status, 200);
  assert.equal(other.body.data.user.login, "bob");
});

test("the web sign-in still applies the allowlist", async () => {
  const start = await fetch(`${BASE}/v1/auth/github/start`, { redirect: "manual" });
  const stateCookie = start.headers.getSetCookie().find((c) => c.startsWith("claake_oauth_state="));
  const authorize = new URL(start.headers.get("location"));
  authorize.searchParams.set("login_hint", "code-stranger");
  const fromGithub = await fetch(authorize, { redirect: "manual" });
  const callback = await fetch(fromGithub.headers.get("location"), { redirect: "manual", headers: { cookie: stateCookie.split(";")[0] } });
  assert.equal(callback.headers.get("location"), "/?auth_error=not_allowed");
});

test("admin routes: 401 without token, 403 for a normal account, 200 for a super admin", async () => {
  assert.equal((await api("GET", "/v1/admin/tickets")).status, 401);
  const bob = await signIn("bob");
  const denied = await api("GET", "/v1/admin/tickets", { token: bob.token });
  assert.equal(denied.status, 403);
  assert.equal(denied.body.error.code, "forbidden");
  const root = await signIn("root");
  assert.equal(root.user.isAdmin, true);
  assert.equal((await api("GET", "/v1/admin/tickets", { token: root.token })).status, 200);
});

test("an anonymous ticket needs a device, returns an access key and is limited to 3 a day", async () => {
  assert.equal((await api("POST", "/v1/tickets", { data: bug() })).status, 400);
  const headers = device();
  const first = await api("POST", "/v1/tickets", { data: bug(), headers });
  assert.equal(first.status, 201);
  const { ticket, accessKey } = first.body.data;
  assert.equal(ticket.status, "new");
  assert.equal(ticket.messagingEnabled, false);
  assert.ok(accessKey);

  const read = await api("GET", `/v1/tickets/${ticket.id}?key=${accessKey}`);
  assert.equal(read.status, 200);
  assert.equal(read.body.data.ticket.description, "Ça plante");
  assert.equal((await api("GET", `/v1/tickets/${ticket.id}?key=wrong`)).status, 404);
  assert.equal((await api("GET", `/v1/tickets/${ticket.id}`)).status, 404);

  for (let i = 0; i < 2; i++) assert.equal((await api("POST", "/v1/tickets", { data: bug(), headers })).status, 201);
  const fourth = await api("POST", "/v1/tickets", { data: bug(), headers });
  assert.equal(fourth.status, 429);
  assert.equal(fourth.body.error.code, "ticket_limit");
});

test("anonymous tickets are also limited to 5 a day per IP", async () => {
  const ip = "10.99.99.99";
  for (let i = 0; i < 5; i++) {
    const res = await api("POST", "/v1/tickets", { data: bug(), headers: { ...device(), "cf-connecting-ip": ip } });
    assert.equal(res.status, 201);
  }
  const sixth = await api("POST", "/v1/tickets", { data: bug(), headers: { ...device(), "cf-connecting-ip": ip } });
  assert.equal(sixth.status, 429);
});

test("account tickets: no access key, listed in mine, private to the owner, 10 a day", async () => {
  const alice = await signIn("alice");
  const bob = await signIn("bob");
  const created = await api("POST", "/v1/tickets", { token: alice.token, data: bug({ kind: "contact" }) });
  assert.equal(created.status, 201);
  assert.equal(created.body.data.accessKey, undefined);
  const id = created.body.data.ticket.id;

  const mine = await api("GET", "/v1/tickets/mine", { token: alice.token });
  assert.deepEqual(mine.body.data.tickets.map((t) => t.id), [id]);
  assert.equal((await api("GET", "/v1/tickets/mine", { token: bob.token })).body.data.tickets.length, 0);
  assert.equal((await api("GET", `/v1/tickets/${id}`, { token: alice.token })).status, 200);
  assert.equal((await api("GET", `/v1/tickets/${id}`, { token: bob.token })).status, 404);
  assert.equal((await api("GET", "/v1/tickets/mine")).status, 401);
  assert.equal((await api("POST", "/v1/tickets", { token: "wrong", data: bug() })).status, 401);

  for (let i = 0; i < 9; i++) assert.equal((await api("POST", "/v1/tickets", { token: alice.token, data: bug() })).status, 201);
  assert.equal((await api("POST", "/v1/tickets", { token: alice.token, data: bug() })).body.error.code, "ticket_limit");
});

test("status changes by the admin are visible to the owner; opening a ticket marks it seen", async () => {
  const carol = await signIn("stranger");
  const root = await signIn("root");
  const id = (await api("POST", "/v1/tickets", { token: carol.token, data: bug({ logs: "line 1" }) })).body.data.ticket.id;

  const list = await api("GET", "/v1/admin/tickets?status=new", { token: root.token });
  const summary = list.body.data.tickets.find((t) => t.id === id);
  assert.equal(summary.login, "stranger");
  assert.equal(summary.hasLogs, true);
  assert.equal(summary.attachmentCount, 0);

  const detail = await api("GET", `/v1/admin/tickets/${id}`, { token: root.token });
  assert.equal(detail.body.data.ticket.logs, "line 1");
  assert.equal((await api("GET", `/v1/tickets/${id}`, { token: carol.token })).body.data.ticket.status, "seen");

  const patch = await api("PATCH", `/v1/admin/tickets/${id}`, { token: root.token, data: { status: "resolved", fixedInVersion: "0.6.1", fixBranch: "fix/crash" } });
  assert.equal(patch.status, 200);
  assert.equal(patch.body.data.ticket.fixBranch, "fix/crash");
  const seen = (await api("GET", `/v1/tickets/${id}`, { token: carol.token })).body.data.ticket;
  assert.equal(seen.status, "resolved");
  assert.equal(seen.fixedInVersion, "0.6.1");
  assert.equal((await api("PATCH", `/v1/admin/tickets/${id}`, { token: root.token, data: { status: "bogus" } })).status, 400);
  assert.equal((await api("PATCH", `/v1/admin/tickets/${id}`, { token: carol.token, data: { status: "new" } })).status, 403);
});

test("messaging is refused until the admin enables it, and never works for anonymous tickets", async () => {
  const dave = await signIn("bob");
  const root = await signIn("root");
  const id = (await api("POST", "/v1/tickets", { token: dave.token, data: bug() })).body.data.ticket.id;

  const refused = await api("POST", `/v1/tickets/${id}/messages`, { token: dave.token, data: { text: "Bonjour" } });
  assert.equal(refused.status, 403);
  assert.equal((await api("GET", `/v1/tickets/${id}/messages`, { token: dave.token })).status, 403);
  assert.equal((await api("POST", `/v1/admin/tickets/${id}/messages`, { token: root.token, data: { text: "Salut" } })).status, 403);

  await api("PATCH", `/v1/admin/tickets/${id}`, { token: root.token, data: { messagingEnabled: true } });
  assert.equal((await api("POST", `/v1/tickets/${id}/messages`, { token: dave.token, data: { text: "Bonjour" } })).status, 201);
  assert.equal((await api("POST", `/v1/admin/tickets/${id}/messages`, { token: root.token, data: { text: "Salut" } })).status, 201);
  assert.equal((await api("POST", `/v1/tickets/${id}/messages`, { token: dave.token, data: { text: "" } })).status, 400);
  const messages = (await api("GET", `/v1/tickets/${id}/messages`, { token: dave.token })).body.data.messages;
  assert.deepEqual(messages.map((m) => [m.from, m.text]), [["user", "Bonjour"], ["admin", "Salut"]]);

  const anon = await api("POST", "/v1/tickets", { data: bug(), headers: device() });
  const { ticket, accessKey } = anon.body.data;
  assert.equal((await api("PATCH", `/v1/admin/tickets/${ticket.id}`, { token: root.token, data: { messagingEnabled: true } })).status, 400);
  assert.equal((await api("GET", `/v1/tickets/${ticket.id}/messages?key=${accessKey}`)).status, 403);
  assert.equal((await api("POST", `/v1/tickets/${ticket.id}/messages?key=${accessKey}`, { data: { text: "Hi" } })).status, 403);
});

test("attachments: at most 3, 1 MB each, PNG or JPEG, returned to the admin", async () => {
  const root = await signIn("root");
  const image = { name: "shot.png", mediaType: "image/png", dataBase64: PNG };
  const ok = await api("POST", "/v1/tickets", { data: bug({ attachments: [image, image] }), headers: device() });
  assert.equal(ok.status, 201);
  const detail = await api("GET", `/v1/admin/tickets/${ok.body.data.ticket.id}`, { token: root.token });
  assert.equal(detail.body.data.ticket.attachmentCount, 2);
  assert.deepEqual(detail.body.data.ticket.attachments[0], image);

  const four = await api("POST", "/v1/tickets", { data: bug({ attachments: [image, image, image, image] }), headers: device() });
  assert.equal(four.status, 400);
  const big = Buffer.alloc(1024 * 1024 + 1, 1).toString("base64");
  const tooBig = await api("POST", "/v1/tickets", { data: bug({ attachments: [{ ...image, dataBase64: big }] }), headers: device() });
  assert.equal(tooBig.status, 413);
  const exact = Buffer.alloc(1024 * 1024, 1).toString("base64");
  assert.equal((await api("POST", "/v1/tickets", { data: bug({ attachments: [{ ...image, dataBase64: exact }] }), headers: device() })).status, 201);
  const gif = await api("POST", "/v1/tickets", { data: bug({ attachments: [{ ...image, mediaType: "image/gif" }] }), headers: device() });
  assert.equal(gif.status, 400);
});

test("fields are validated", async () => {
  const headers = device();
  assert.equal((await api("POST", "/v1/tickets", { data: bug({ kind: "other" }), headers })).status, 400);
  assert.equal((await api("POST", "/v1/tickets", { data: bug({ description: "" }), headers })).status, 400);
  assert.equal((await api("POST", "/v1/tickets", { data: bug({ description: "x".repeat(5001) }), headers })).status, 400);
  assert.equal((await api("POST", "/v1/tickets", { data: bug({ logs: "x".repeat(20_001) }), headers })).status, 400);
  assert.equal((await api("POST", "/v1/tickets", { data: bug({ appVersion: "9".repeat(41) }), headers })).status, 400);
});

test("secrets are redacted in the description and the logs", async () => {
  const root = await signIn("root");
  const secrets = [
    "sk-or-v1-abcdef1234567890abcdef", "ghp_abcdefghijklmnopqrstuvwxyz0123456789", "github_pat_11ABCDEFG0123456789_abcdefghij",
    "AKIAIOSFODNN7EXAMPLE", "eyJhbGciOi.payload.signature", "jane.doe@example.com", "/Users/janedoe/project", "C:\\Users\\JaneDoe\\project",
    "supersecretvalue",
  ];
  const description = `key sk-or-v1-abcdef1234567890abcdef token ghp_abcdefghijklmnopqrstuvwxyz0123456789 pat github_pat_11ABCDEFG0123456789_abcdefghij aws AKIAIOSFODNN7EXAMPLE mail jane.doe@example.com`;
  const logs = `Authorization: Bearer eyJhbGciOi.payload.signature\nauthorization: Basic supersecretvalue\nopen /Users/janedoe/project and C:\\Users\\JaneDoe\\project`;
  const res = await api("POST", "/v1/tickets", { data: bug({ description, logs }), headers: device() });
  assert.equal(res.status, 201);
  const detail = (await api("GET", `/v1/admin/tickets/${res.body.data.ticket.id}`, { token: root.token })).body.data.ticket;
  for (const secret of secrets) {
    assert.ok(!detail.description.includes(secret) && !detail.logs.includes(secret), `leaked: ${secret}`);
  }
  assert.ok(detail.logs.includes("/Users/[user]/project"));
  assert.ok(detail.logs.includes("C:\\Users\\[user]\\project"));
  assert.ok(detail.description.includes("key [redacted-key]"));
});
