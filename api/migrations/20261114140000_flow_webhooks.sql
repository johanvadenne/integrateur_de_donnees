-- FT-34 — webhooks inbound sur flux publiés

CREATE TABLE IF NOT EXISTS flow_webhooks (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    flow_id         UUID NOT NULL REFERENCES flows(id) ON DELETE CASCADE,
    environment_id  UUID NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
    secret_hash     TEXT NOT NULL,
    enabled         BOOLEAN NOT NULL DEFAULT true,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_by      UUID REFERENCES users(id) ON DELETE SET NULL,
    UNIQUE (flow_id)
);

CREATE INDEX IF NOT EXISTS idx_flow_webhooks_flow ON flow_webhooks(flow_id);
