//! Plugins WASM (T-070) : exécution sandboxée des transformers tiers.
//!
//! Un nœud `plugin/<nom>` référence un plugin installé dans le workspace.
//! L'API valide le manifest à l'installation (T-068/T-069) et injecte
//! `nom → chemin du module` (relatif à DATA_DIR) dans ExecuteRequest.plugins.
//!
//! Interface `transformer/v1` (identique au contrat des scripts) :
//! stdin `{ "config": {…}, "input": […] }` → stdout JSON (tableau de lignes).
//! Même isolation : WASI stdio uniquement, fuel, limite mémoire.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use serde_json::{json, Value};

use crate::nodes::{Batch, NodeEnv, Outputs};
use crate::scripts::{execute_wasi, load_runtime, ScriptRuntime};

struct CachedModule {
    mtime: SystemTime,
    len: u64,
    runtime: Arc<ScriptRuntime>,
}

/// Modules compilés, invalidés si le fichier change (réinstallation).
static MODULE_CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedModule>>> = OnceLock::new();

/// Exécute le nœud `plugin/<nom>`.
pub async fn run_plugin(
    node_type: &str,
    config: &Value,
    rows: Batch,
    env: &NodeEnv,
) -> anyhow::Result<Outputs> {
    let name = node_type.strip_prefix("plugin/").unwrap_or(node_type);
    let relative = env
        .plugins
        .get(name)
        .ok_or_else(|| anyhow::anyhow!("plugin « {name} » non installé dans ce workspace"))?;

    // Chemin confiné à DATA_DIR (même règle que les connecteurs fichiers)
    let rel_path = Path::new(relative);
    if rel_path.is_absolute()
        || rel_path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        anyhow::bail!("chemin de plugin refusé : {relative}");
    }
    let path = Path::new(&env.data_dir).join(rel_path);

    let runtime = cached_module(&path)?;
    let request = json!({ "config": config, "input": rows }).to_string();
    let max_memory_mb = env.max_memory_mb;

    let output =
        tokio::task::spawn_blocking(move || execute_wasi(&runtime, request, max_memory_mb))
            .await
            .map_err(|e| anyhow::anyhow!("tâche plugin : {e}"))??;

    let out_rows = match output {
        Value::Array(items) => items,
        Value::Null => Vec::new(),
        other => vec![other],
    };
    Ok(HashMap::from([("output".to_string(), out_rows)]))
}

fn cached_module(path: &Path) -> anyhow::Result<Arc<ScriptRuntime>> {
    let meta = std::fs::metadata(path)
        .map_err(|e| anyhow::anyhow!("module plugin introuvable ({}) : {e}", path.display()))?;
    let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    let len = meta.len();

    let cache = MODULE_CACHE.get_or_init(Default::default);
    let mut guard = cache.lock().expect("mutex sain");
    if let Some(cached) = guard.get(path) {
        if cached.mtime == mtime && cached.len == len {
            return Ok(cached.runtime.clone());
        }
    }
    let runtime = Arc::new(load_runtime(path)?);
    guard.insert(
        path.to_path_buf(),
        CachedModule {
            mtime,
            len,
            runtime: runtime.clone(),
        },
    );
    Ok(runtime)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nécessite le plugin d'exemple compilé (fait par la CI ; sinon sauté).
    fn example_plugin() -> Option<String> {
        let path = "guests/plugin-example/target/wasm32-wasip1/release/plugin-example.wasm";
        std::path::Path::new(path)
            .exists()
            .then(|| path.to_string())
    }

    fn env_with_plugin(path: &str) -> NodeEnv {
        NodeEnv {
            parallelism: 4,
            data_dir: ".".into(),
            max_memory_mb: 128,
            js_runtime_wasm: String::new(),
            py_runtime_wasm: String::new(),
            connections: Arc::new(HashMap::new()),
            plugins: Arc::new(HashMap::from([("uppercase".to_string(), path.to_string())])),
            sub_templates: Arc::new(HashMap::new()),
            variables: Arc::new(HashMap::new()),
            upstream_input: Arc::new(Vec::new()),
            depth: 0,
        dry_run: false,
        }
    }

    #[tokio::test]
    async fn plugin_transforms_rows() {
        let Some(path) = example_plugin() else {
            eprintln!("plugin-example.wasm absent : test sauté");
            return;
        };
        let env = env_with_plugin(&path);
        let rows = vec![json!({ "nom": "ada" }), json!({ "nom": "tim" })];
        let out = run_plugin("plugin/uppercase", &json!({ "field": "nom" }), rows, &env)
            .await
            .unwrap();
        assert_eq!(out["output"][0]["nom"], "ADA");
        assert_eq!(out["output"][1]["nom"], "TIM");
    }

    #[tokio::test]
    async fn plugin_error_is_reported() {
        let Some(path) = example_plugin() else {
            eprintln!("plugin-example.wasm absent : test sauté");
            return;
        };
        let env = env_with_plugin(&path);
        // config.field manquant → le plugin sort en erreur propre
        let err = run_plugin("plugin/uppercase", &json!({}), vec![], &env)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("config.field"), "{err}");
    }

    #[tokio::test]
    async fn unknown_plugin_fails() {
        let env = env_with_plugin("nimporte.wasm");
        let err = run_plugin("plugin/absent", &json!({}), vec![], &env)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("non installé"), "{err}");
    }

    #[tokio::test]
    async fn path_traversal_refused() {
        let env = NodeEnv {
            plugins: Arc::new(HashMap::from([(
                "evil".to_string(),
                "../../../secret.wasm".to_string(),
            )])),
            ..env_with_plugin("x")
        };
        let err = run_plugin("plugin/evil", &json!({}), vec![], &env)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("refusé"), "{err}");
    }
}
