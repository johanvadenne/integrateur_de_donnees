-- Migration initiale (T-007) : extensions et table utilisateurs minimale.
-- Le schéma complet (organisations, workspaces, templates…) arrive aux Sprints 2-3
-- (T-013, T-015, T-017, T-019, T-024, T-026, T-032).

CREATE EXTENSION IF NOT EXISTS "pgcrypto";

CREATE TABLE users (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email         TEXT NOT NULL UNIQUE,
    password_hash TEXT,                 -- NULL pour les comptes OAuth
    display_name  TEXT NOT NULL,
    avatar_url    TEXT,
    locale        TEXT NOT NULL DEFAULT 'fr' CHECK (locale IN ('fr', 'en')),
    theme         TEXT NOT NULL DEFAULT 'light' CHECK (theme IN ('light', 'dark')),
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
