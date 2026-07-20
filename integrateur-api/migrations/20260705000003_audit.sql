-- Audit trail (T-099) : journal des actions utilisateur, consultable par
-- workspace (conformité / RGPD, spec §15.5).

CREATE TABLE audit_log (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id  UUID REFERENCES workspaces(id) ON DELETE CASCADE,  -- NULL = hors workspace (orga…)
    user_id       UUID REFERENCES users(id) ON DELETE SET NULL,
    action        TEXT NOT NULL,        -- create / update / delete / execute / cancel / resume / toggle / install…
    resource_type TEXT NOT NULL,        -- template / connection / plugin / trigger / execution / project…
    resource_id   TEXT,
    details       JSONB NOT NULL DEFAULT '{}',
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_audit_workspace ON audit_log(workspace_id, created_at DESC);
