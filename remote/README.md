# Claake Remote

The iPhone web app (`app/`) and its Cloudflare Worker (`worker/`). The app has three tabs:

- **Conversations** (Claake Ask): chats and projects with documents. The phone calls OpenRouter itself, with each user's own key (`app/src/ask/openrouter.ts`); the Worker only stores accounts and data in D1 (`worker/ask.ts`, schema in `migrations/`).
- **Vocal**: an Ask conversation driven by voice, answers read aloud.
- **Remote**: controls the agent on the Mac. The relay (one Durable Object) only routes end-to-end encrypted frames between the Mac and the phone, and sends Web Push notifications.

A native iPhone app with a Home Screen widget, speaking the same protocol, lives in `ios/` (see `ios/README.md`).

## Local development

```sh
npm install
cp .dev.vars.example .dev.vars   # fill in the VAPID keys (see below)
npm run build                    # builds the phone app into dist/
npm run relay                    # wrangler dev: relay and built app on http://localhost:8787
npm run dev                      # optional: the app with hot reload; relay routes go to :8787
```

### Claake Ask locally

```sh
npx wrangler d1 migrations apply claake-ask --local
```

Sign-in needs a GitHub OAuth App: put `GITHUB_CLIENT_SECRET`, `ALLOWED_GITHUB_LOGINS` (comma-separated logins) and `SUPER_ADMIN_GITHUB_IDS` (numeric ids of the ticket admins) in `.dev.vars`, and `GITHUB_CLIENT_ID` in `wrangler.toml` or with `--var`. `GITHUB_OAUTH_URL` and `GITHUB_API_URL` point the Worker at a fake GitHub, as `test/ask.test.mjs` does.

Subscriptions (`worker/providers.ts`): the phone signs in to Claude, ChatGPT, Gemini or Kimi once, with the same OAuth clients as the desktop app, or saves a Mistral API key. The Worker keeps the credentials AES-GCM encrypted in D1 with `PROVIDER_ENCRYPTION_KEY`, refreshes them, and relays `POST /v1/providers/<provider>/chat`: the phone builds the provider's request body (`app/src/ask/models.ts`), the Worker adds the account's headers and envelope and streams the answer back. `PROVIDER_TEST_URL` sends every upstream call to `test/fake-providers.mjs`.

### ChatGPT subscription through a paired Mac

ChatGPT may block requests from the Worker's IPs. When the paired Mac is online and
has ChatGPT connected, Ask uses its existing encrypted Remote channel instead.
No Worker route or OAuth token transfer is needed. An API-key account (`Clé API`)
continues using the Worker. Other subscriptions also keep their existing Worker path.

The encrypted `presence` response includes `askProviders` (currently `["openai"]`, or
`[]` when unavailable). The phone sends `{ requestId, token, command: {
 type: "ask_provider_call", provider: "openai", body } }`. The Mac replies with
`{ type: "ask_provider_stream", request_id, chunk }`, then `done: true` or
`error: { code, message }`. Each `chunk` is base64 for up to 12 KiB of raw SSE bytes;
UTF-8 decoding happens only after reassembly. Request IDs follow the existing wire
style: camelCase in the phone envelope, snake_case in the Mac payload.
`ask_provider_cancel` with `request_id` stops an in-flight call.

The Mac uses its installed OpenAI provider, shared refresh lock and desktop headers,
with the fixed Codex Responses URL and no HTTP redirects. Request bodies are limited
to 512 KiB, plain messages and inline attachments; arbitrary URLs and tools are refused.
At most four Ask requests run at once, each for at most five minutes. Disconnecting,
revoking the phone or stopping Remote cancels its request. No workspace needs to be open.
Capabilities refresh on presence changes and every 25 seconds while connected.

### Phone app without the Mac

`test/fake-pc.mjs` is a fake Mac. It speaks the same protocol as `src-tauri/src/remote.rs` and serves French demo conversations.

```sh
node test/fake-pc.mjs ws://localhost:8787/ws
```

It prints a pairing code (`246810` by default) and keeps its state in `/tmp/claake-fake-pc.json`.
Open `http://localhost:8787/?code=246810` with iPhone emulation, then choose « Continuer dans Safari ».
A message containing « question » asks a question card; a message containing « erreur » ends the turn with an error.

### Desktop app

The Mac connects to `DEFAULT_RELAY_WS_URL` in `src-tauri/src/remote.rs`.
Set `CLAAKE_REMOTE_RELAY_URL=ws://localhost:8787/ws` to use a local relay instead.

## Tests

```sh
npm test       # all suites in test/
npm run check  # type-checks the phone app
```

