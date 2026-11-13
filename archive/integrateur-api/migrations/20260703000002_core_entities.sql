-- Entités métier (Sprint 3) : organisations, workspaces, projets,
-- connexions, templates + versionnement, settings hiérarchiques.

-- Admin d'instance (gère les settings globaux, T-107)
ALTER TABLE users ADD COLUMN is_admin BOOLEAN NOT NULL DEFAULT false;

-- ---------------------------------------------------------------------------
-- Organisations (T-013)
-- ---------------------------------------------------------------------------
CREATE TABLE organizations (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name       TEXT NOT NULL,
    slug       TEXT NOT NULL UNIQUE,
    owner_id   UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE user_organizations (
    user_id         UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    role            TEXT NOT NULL CHECK (role IN ('owner', 'admin', 'member')),
    joined_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, organization_id)
);
CREATE INDEX idx_user_organizations_org ON user_organizations(organization_id);

-- ---------------------------------------------------------------------------
-- Workspaces (T-015)
-- ---------------------------------------------------------------------------
CREATE TABLE workspaces (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name            TEXT NOT NULL,
    slug            TEXT NOT NULL,
    organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (organization_id, slug)
);

CREATE TABLE user_workspaces (
    user_id      UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    role         TEXT NOT NULL CHECK (role IN ('admin', 'editor', 'viewer')),
    joined_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, workspace_id)
);
CREATE INDEX idx_user_workspaces_ws ON user_workspaces(workspace_id);

-- ---------------------------------------------------------------------------
-- Projets (T-017)
-- ---------------------------------------------------------------------------
CREATE TABLE projects (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name         TEXT NOT NULL,
    description  TEXT,
    workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    tags         JSONB NOT NULL DEFAULT '[]',
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_projects_workspace ON projects(workspace_id);

-- ---------------------------------------------------------------------------
-- Connexions aux sources de données (T-024)
-- ---------------------------------------------------------------------------
CREATE TABLE connections (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id          UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name                  TEXT NOT NULL,
    connector_type        TEXT NOT NULL,
    config                JSONB NOT NULL DEFAULT '{}',   -- partie non secrète
    credentials_encrypted BYTEA,                          -- AES-256-GCM (nonce ∥ ciphertext)
    capabilities          TEXT NOT NULL DEFAULT 'both' CHECK (capabilities IN ('read', 'write', 'both')),
    created_by            UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (workspace_id, name)
);

-- ---------------------------------------------------------------------------
-- Templates et versionnement (T-026)
-- ---------------------------------------------------------------------------
CREATE TABLE templates (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name            TEXT NOT NULL,
    description     TEXT,
    project_id      UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    owner_id        UUID REFERENCES users(id) ON DELETE SET NULL,
    current_version INT NOT NULL DEFAULT 0,
    tags            JSONB NOT NULL DEFAULT '[]',
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at      TIMESTAMPTZ                        -- soft delete (T-027)
);
CREATE INDEX idx_templates_project ON templates(project_id);

CREATE TABLE template_versions (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    template_id    UUID NOT NULL REFERENCES templates(id) ON DELETE CASCADE,
    version_number INT NOT NULL,
    schema_version TEXT NOT NULL DEFAULT '1.0',
    content        JSONB NOT NULL,
    commit_message TEXT,
    author_id      UUID REFERENCES users(id) ON DELETE SET NULL,
    hash_sha256    TEXT NOT NULL,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (template_id, version_number)
);

CREATE TABLE template_permissions (
    template_id UUID NOT NULL REFERENCES templates(id) ON DELETE CASCADE,
    user_id     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    permission  TEXT NOT NULL CHECK (permission IN ('owner', 'editor', 'viewer')),
    PRIMARY KEY (template_id, user_id)
);

-- ---------------------------------------------------------------------------
-- Settings hiérarchiques (T-032)
-- ---------------------------------------------------------------------------
CREATE TABLE settings_instance (
    key   TEXT PRIMARY KEY,
    value JSONB NOT NULL
);

CREATE TABLE settings_workspace (
    workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    key          TEXT NOT NULL,
    value        JSONB NOT NULL,
    PRIMARY KEY (workspace_id, key)
);

CREATE TABLE settings_project (
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    key        TEXT NOT NULL,
    value      JSONB NOT NULL,
    PRIMARY KEY (project_id, key)
);

CREATE TABLE settings_pipeline (
    template_id UUID NOT NULL REFERENCES templates(id) ON DELETE CASCADE,
    key         TEXT NOT NULL,
    value       JSONB NOT NULL,
    PRIMARY KEY (template_id, key)
);

-- Défauts de l'instance (spec §16.3)
INSERT INTO settings_instance (key, value) VALUES
    ('max_memory_mb',            '512'),
    ('max_execution_time_s',     '3600'),
    ('default_log_verbosity',    '"info"'),
    ('default_on_error',         '"stop"'),
    ('default_retry_count',      '0'),
    ('default_retry_delay_ms',   '1000'),
    ('default_batch_size',       '1000'),
    ('default_parallel_branches','4'),
    ('checkpoint_enabled',       'true'),
    ('data_preview_max_rows',    '100');
