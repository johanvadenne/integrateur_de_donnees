-- Triggers de pipelines (T-074 → T-078) : table unifiée pour les quatre types.

CREATE TABLE triggers (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    template_id   UUID NOT NULL REFERENCES templates(id) ON DELETE CASCADE,
    trigger_type  TEXT NOT NULL CHECK (trigger_type IN ('cron', 'webhook', 'file_watcher', 'db_listen')),
    enabled       BOOLEAN NOT NULL DEFAULT true,
    config        JSONB NOT NULL DEFAULT '{}',   -- expression cron, path/pattern, channel…
    webhook_path  TEXT UNIQUE,                   -- webhook : segment d'URL public
    secret_hash   TEXT,                          -- webhook : sha256 du secret (jamais le secret)
    next_run_at   TIMESTAMPTZ,                   -- cron : prochaine échéance (calculée)
    watermark     TIMESTAMPTZ,                   -- file_watcher : mtime max déjà traité
    last_fired_at TIMESTAMPTZ,
    created_by    UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_triggers_template ON triggers(template_id);
CREATE INDEX idx_triggers_cron_due ON triggers(next_run_at)
    WHERE trigger_type = 'cron' AND enabled;
CREATE INDEX idx_triggers_webhook ON triggers(webhook_path) WHERE webhook_path IS NOT NULL;
