-- Exécutions de pipelines (T-042/T-098).

CREATE TABLE executions (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    template_id     UUID NOT NULL REFERENCES templates(id) ON DELETE CASCADE,
    version_number  INT,
    user_id         UUID REFERENCES users(id) ON DELETE SET NULL,
    trigger_type    TEXT NOT NULL DEFAULT 'manual',
    mode            TEXT NOT NULL DEFAULT 'dev' CHECK (mode IN ('dev', 'prod')),
    status          TEXT NOT NULL DEFAULT 'queued'
                    CHECK (status IN ('queued', 'running', 'success', 'error', 'cancelled')),
    started_at      TIMESTAMPTZ,
    finished_at     TIMESTAMPTZ,
    duration_ms     BIGINT,
    rows_processed  BIGINT,
    bytes_processed BIGINT,
    error_message   TEXT,
    log_file_path   TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_executions_template ON executions(template_id, created_at DESC);
CREATE INDEX idx_executions_status ON executions(status) WHERE status IN ('queued', 'running');
