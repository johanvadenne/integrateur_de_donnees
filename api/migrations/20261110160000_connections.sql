-- Connexions d'environnement (FT-03) — secrets chiffrés, jamais en clair.

CREATE TABLE connections (
    id UUID PRIMARY KEY,
    environment_id UUID NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    connector_type TEXT NOT NULL,
    config JSONB NOT NULL DEFAULT '{}'::jsonb,
    credentials_encrypted BYTEA,
    created_by UUID REFERENCES users (id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_tested_at TIMESTAMPTZ,
    last_test_ok BOOLEAN,
    CONSTRAINT connections_env_name_unique UNIQUE (environment_id, name),
    CONSTRAINT connections_type_check CHECK (connector_type IN ('ftp', 'sftp'))
);

CREATE INDEX idx_connections_environment ON connections (environment_id);
