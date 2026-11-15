-- FT-38 — planifications CRON sur flux publiés

CREATE TABLE IF NOT EXISTS flow_schedules (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    flow_id         UUID NOT NULL REFERENCES flows(id) ON DELETE CASCADE,
    environment_id  UUID NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
    cron_expr       TEXT NOT NULL,
    enabled         BOOLEAN NOT NULL DEFAULT true,
    next_run_at     TIMESTAMPTZ,
    last_run_at     TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_by      UUID REFERENCES users(id) ON DELETE SET NULL,
    UNIQUE (flow_id)
);

CREATE INDEX IF NOT EXISTS idx_flow_schedules_next ON flow_schedules(enabled, next_run_at)
    WHERE enabled = true;
