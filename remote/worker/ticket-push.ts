/// <reference types="@cloudflare/workers-types" />
// Web Push for new tickets, sent to the subscriptions an admin enabled (iPhone web app or desktop Bearer).
import { requireAccount, isSuperAdmin } from "./accounts";
import { ApiError, body, currentTicketAdmin, now, ok, type AskEnv } from "./ask";
import { fromBase64Url, PushDeliveryError, sendPush, type PushSubscription } from "./push";

type PushRow = { endpoint: string; user_id: string; p256dh: string; auth: string; github_id: number };
const loopback = (url: URL) => url.protocol === "http:" && (url.hostname === "127.0.0.1" || url.hostname === "localhost");

function endpointAllowed(endpoint: string, env: AskEnv, request?: Request): boolean {
  try {
    const url = new URL(endpoint);
    if (url.username || url.password || url.hash) return false;
    // Only the browser push services, so a stored endpoint cannot make the Worker call arbitrary hosts.
    if (url.protocol === "https:" && !url.port && ["web.push.apple.com", "fcm.googleapis.com", "updates.push.services.mozilla.com"].includes(url.hostname)) return true;
    // Never allow the local test override on a production-facing registration request.
    const test = env.TICKET_PUSH_TEST_ORIGIN ? new URL(env.TICKET_PUSH_TEST_ORIGIN) : null;
    return !!test && loopback(test) && url.origin === test.origin && (!request || loopback(new URL(request.url)));
  } catch { return false; }
}

/** Desktop Bearer or Ask cookie; the role always comes from the numeric GitHub id. */
async function admin(env: AskEnv, request: Request) {
  const bearer = request.headers.has("authorization");
  // Cookie writes need the same Origin, like every other cookie route.
  if (!bearer && request.method !== "GET" && request.headers.get("origin") !== new URL(request.url).origin) {
    throw new ApiError(403, "bad_origin", "Origine refusée.");
  }
  // A present but invalid Authorization never falls back to the cookie.
  const user = bearer ? await requireAccount(env, request) : await currentTicketAdmin(env, request);
  if (!user) throw new ApiError(401, "unauthenticated", "Connecte-toi avec GitHub.");
  if (!user.isAdmin) throw new ApiError(403, "forbidden", "Réservé à l'administrateur.");
  return user;
}

const enabled = async (env: AskEnv, userId: string) =>
  !!(await env.DB.prepare("SELECT 1 AS found FROM ticket_push_subscriptions WHERE user_id = ? LIMIT 1").bind(userId).first());

export async function handleTicketPush(request: Request, env: AskEnv): Promise<Response> {
  const user = await admin(env, request);
  if (request.method === "GET") return ok({ enabled: await enabled(env, user.id) });
  if (request.method === "DELETE") {
    const input = await body<{ endpoint?: unknown }>(request);
    if (typeof input.endpoint !== "string") throw new ApiError(400, "invalid_field", "Abonnement invalide.");
    await env.DB.prepare("DELETE FROM ticket_push_subscriptions WHERE endpoint = ? AND user_id = ?").bind(input.endpoint, user.id).run();
    // Another device of the same admin may still be subscribed.
    return ok({ enabled: await enabled(env, user.id) });
  }
  if (request.method !== "POST") throw new ApiError(405, "method_not_allowed", "Méthode refusée.");
  const { subscription } = await body<{ subscription?: PushSubscription }>(request);
  if (!subscription || typeof subscription.endpoint !== "string" || subscription.endpoint.length > 2048 || !endpointAllowed(subscription.endpoint, env, request)) {
    throw new ApiError(400, "invalid_field", "Abonnement invalide.");
  }
  try {
    const { p256dh, auth } = subscription.keys;
    if (!/^[A-Za-z0-9_-]+$/.test(p256dh) || !/^[A-Za-z0-9_-]+$/.test(auth) || fromBase64Url(p256dh).length !== 65 || fromBase64Url(auth).length !== 16) throw new Error();
    await crypto.subtle.importKey("raw", fromBase64Url(p256dh), { name: "ECDH", namedCurve: "P-256" }, false, []);
  } catch { throw new ApiError(400, "invalid_field", "Clés d'abonnement invalides."); }
  // An endpoint cannot be taken over or removed by another account.
  const existing = await env.DB.prepare("SELECT user_id FROM ticket_push_subscriptions WHERE endpoint = ?").bind(subscription.endpoint).first<{ user_id: string }>();
  if (existing && existing.user_id !== user.id) throw new ApiError(409, "subscription_owned", "Abonnement déjà enregistré.");
  await env.DB.prepare(`INSERT INTO ticket_push_subscriptions (endpoint, user_id, p256dh, auth, created_at) VALUES (?, ?, ?, ?, ?)
    ON CONFLICT(endpoint) DO UPDATE SET p256dh = excluded.p256dh, auth = excluded.auth WHERE user_id = excluded.user_id`)
    .bind(subscription.endpoint, user.id, subscription.keys.p256dh, subscription.keys.auth, now()).run();
  return ok({ enabled: true });
}

/** Delivery failure never changes the already-created ticket. Payloads contain no support content. */
export async function notifyTicketAdmins(env: AskEnv, ticketId: string): Promise<void> {
  if (!env.VAPID_PUBLIC_KEY || !env.VAPID_PRIVATE_KEY) return;
  try {
    const { results } = await env.DB.prepare(`SELECT s.*, u.github_id FROM ticket_push_subscriptions s JOIN users u ON u.id = s.user_id`).all<PushRow>();
    await Promise.all(results.map(async (row) => {
      if (!isSuperAdmin(env, row.github_id) || !endpointAllowed(row.endpoint, env)) return;
      try {
        await sendPush({ endpoint: row.endpoint, keys: { p256dh: row.p256dh, auth: row.auth } }, {
          title: "Claake Code", body: "Un nouveau ticket est disponible.", ticketId, conversationId: null, workspaceId: null,
        }, { publicKey: env.VAPID_PUBLIC_KEY!, privateKey: env.VAPID_PRIVATE_KEY!, subject: env.VAPID_SUBJECT || "https://claakecode.com" });
      } catch (error) {
        if (error instanceof PushDeliveryError && (error.status === 404 || error.status === 410)) {
          await env.DB.prepare("DELETE FROM ticket_push_subscriptions WHERE endpoint = ? AND user_id = ?").bind(row.endpoint, row.user_id).run();
        }
        console.warn("ticket push delivery failed");
      }
    }));
  } catch { console.warn("ticket push delivery failed"); }
}
