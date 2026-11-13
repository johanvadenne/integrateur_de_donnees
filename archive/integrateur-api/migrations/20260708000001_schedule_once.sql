-- Phase 6 (planification) : exécutions ponctuelles « one-off ».
-- Étend le type de trigger et l'index d'échéance pour couvrir 'once'.

ALTER TABLE triggers DROP CONSTRAINT triggers_trigger_type_check;
ALTER TABLE triggers ADD CONSTRAINT triggers_trigger_type_check
    CHECK (trigger_type IN ('cron', 'once', 'webhook', 'file_watcher', 'db_listen'));

-- Le scheduler interroge next_run_at pour cron ET once.
DROP INDEX IF EXISTS idx_triggers_cron_due;
CREATE INDEX idx_triggers_cron_due ON triggers(next_run_at)
    WHERE trigger_type IN ('cron', 'once') AND enabled;
