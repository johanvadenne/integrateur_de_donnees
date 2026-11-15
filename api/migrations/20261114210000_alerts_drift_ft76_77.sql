-- FT-76 alertes + FT-77 schema_drift / rétention

CREATE TABLE IF NOT EXISTS environment_alert_settings (
    environment_id      UUID PRIMARY KEY REFERENCES environments(id) ON DELETE CASCADE,
    enabled             BOOLEAN NOT NULL DEFAULT false,
    channel             TEXT NOT NULL DEFAULT 'webhook'
                        CHECK (channel IN ('webhook', 'slack')),
    webhook_url_enc     BYTEA,
    slack_connection_id UUID REFERENCES connections(id) ON DELETE SET NULL,
    slack_channel       TEXT,
    retention_days      INTEGER NOT NULL DEFAULT 30
                        CHECK (retention_days >= 1 AND retention_days <= 3650),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE executions
    ADD COLUMN IF NOT EXISTS schema_drift JSONB;

CREATE INDEX IF NOT EXISTS idx_executions_finished_at
    ON executions (finished_at)
    WHERE finished_at IS NOT NULL;
