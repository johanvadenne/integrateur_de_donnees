//! Checkpointing (T-072) : instantané de l'état de l'orchestrateur après
//! chaque nœud réussi, pour reprise après échec (T-073).
//!
//! Stockage : `DATA_DIR/checkpoints/{execution_id}.json` (volume partagé
//! avec l'API, qui trace les métadonnées en base). Écriture atomique
//! (fichier temporaire puis rename) pour ne jamais laisser un checkpoint
//! corrompu. Supprimé quand le pipeline se termine avec succès.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::nodes::Batch;

/// État sérialisé de l'orchestrateur.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Checkpoint {
    /// Nœuds terminés avec succès (leurs sorties sont déjà routées)
    pub completed: HashSet<String>,
    /// Entrées en attente par nœud puis par port
    pub pending_inputs: HashMap<String, HashMap<String, Batch>>,
    /// Dépendances restantes par nœud
    pub remaining: HashMap<String, usize>,
    /// Dernier nœud checkpointé (informatif)
    pub last_node: String,
}

pub fn path_for(data_dir: &str, execution_id: &str) -> PathBuf {
    // execution_id vient de l'API (UUID) : on neutralise tout caractère de chemin
    let safe: String = execution_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    Path::new(data_dir)
        .join("checkpoints")
        .join(format!("{safe}.json"))
}

/// Écrit le checkpoint de façon atomique.
pub fn save(data_dir: &str, execution_id: &str, checkpoint: &Checkpoint) -> anyhow::Result<()> {
    let path = path_for(data_dir, execution_id);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(checkpoint)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// Charge le dernier checkpoint s'il existe.
pub fn load(data_dir: &str, execution_id: &str) -> Option<Checkpoint> {
    let path = path_for(data_dir, execution_id);
    let bytes = std::fs::read(&path).ok()?;
    match serde_json::from_slice(&bytes) {
        Ok(checkpoint) => Some(checkpoint),
        Err(e) => {
            tracing::warn!(
                "checkpoint illisible ({}) : {e} — reprise from scratch",
                path.display()
            );
            None
        }
    }
}

pub fn delete(data_dir: &str, execution_id: &str) {
    let _ = std::fs::remove_file(path_for(data_dir, execution_id));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_dir() -> String {
        let dir = std::env::temp_dir().join(format!("ckpt-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.to_string_lossy().into_owned()
    }

    #[test]
    fn round_trip_and_delete() {
        let dir = temp_dir();
        let mut checkpoint = Checkpoint::default();
        checkpoint.completed.insert("src".into());
        checkpoint
            .pending_inputs
            .entry("next".into())
            .or_default()
            .insert("input".into(), vec![json!({ "a": 1 })]);
        checkpoint.remaining.insert("next".into(), 0);
        checkpoint.last_node = "src".into();

        save(&dir, "exec-1", &checkpoint).unwrap();
        let loaded = load(&dir, "exec-1").expect("checkpoint présent");
        assert!(loaded.completed.contains("src"));
        assert_eq!(loaded.pending_inputs["next"]["input"][0]["a"], 1);

        delete(&dir, "exec-1");
        assert!(load(&dir, "exec-1").is_none());
    }

    #[test]
    fn missing_or_corrupt_is_none() {
        let dir = temp_dir();
        assert!(load(&dir, "absent").is_none());
        let path = path_for(&dir, "corrompu");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"pas du json").unwrap();
        assert!(load(&dir, "corrompu").is_none());
    }

    #[test]
    fn path_is_sanitized() {
        let path = path_for("/data", "../../evil");
        assert!(path.to_string_lossy().contains("_____evil"));
    }
}
