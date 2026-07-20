-- Checkpoints d'exécution (T-072) : métadonnées — les données d'état vivent
-- dans DATA_DIR/checkpoints/ (volume partagé), gérées par le moteur.

CREATE TABLE checkpoints (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    execution_id   UUID NOT NULL REFERENCES executions(id) ON DELETE CASCADE,
    checkpoint_ref TEXT NOT NULL,   -- identifiant logique émis par le moteur
    node_id        TEXT NOT NULL,   -- dernier nœud couvert par le checkpoint
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_checkpoints_execution ON checkpoints(execution_id, created_at DESC);
