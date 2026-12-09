/// <reference types="@cloudflare/workers-types" />
// Desktop accounts: one-time sign-in codes, Bearer tokens and the super admin check.
// The GitHub dance itself lives in ask.ts; these routes are called by the desktop app (no cookie, no Origin).
import { ApiError, body, newId, now, ok, randomToken, sha256, type AskEnv } from "./ask";

const CODE_SECONDS = 60;
const TOKEN_DAYS = 90;

export type Account = { id: string; login: string; isAdmin: boolean };

export function isSuperAdmin(env: AskEnv, githubId: number): boolean {
  return (env.SUPER_ADMIN_GITHUB_IDS ?? "").split(",").map((s) => s.trim()).filter(Boolean).includes(String(githubId));
}

/** Called by the GitHub callback when the sign-in came from the desktop app. Returns the code for the loopback redirect. */
export async function issueDesktopCode(env: AskEnv, userId: string): Promise<string> {
  const code = randomToken(24);
  await env.DB.batch([
    env.DB.prepare("DELETE FROM desktop_codes WHERE expires_at < ?").bind(now()),
    env.DB.prepare("INSERT INTO desktop_codes (code_hash, user_id, expires_at) VALUES (?, ?, ?)").bind(await sha256(code), userId, now() + CODE_SECONDS * 1000),
  ]);
  return code;
}

type AccountRow = { id: string; login: string; github_id: number };
const account = (env: AskEnv, row: AccountRow): Account => ({ id: row.id, login: row.login, isAdmin: isSuperAdmin(env, row.github_id) });

export function bearerToken(request: Request): string | null {
  const match = /^Bearer\s+(\S+)$/i.exec(request.headers.get("authorization") ?? "");
  return match ? match[1] : null;
}

/** The account behind the Bearer token, or null when there is no (valid) token. */
export async function bearerAccount(env: AskEnv, request: Request): Promise<Account | null> {
  const token = bearerToken(request);
  if (!token) return null;
  const row = await env.DB.prepare(
    `SELECT u.id, u.login, u.github_id FROM desktop_tokens t JOIN users u ON u.id = t.user_id
     WHERE t.token_hash = ? AND t.expires_at > ?`,
  ).bind(await sha256(token), now()).first<AccountRow>();
  return row ? account(env, row) : null;
}

export async function requireAccount(env: AskEnv, request: Request): Promise<Account> {
  const found = await bearerAccount(env, request);
  if (!found) throw new ApiError(401, "unauthenticated", "Connectez-vous avec GitHub.");
  return found;
}

async function exchangeCode(env: AskEnv, request: Request): Promise<Response> {
  const { code } = await body<{ code?: unknown }>(request);
  if (typeof code !== "string" || !code) throw new ApiError(400, "invalid_field", "Code manquant.");
  // DELETE ... RETURNING makes the code usable once, even with two simultaneous requests.
  const used = await env.DB.prepare("DELETE FROM desktop_codes WHERE code_hash = ? AND expires_at > ? RETURNING user_id")
    .bind(await sha256(code), now()).first<{ user_id: string }>();
  if (!used) throw new ApiError(400, "invalid_code", "Code invalide ou expiré.");
  const row = await env.DB.prepare("SELECT id, login, github_id FROM users WHERE id = ?").bind(used.user_id).first<AccountRow>();
  if (!row) throw new ApiError(400, "invalid_code", "Code invalide ou expiré.");
  const token = randomToken();
  await env.DB.batch([
    env.DB.prepare("DELETE FROM desktop_tokens WHERE expires_at < ?").bind(now()),
    env.DB.prepare("INSERT INTO desktop_tokens (token_hash, user_id, expires_at) VALUES (?, ?, ?)")
      .bind(await sha256(token), row.id, now() + TOKEN_DAYS * 86_400_000),
  ]);
  return ok({ token, user: account(env, row) });
}

async function logout(env: AskEnv, request: Request): Promise<Response> {
  const token = bearerToken(request);
  if (token) await env.DB.prepare("DELETE FROM desktop_tokens WHERE token_hash = ?").bind(await sha256(token)).run();
  return ok({ signedOut: true });
}

/** Routes under /v1/auth/desktop/* and /v1/me with a Bearer token. `parts` excludes "v1". */
export async function handleAccounts(request: Request, env: AskEnv, parts: string[]): Promise<Response | null> {
  if (request.method === "POST" && parts[0] === "auth" && parts[1] === "desktop" && parts[2] === "token") return await exchangeCode(env, request);
  if (request.method === "POST" && parts[0] === "auth" && parts[1] === "desktop" && parts[2] === "logout") {
    await requireAccount(env, request);
    return await logout(env, request);
  }
  if (request.method === "GET" && parts[0] === "me" && bearerToken(request)) return ok({ user: await requireAccount(env, request) });
  return null;
}
