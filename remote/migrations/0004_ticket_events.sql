-- Live ticket events and admin ticket notifications. Tickets in 0003 remain the only ticket store.

-- One-use WebSocket upgrade tickets (60 s), hashed; bearer_hash lets a desktop logout close its sockets.
CREATE TABLE ticket_event_tokens (
  token_hash TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  bearer_hash TEXT NOT NULL,
  expires_at INTEGER NOT NULL
);
CREATE INDEX ticket_event_tokens_expiry ON ticket_event_tokens(expires_at);
CREATE INDEX ticket_event_tokens_bearer ON ticket_event_tokens(bearer_hash);

-- Web Push subscriptions an admin explicitly enabled for new tickets.
CREATE TABLE ticket_push_subscriptions (
  endpoint TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  p256dh TEXT NOT NULL,
  auth TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX ticket_push_owner ON ticket_push_subscriptions(user_id);
