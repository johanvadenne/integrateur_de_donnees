-- Publication API (retour test) : le chemin d'un webhook peut être choisi
-- (URL stable /api/hooks/<slug>) → unicité garantie en base.

DROP INDEX IF EXISTS idx_triggers_webhook;
CREATE UNIQUE INDEX idx_triggers_webhook ON triggers(webhook_path)
    WHERE webhook_path IS NOT NULL;
