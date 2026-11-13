-- Triggers connecteurs : nouveaux fichiers (FTP/SFTP/Drive), courriels
-- (IMAP/Gmail), messages (Telegram/Discord) par polling avec curseur.

ALTER TABLE triggers DROP CONSTRAINT triggers_trigger_type_check;
ALTER TABLE triggers ADD CONSTRAINT triggers_trigger_type_check
    CHECK (trigger_type IN ('cron', 'once', 'webhook', 'file_watcher', 'db_listen', 'connector_watch'));

-- Curseur opaque du polling (dernier UID IMAP, update_id Telegram, mtime…),
-- géré par le moteur ; NULL = premier poll (initialisation sans déclenchement).
-- (`cursor` est un mot réservé SQL → poll_cursor.)
ALTER TABLE triggers ADD COLUMN poll_cursor TEXT;

-- Le scheduler sélectionne les connector_watch dus via next_run_at.
DROP INDEX IF EXISTS idx_triggers_cron_due;
CREATE INDEX idx_triggers_cron_due ON triggers(next_run_at)
    WHERE trigger_type IN ('cron', 'once', 'connector_watch') AND enabled;