- `push.test.mjs`: Web Push encryption and VAPID signatures.
- `relay.test.mjs`: relay routing, pairing and keepalive.
- `fake-pc.test.mjs`: drives the fake Mac like the phone does, including concurrent encrypted Ask streams.
- `mac-provider-client.test.mjs`: exercises the actual PWA transport and Ask routing with a simulated browser/Mac (ordering, UTF-8, errors, abort, offline state, API keys).
- `ask.test.mjs`: the Ask API and the subscriptions, signed in through a fake GitHub (port 8792), with fake providers (port 8793).
- `ticket-events.test.mjs`: live ticket events over WebSocket (owner/admin routing, upgrade tickets, logout) and admin Web Push for new tickets, with a fake GitHub (port 8815), a fake push service (free loopback port) and `wrangler dev` on 8816.

The last three start `wrangler dev` (ports 8788, 8789 and 8791), each with a fresh local D1. Set `RELAY_URL=http://host:port` to test a running relay instead.

## Live tickets

Tickets stay in D1 (`/v1/tickets`, `/v1/admin/tickets`); the `TicketEvents` Durable Object only sends change hints.

- `POST /v1/tickets/events/token` with the desktop Bearer returns `{ ticket, expiresAtMs }`: a one-use upgrade ticket valid 60 s, stored hashed in D1. No cookie or anonymous fallback.
- `GET /v1/tickets/events?ticket=…` (WebSocket) sends `{"type":"ready"}`, then `{"type":"ticket_changed","ticketId","updatedAtMs"}` after a ticket is created, its status or settings change, an admin opens it (new → seen) or a message is added. The owner gets their own tickets, an admin (numeric id in `SUPER_ADMIN_GITHUB_IDS`) gets all of them. Frames never carry ticket content: clients refetch through REST, also after each reconnect.
- Keepalive: send exactly `{"type":"ping"}`, the object answers `{"type":"pong"}`. A socket lives at most 5 minutes (close code 4001), then the client asks for a new upgrade ticket. Desktop logout closes the sockets of that token.
- Anonymous tickets keep polling with their access key.

Admin notifications for new tickets: `GET|POST|DELETE /v1/admin/tickets/push` (Bearer or Ask cookie; cookie writes need the same Origin; admin role checked by numeric GitHub id). Only Apple, Google and Mozilla push endpoints are accepted. The notification says only that a new ticket exists; a 404/410 from the push service removes the subscription, and a delivery failure never undoes the ticket. `TICKET_PUSH_TEST_ORIGIN` is a local test override (loopback only); never set it in production.

## VAPID keys

```sh
npx web-push generate-vapid-keys
```

- Local: put both keys in `.dev.vars`.
- Production: store both keys as secrets (see Deploy). `VAPID_SUBJECT` stays in `wrangler.toml`.

## Deploy

```sh
npx wrangler login
npm run deploy                          # vite build + wrangler deploy
npx wrangler secret put VAPID_PUBLIC_KEY
npx wrangler secret put VAPID_PRIVATE_KEY
npx wrangler d1 migrations apply claake-ask --remote
npx wrangler secret put GITHUB_CLIENT_SECRET
npx wrangler secret put ALLOWED_GITHUB_LOGINS   # e.g. alice,bob
npx wrangler secret put SUPER_ADMIN_GITHUB_IDS  # numeric GitHub ids, e.g. 12345,67890
openssl rand -base64 32 | npx wrangler secret put PROVIDER_ENCRYPTION_KEY
```

Changing `PROVIDER_ENCRYPTION_KEY` disconnects every subscription.

The GitHub OAuth App's callback URL is `https://<worker host>/v1/auth/github/callback`; its Client ID goes in `GITHUB_CLIENT_ID` in `wrangler.toml`.

Then set `DEFAULT_RELAY_WS_URL` in `src-tauri/src/remote.rs` to `wss://claake-remote.<your-subdomain>.workers.dev/ws`.

## Workers Free plan

- The Durable Object uses SQLite storage (`new_sqlite_classes`), the only kind allowed on Free.
- WebSocket Hibernation keeps idle connections free of duration charges. Clients must send exactly `{"kind":"ping"}` every 25-30 s: the relay answers `{"kind":"pong"}` without waking the object.
- Incoming WebSocket messages count toward the daily request quota (20 incoming messages = 1 request). The limit is 100,000 requests per day.
- A WebSocket message can be up to 32 MiB.
- D1 (Free: 5 GB) holds the Ask data. Documents are stored in base64 chunks of 1.5 MB (a D1 row holds at most 2 MB), up to 10 MB per file; the Worker never decodes them, which keeps its CPU time low.
- One phone socket per paired device: a reconnecting phone replaces its previous socket, which iOS often leaves half-open.
