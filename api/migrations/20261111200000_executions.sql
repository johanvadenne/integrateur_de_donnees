-- Exécutions persistées (FT-07 v0)

CREATE TABLE executions (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    flow_id         UUID NOT NULL REFERENCES flows(id) ON DELETE CASCADE,
    environment_id  UUID NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
    status          TEXT NOT NULL
                    CHECK (status IN ('queued', 'running', 'succeeded', 'failed', 'cancelled')),
    trigger         TEXT NOT NULL DEFAULT 'manual'
                    CHECK (trigger IN ('manual', 'api', 'schedule')),
    started_at      TIMESTAMPTZ,
    finished_at     TIMESTAMPTZ,
    error_summary   TEXT,
    created_by      UUID REFERENCES users(id) ON DELETE SET NULL,
    params          JSONB NOT NULL DEFAULT '{}'::jsonb,
    log_tree        JSONB NOT NULL DEFAULT '{"nodes":[]}'::jsonb,
    rows_read       INTEGER NOT NULL DEFAULT 0,
    rows_written    INTEGER NOT NULL DEFAULT 0,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_executions_flow_created ON executions (flow_id, created_at DESC);
CREATE INDEX idx_executions_env_created ON executions (environment_id, created_at DESC);
CREATE INDEX idx_executions_status ON executions (status);
