-- FT-53 — HMAC multi-algo, header signature configurable, journal ingest

ALTER TABLE flow_webhooks
    ADD COLUMN IF NOT EXISTS hmac_algo TEXT NOT NULL DEFAULT 'sha256';

ALTER TABLE flow_webhooks
    ADD COLUMN IF NOT EXISTS signature_header TEXT NOT NULL DEFAULT 'X-BorderFlow-Signature';

ALTER TABLE flow_webhooks
    DROP CONSTRAINT IF EXISTS flow_webhooks_hmac_algo_check;

ALTER TABLE flow_webhooks
    ADD CONSTRAINT flow_webhooks_hmac_algo_check
    CHECK (hmac_algo IN ('sha256', 'sha1', 'sha512'));

CREATE TABLE IF NOT EXISTS webhook_ingest_events (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    hook_id         UUID NOT NULL REFERENCES flow_webhooks(id) ON DELETE CASCADE,
    environment_id  UUID NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
    ok              BOOLEAN NOT NULL,
    reason          TEXT NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_webhook_ingest_events_env_time
    ON webhook_ingest_events (environment_id, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_webhook_ingest_events_hook
    ON webhook_ingest_events (hook_id, created_at DESC);