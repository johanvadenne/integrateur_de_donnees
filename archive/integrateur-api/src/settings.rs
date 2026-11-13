//! Settings hiérarchiques (T-032/T-033) : clés connues et fusion
//! instance → workspace → projet → pipeline.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

use crate::errors::AppError;

/// Clés prédéfinies (spec §16.3). Doit rester aligné avec le seed de la
/// migration `20260703000002_core_entities.sql`.
pub const KNOWN_KEYS: [&str; 10] = [
    "max_memory_mb",
    "max_execution_time_s",
    "default_log_verbosity",
    "default_on_error",
    "default_retry_count",
    "default_retry_delay_ms",
    "default_batch_size",
    "default_parallel_branches",
    "checkpoint_enabled",
    "data_preview_max_rows",
];

pub fn validate_key(key: &str) -> Result<(), AppError> {
    if KNOWN_KEYS.contains(&key) {
        Ok(())
    } else {
        Err(AppError::BadRequest(format!("paramètre inconnu : {key}")))
    }
}

/// Valeur effective d'un paramètre, avec l'origine de la valeur
/// (indication visuelle « héritée vs surchargée » de la spec §16.4).
#[derive(Debug, Serialize)]
pub struct EffectiveSetting {
    pub value: Value,
    pub source: &'static str,
}

/// Fusionne les niveaux dans l'ordre : le dernier niveau non vide gagne.
/// `levels` = [(nom_du_niveau, map clé → valeur)], du plus général au plus précis.
pub fn merge(
    levels: Vec<(&'static str, BTreeMap<String, Value>)>,
) -> BTreeMap<String, EffectiveSetting> {
    let mut out: BTreeMap<String, EffectiveSetting> = BTreeMap::new();
    for (source, map) in levels {
        for (key, value) in map {
            out.insert(key, EffectiveSetting { value, source });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn override_order() {
        let instance = BTreeMap::from([
            ("max_memory_mb".to_string(), json!(512)),
            ("default_on_error".to_string(), json!("stop")),
        ]);
        let workspace = BTreeMap::from([("max_memory_mb".to_string(), json!(1024))]);

        let merged = merge(vec![("instance", instance), ("workspace", workspace)]);
        assert_eq!(merged["max_memory_mb"].value, json!(1024));
        assert_eq!(merged["max_memory_mb"].source, "workspace");
        assert_eq!(merged["default_on_error"].source, "instance");
    }

    #[test]
    fn known_keys() {
        assert!(validate_key("max_memory_mb").is_ok());
        assert!(validate_key("inconnue").is_err());
    }
}
