-- ---------------------------------------------------------------------------
-- OAuth2 pour connecteurs de données (T-021 / lot 3E)
-- ---------------------------------------------------------------------------

-- Configuration de l'application OAuth par fournisseur (admin d'instance).
-- Le client_secret est chiffré (AES-256-GCM) comme les credentials de connexion.
CREATE TABLE oauth_providers (
    provider                TEXT PRIMARY KEY,        -- google, microsoft, reddit, …
    client_id               TEXT NOT NULL,
    client_secret_encrypted BYTEA,
    scopes                  TEXT,                    -- surcharge des scopes par défaut
    enabled                 BOOLEAN NOT NULL DEFAULT true,
    updated_at              TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Autorisations en cours (anti-CSRF + contexte porté entre start et callback).
-- Éphémère : purgée à l'usage et par TTL.
CREATE TABLE oauth_states (
    state           TEXT PRIMARY KEY,
    provider        TEXT NOT NULL,
    workspace_id    UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    user_id         UUID REFERENCES users(id) ON DELETE SET NULL,
    connection_name TEXT NOT NULL,
    scopes          TEXT NOT NULL,
    pkce_verifier   TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
