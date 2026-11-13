-- FT-09 : grants sur connexions + détection reuse refresh (famille).

ALTER TABLE resource_grants
  DROP CONSTRAINT IF EXISTS resource_grants_kind_check;

ALTER TABLE resource_grants
  ADD CONSTRAINT resource_grants_kind_check
  CHECK (kind IN ('branch', 'project', 'folder', 'connection'));

-- Backfill : membres existants gardent accès aux connexions déjà créées.
INSERT INTO resource_grants (environment_id, user_id, kind, resource_id, can_read, can_write)
SELECT c.environment_id, m.user_id, 'connection', c.id, true, true
FROM connections c
JOIN environment_members m ON m.environment_id = c.environment_id
WHERE m.role = 'member'
ON CONFLICT DO NOTHING;

ALTER TABLE refresh_tokens
  ADD COLUMN IF NOT EXISTS family_id UUID NOT NULL DEFAULT gen_random_uuid();

CREATE TABLE IF NOT EXISTS refresh_token_reuse (
    token_hash TEXT PRIMARY KEY,
    user_id    UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    family_id  UUID NOT NULL,
    seen_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_refresh_reuse_family ON refresh_token_reuse(family_id);
CREATE INDEX IF NOT EXISTS idx_refresh_tokens_family ON refresh_tokens(family_id);
