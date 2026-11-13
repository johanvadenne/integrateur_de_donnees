-- Dernier test réussi/échoué d'une connexion (ux-analyse-2).
ALTER TABLE connections
    ADD COLUMN IF NOT EXISTS last_tested_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS last_test_ok BOOLEAN;
