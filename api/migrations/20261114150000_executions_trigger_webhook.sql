-- FT-36 — autoriser triggers webhook (+ schedule déjà listé)

ALTER TABLE executions DROP CONSTRAINT IF EXISTS executions_trigger_check;
ALTER TABLE executions
    ADD CONSTRAINT executions_trigger_check
    CHECK (trigger IN ('manual', 'api', 'schedule', 'webhook'));
