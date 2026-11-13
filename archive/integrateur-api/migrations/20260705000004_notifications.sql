-- Notifications (T-103/T-104) : configuration par template + inbox in-app.

CREATE TABLE notifications_config (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    template_id UUID NOT NULL REFERENCES templates(id) ON DELETE CASCADE,
    event_type  TEXT NOT NULL CHECK (event_type IN ('execution.success', 'execution.failure')),
    channels    JSONB NOT NULL DEFAULT '[]',   -- ["in_app", "email", "webhook"]
    config      JSONB NOT NULL DEFAULT '{}',   -- { email: {to:[…]}, webhook: {url, secret} }
    enabled     BOOLEAN NOT NULL DEFAULT true,
    created_by  UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_notif_config_template ON notifications_config(template_id) WHERE enabled;

CREATE TABLE notifications_inbox (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id    UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL,                 -- execution.success / execution.failure
    title      TEXT NOT NULL,
    message    TEXT NOT NULL,
    link       TEXT,                          -- ex. /templates/{id}
    read       BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_inbox_user ON notifications_inbox(user_id, read, created_at DESC);
