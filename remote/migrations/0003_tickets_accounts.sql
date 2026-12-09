-- Desktop sign-in (one-time codes, Bearer tokens) and support tickets.
CREATE TABLE desktop_codes (
  code_hash TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  expires_at INTEGER NOT NULL
);

CREATE TABLE desktop_tokens (
  token_hash TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  expires_at INTEGER NOT NULL
);

-- user_id is set for account tickets; device_id, ip_hash and access_key_hash for anonymous ones.
CREATE TABLE tickets (
  id TEXT PRIMARY KEY,
  user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
  device_id TEXT,
  ip_hash TEXT,
  access_key_hash TEXT,
  kind TEXT NOT NULL,
  description TEXT NOT NULL,
  app_version TEXT NOT NULL,
  os TEXT NOT NULL,
  logs TEXT,
  status TEXT NOT NULL DEFAULT 'new',
  fixed_in_version TEXT,
  fix_branch TEXT,
  messaging_enabled INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX tickets_user ON tickets(user_id, created_at);
CREATE INDEX tickets_device ON tickets(device_id, created_at);
CREATE INDEX tickets_ip ON tickets(ip_hash, created_at);
CREATE INDEX tickets_status ON tickets(status, created_at);

-- Screenshots in base64 (at most 1 MB each before encoding, so one row each).
CREATE TABLE ticket_attachments (
  id TEXT PRIMARY KEY,
  ticket_id TEXT NOT NULL REFERENCES tickets(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  media_type TEXT NOT NULL,
  data TEXT NOT NULL
);
CREATE INDEX ticket_attachments_ticket ON ticket_attachments(ticket_id);

CREATE TABLE ticket_messages (
  id TEXT PRIMARY KEY,
  ticket_id TEXT NOT NULL REFERENCES tickets(id) ON DELETE CASCADE,
  sender TEXT NOT NULL,
  text TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX ticket_messages_ticket ON ticket_messages(ticket_id, created_at);
