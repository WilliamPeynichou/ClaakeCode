/// <reference types="@cloudflare/workers-types" />
// Support tickets (bug reports and contact messages) from the desktop app, and the admin routes to handle them.
import { requireAccount, bearerToken, type Account } from "./accounts";
import { ApiError, body, newId, now, ok, randomToken, sha256, type AskEnv } from "./ask";
import { broadcastTicket, issueTicketUpgrade, ticketEvents } from "./ticket-events";
import { handleTicketPush, notifyTicketAdmins } from "./ticket-push";

const STATUSES = ["new", "seen", "in_progress", "resolved", "rejected"] as const;
const DAY_MS = 86_400_000;
const LIMIT_DEVICE = 3;
const LIMIT_IP = 5;
const LIMIT_ACCOUNT = 10;
const MAX_ATTACHMENTS = 3;
const MAX_ATTACHMENT_BYTES = 1024 * 1024;
const MEDIA_TYPES = ["image/png", "image/jpeg"];

/* ── Secret redaction (the app already masks, the Worker masks again) ── */

const REDACTIONS: [RegExp, string][] = [
  [/(authorization\s*[:=]\s*)[^\r\n]+/gi, "$1[redacted]"],
  [/\bBearer\s+[A-Za-z0-9._~+/=-]+/gi, "Bearer [redacted]"],
  [/\bsk-[A-Za-z0-9_-]{8,}/g, "[redacted-key]"],
  [/\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{16,}/g, "[redacted-key]"],
  [/\bgithub_pat_[A-Za-z0-9_]{16,}/g, "[redacted-key]"],
  [/\b(?:AKIA|ASIA)[0-9A-Z]{16}\b/g, "[redacted-key]"],
  [/(aws_secret_access_key\s*[:=]\s*)\S+/gi, "$1[redacted]"],
  [/[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+/g, "[redacted-email]"],
  [/\/Users\/[^/\s"']+/g, "/Users/[user]"],
  [/([A-Za-z]:\\+Users\\+)[^\\\s"']+/g, "$1[user]"],
];

export function redact(input: string): string {
  return REDACTIONS.reduce((out, [pattern, replacement]) => out.replace(pattern, replacement), input);
}

/* ── Rows and output ── */

type TicketRow = {
  id: string; user_id: string | null; device_id: string | null; access_key_hash: string | null; kind: string; description: string;
  app_version: string; os: string; logs: string | null; status: string; fixed_in_version: string | null; fix_branch: string | null;
  messaging_enabled: number; created_at: number; updated_at: number;
};
type AdminRow = TicketRow & { login: string | null; attachment_count: number };

const publicTicket = (r: TicketRow) => ({
  id: r.id, kind: r.kind, description: r.description, status: r.status, fixedInVersion: r.fixed_in_version,
  messagingEnabled: r.messaging_enabled === 1, createdAtMs: r.created_at, updatedAtMs: r.updated_at,
});
const adminTicket = (r: AdminRow) => ({
  ...publicTicket(r), login: r.login, appVersion: r.app_version, os: r.os, hasLogs: !!r.logs,
  attachmentCount: r.attachment_count, fixBranch: r.fix_branch,
});

const ADMIN_SELECT = `SELECT t.*, u.login AS login,
  (SELECT COUNT(*) FROM ticket_attachments a WHERE a.ticket_id = t.id) AS attachment_count
  FROM tickets t LEFT JOIN users u ON u.id = t.user_id`;

function field(value: unknown, max: number, name: string, required = false): string {
  const s = typeof value === "string" ? value.trim() : "";
  if (required && !s) throw new ApiError(400, "invalid_field", `${name} est requis.`);
  if (s.length > max) throw new ApiError(400, "invalid_field", `${name} est trop long.`);
  return s;
}

function decodedSize(base64: string): number {
  return Math.floor((base64.length * 3) / 4) - (base64.endsWith("==") ? 2 : base64.endsWith("=") ? 1 : 0);
}

/* ── Creation ── */

type Incoming = { kind?: unknown; description?: unknown; appVersion?: unknown; os?: unknown; logs?: unknown; attachments?: unknown };

async function createTicket(env: AskEnv, request: Request): Promise<Response> {
  const hasToken = !!bearerToken(request);
  const user = hasToken ? await requireAccount(env, request) : null;
  const deviceId = request.headers.get("x-claake-device")?.trim() ?? "";
  if (!user && (deviceId.length < 8 || deviceId.length > 80)) throw new ApiError(400, "invalid_field", "En-tête X-Claake-Device manquant.");

  const input = await body<Incoming>(request);
  if (input.kind !== "bug" && input.kind !== "contact") throw new ApiError(400, "invalid_field", "Type de ticket inconnu.");
  const description = redact(field(input.description, 5000, "La description", true));
  const appVersion = field(input.appVersion, 40, "La version");
  const os = field(input.os, 80, "Le système");
  const logs = input.logs === undefined || input.logs === null ? null : redact(field(input.logs, 20_000, "Les logs")) || null;

  const incoming = input.attachments === undefined ? [] : input.attachments;
  if (!Array.isArray(incoming) || incoming.length > MAX_ATTACHMENTS) throw new ApiError(400, "invalid_field", "3 images au maximum.");
  const attachments = incoming.map((a: { name?: unknown; mediaType?: unknown; dataBase64?: unknown }) => {
    if (typeof a?.mediaType !== "string" || !MEDIA_TYPES.includes(a.mediaType)) throw new ApiError(400, "invalid_field", "Image PNG ou JPEG uniquement.");
    const data = typeof a.dataBase64 === "string" ? a.dataBase64.trim() : "";
    if (decodedSize(data) <= 0) throw new ApiError(400, "invalid_field", "Image vide.");
    if (decodedSize(data) > MAX_ATTACHMENT_BYTES) throw new ApiError(413, "too_large", "Image trop lourde (1 Mo maximum).");
    return { id: newId("tat"), name: field(a.name, 120, "Le nom") || "image", mediaType: a.mediaType, data };
  });

  const ipHash = await sha256(request.headers.get("cf-connecting-ip") ?? "unknown");
  const since = now() - DAY_MS;
  if (user) {
    const row = await env.DB.prepare("SELECT COUNT(*) AS n FROM tickets WHERE user_id = ? AND created_at > ?").bind(user.id, since).first<{ n: number }>();
    if ((row?.n ?? 0) >= LIMIT_ACCOUNT) throw new ApiError(429, "ticket_limit", "Limite de tickets atteinte pour aujourd'hui.");
  } else {
    const [byDevice, byIp] = await Promise.all([
      env.DB.prepare("SELECT COUNT(*) AS n FROM tickets WHERE device_id = ? AND created_at > ?").bind(deviceId, since).first<{ n: number }>(),
      env.DB.prepare("SELECT COUNT(*) AS n FROM tickets WHERE user_id IS NULL AND ip_hash = ? AND created_at > ?").bind(ipHash, since).first<{ n: number }>(),
    ]);
    if ((byDevice?.n ?? 0) >= LIMIT_DEVICE || (byIp?.n ?? 0) >= LIMIT_IP) {
      throw new ApiError(429, "ticket_limit", "Limite de tickets atteinte pour aujourd'hui.");
    }
  }

  const accessKey = user ? null : randomToken(24);
  const at = now();
  const id = newId("tkt");
  await env.DB.batch([
    env.DB.prepare(
      `INSERT INTO tickets (id, user_id, device_id, ip_hash, access_key_hash, kind, description, app_version, os, logs, created_at, updated_at)
       VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
    ).bind(id, user?.id ?? null, user ? null : deviceId, ipHash, accessKey ? await sha256(accessKey) : null, input.kind, description, appVersion, os, logs, at, at),
    ...attachments.map((a) =>
      env.DB.prepare("INSERT INTO ticket_attachments (id, ticket_id, name, media_type, data) VALUES (?, ?, ?, ?, ?)").bind(a.id, id, a.name, a.mediaType, a.data),
    ),
  ]);
  const row = await env.DB.prepare("SELECT * FROM tickets WHERE id = ?").bind(id).first<TicketRow>();
  await broadcastTicket(env, id);
  await notifyTicketAdmins(env, id);
  return ok({ ticket: publicTicket(row!), ...(accessKey ? { accessKey } : {}) }, 201);
}

/* ── Reading as the owner ── */

async function ownTicket(env: AskEnv, request: Request, url: URL, id: string, mustBeAccount = false): Promise<{ row: TicketRow; user: Account | null }> {
  const row = await env.DB.prepare("SELECT * FROM tickets WHERE id = ?").bind(id).first<TicketRow>();
  const notFound = new ApiError(404, "not_found", "Introuvable.");
  if (!row) throw notFound;
  if (bearerToken(request)) {
    const user = await requireAccount(env, request);
    if (row.user_id !== user.id) throw notFound;
    return { row, user };
  }
  const key = url.searchParams.get("key");
  if (mustBeAccount || !key || !row.access_key_hash || (await sha256(key)) !== row.access_key_hash) throw notFound;
  return { row, user: null };
}

async function listMessages(env: AskEnv, ticketId: string) {
  const { results } = await env.DB.prepare("SELECT id, sender, text, created_at FROM ticket_messages WHERE ticket_id = ? ORDER BY created_at, rowid")
    .bind(ticketId).all<{ id: string; sender: string; text: string; created_at: number }>();
  return results.map((m) => ({ id: m.id, from: m.sender, text: m.text, createdAtMs: m.created_at }));
}

async function addMessage(env: AskEnv, request: Request, ticketId: string, sender: "user" | "admin") {
  const text = redact(field((await body<{ text?: unknown }>(request)).text, 2000, "Le message", true));
  const at = now();
  const id = newId("tms");
  await env.DB.batch([
    env.DB.prepare("INSERT INTO ticket_messages (id, ticket_id, sender, text, created_at) VALUES (?, ?, ?, ?, ?)").bind(id, ticketId, sender, text, at),
    env.DB.prepare("UPDATE tickets SET updated_at = ? WHERE id = ?").bind(at, ticketId),
  ]);
  await broadcastTicket(env, ticketId);
  return ok({ message: { id, from: sender, text, createdAtMs: at } }, 201);
}

function requireMessaging(row: TicketRow) {
  if (!row.user_id) throw new ApiError(403, "messaging_disabled", "La messagerie n'est pas disponible pour un ticket anonyme.");
  if (row.messaging_enabled !== 1) throw new ApiError(403, "messaging_disabled", "La messagerie n'est pas activée pour ce ticket.");
}

/* ── Admin ── */

async function requireAdmin(env: AskEnv, request: Request): Promise<Account> {
  const user = await requireAccount(env, request);
  if (!user.isAdmin) throw new ApiError(403, "forbidden", "Réservé à l'administrateur.");
  return user;
}

async function adminRow(env: AskEnv, id: string): Promise<AdminRow> {
  const row = await env.DB.prepare(`${ADMIN_SELECT} WHERE t.id = ?`).bind(id).first<AdminRow>();
  if (!row) throw new ApiError(404, "not_found", "Introuvable.");
  return row;
}

async function adminDetail(env: AskEnv, id: string) {
  let row = await adminRow(env, id);
  if (row.status === "new") {
    await env.DB.prepare("UPDATE tickets SET status = 'seen', updated_at = ? WHERE id = ?").bind(now(), id).run();
    row = await adminRow(env, id);
    await broadcastTicket(env, id);
  }
  const { results } = await env.DB.prepare("SELECT name, media_type, data FROM ticket_attachments WHERE ticket_id = ? ORDER BY rowid")
    .bind(id).all<{ name: string; media_type: string; data: string }>();
  return {
    ...adminTicket(row), logs: row.logs,
    attachments: results.map((a) => ({ name: a.name, mediaType: a.media_type, dataBase64: a.data })),
    messages: await listMessages(env, id),
  };
}

async function adminUpdate(env: AskEnv, request: Request, id: string) {
  const row = await adminRow(env, id);
  const input = await body<{ status?: unknown; fixedInVersion?: unknown; fixBranch?: unknown; messagingEnabled?: unknown }>(request);
  const nullable = (v: unknown, max: number, name: string) => (v === null ? null : field(v, max, name) || null);
  const next = {
    status: row.status, fixed_in_version: row.fixed_in_version, fix_branch: row.fix_branch, messaging_enabled: row.messaging_enabled,
  };
  if (input.status !== undefined) {
    if (!STATUSES.includes(input.status as (typeof STATUSES)[number])) throw new ApiError(400, "invalid_field", "Statut inconnu.");
    next.status = input.status as string;
  }
  if (input.fixedInVersion !== undefined) next.fixed_in_version = nullable(input.fixedInVersion, 40, "La version");
  if (input.fixBranch !== undefined) next.fix_branch = nullable(input.fixBranch, 200, "La branche");
  if (input.messagingEnabled !== undefined) {
    if (typeof input.messagingEnabled !== "boolean") throw new ApiError(400, "invalid_field", "messagingEnabled doit être un booléen.");
    if (input.messagingEnabled && !row.user_id) throw new ApiError(400, "invalid_field", "Pas de messagerie pour un ticket anonyme.");
    next.messaging_enabled = input.messagingEnabled ? 1 : 0;
  }
  await env.DB.prepare("UPDATE tickets SET status = ?, fixed_in_version = ?, fix_branch = ?, messaging_enabled = ?, updated_at = ? WHERE id = ?")
    .bind(next.status, next.fixed_in_version, next.fix_branch, next.messaging_enabled, now(), id).run();
  await broadcastTicket(env, id);
  return adminTicket(await adminRow(env, id));
}

/** Routes under /v1/tickets/* and /v1/admin/*. `parts` excludes "v1". */
export async function handleTickets(request: Request, env: AskEnv, url: URL, parts: string[]): Promise<Response | null> {
  const method = request.method;
  const [resource, id, sub] = parts;

  if (url.pathname === "/v1/admin/tickets/push") return await handleTicketPush(request, env);
  if (url.pathname === "/v1/tickets/events/token" && method === "POST") return await issueTicketUpgrade(env, request);
  if (url.pathname === "/v1/tickets/events" && method === "GET") return await ticketEvents(env).fetch(request);

  if (resource === "tickets") {
    if (id === "events") throw new ApiError(404, "not_found", "Introuvable.");
    if (!id && method === "POST") return await createTicket(env, request);
    if (id === "mine" && !sub && method === "GET") {
      const user = await requireAccount(env, request);
      const { results } = await env.DB.prepare("SELECT * FROM tickets WHERE user_id = ? ORDER BY created_at DESC LIMIT 200").bind(user.id).all<TicketRow>();
      return ok({ tickets: results.map(publicTicket) });
    }
    if (id && !sub && method === "GET") return ok({ ticket: publicTicket((await ownTicket(env, request, url, id)).row) });
    if (id && sub === "messages" && method === "GET") {
      const { row } = await ownTicket(env, request, url, id);
      requireMessaging(row);
      return ok({ messages: await listMessages(env, id) });
    }
    if (id && sub === "messages" && method === "POST") {
      const { row } = await ownTicket(env, request, url, id);
      requireMessaging(row);
      return await addMessage(env, request, id, "user");
    }
  }

  if (resource === "admin" && id === "tickets") {
    await requireAdmin(env, request);
    const [, , ticketId, action] = parts;
    if (!ticketId && method === "GET") {
      const status = url.searchParams.get("status");
      if (status && !STATUSES.includes(status as (typeof STATUSES)[number])) throw new ApiError(400, "invalid_field", "Statut inconnu.");
      const { results } = await env.DB.prepare(`${ADMIN_SELECT} ${status ? "WHERE t.status = ?" : ""} ORDER BY t.created_at DESC LIMIT 200`)
        .bind(...(status ? [status] : [])).all<AdminRow>();
      return ok({ tickets: results.map(adminTicket) });
    }
    if (ticketId && !action && method === "GET") return ok({ ticket: await adminDetail(env, ticketId) });
    if (ticketId && !action && method === "PATCH") return ok({ ticket: await adminUpdate(env, request, ticketId) });
    if (ticketId && action === "messages" && method === "POST") {
      requireMessaging(await adminRow(env, ticketId));
      return await addMessage(env, request, ticketId, "admin");
    }
  }
  return null;
}
