-- Plugins WASM installés par workspace (T-069).

CREATE TABLE plugins (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    version      TEXT NOT NULL,
    plugin_type  TEXT NOT NULL CHECK (plugin_type IN ('transformer', 'connector')),
    interface    TEXT NOT NULL,
    manifest     JSONB NOT NULL,
    wasm_path    TEXT NOT NULL,               -- relatif à DATA_DIR (volume partagé API/moteur)
    icon_path    TEXT,
    installed_by UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (workspace_id, name)
);
CREATE INDEX idx_plugins_workspace ON plugins(workspace_id);
