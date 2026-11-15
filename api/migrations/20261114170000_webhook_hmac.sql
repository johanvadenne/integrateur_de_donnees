-- FT-45 — HMAC + auth_mode sur webhooks

ALTER TABLE flow_webhooks
    ADD COLUMN IF NOT EXISTS auth_mode TEXT NOT NULL DEFAULT 'secret';

ALTER TABLE flow_webhooks
    ADD COLUMN IF NOT EXISTS signing_secret_enc BYTEA;
