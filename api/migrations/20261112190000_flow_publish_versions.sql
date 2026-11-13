-- Publish + versions immuables (FT-04 / FT-24 P4)

ALTER TABLE flows
    ADD COLUMN IF NOT EXISTS published BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS published_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS published_version INT;

CREATE TABLE IF NOT EXISTS flow_versions (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    flow_id      UUID NOT NULL REFERENCES flows(id) ON DELETE CASCADE,
    version      INT NOT NULL,
    graph        JSONB NOT NULL,
    message      TEXT NOT NULL DEFAULT '',
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_by   UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    UNIQUE (flow_id, version)
);

CREATE INDEX IF NOT EXISTS idx_flow_versions_flow ON flow_versions(flow_id, version DESC);
