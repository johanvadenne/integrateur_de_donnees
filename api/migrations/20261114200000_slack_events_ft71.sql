-- FT-71 — Slack Events inbound apps
-- FT-71/72 — trigger slack_events + kafka_dedupe store optionnel en mémoire (pas de table)

CREATE TABLE IF NOT EXISTS slack_event_apps (
    id                   UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    flow_id              UUID NOT NULL REFERENCES flows(id) ON DELETE CASCADE,
    environment_id       UUID NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
    signing_secret_enc   BYTEA NOT NULL,
    enabled              BOOLEAN NOT NULL DEFAULT true,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_by           UUID REFERENCES users(id) ON DELETE SET NULL,
    UNIQUE (flow_id)
);

CREATE INDEX IF NOT EXISTS idx_slack_event_apps_flow ON slack_event_apps(flow_id);

ALTER TABLE executions DROP CONSTRAINT IF EXISTS executions_trigger_check;
ALTER TABLE executions
    ADD CONSTRAINT executions_trigger_check
    CHECK (trigger IN ('manual', 'api', 'schedule', 'webhook', 'slack_events'));
