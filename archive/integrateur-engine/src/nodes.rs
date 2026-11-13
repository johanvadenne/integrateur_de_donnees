//! Nœuds d'exécution (T-043→T-047, T-050→T-058, T-061+).
//!
//! Chaque nœud reçoit ses entrées par port et produit des sorties par port.
//! Le mode de transit v1 est batch (Vec de lignes JSON) ; le streaming
//! ligne à ligne arrivera avec les connecteurs BDD.

use std::collections::HashMap;

use serde_json::Value;

use crate::expr;
use crate::{connectors, parsers, transform};

pub type Batch = Vec<Value>;
pub type Outputs = HashMap<String, Batch>;

/// Environnement d'exécution passé à chaque nœud.
#[derive(Clone)]
pub struct NodeEnv {
    pub parallelism: u32,
    pub data_dir: String,
    pub max_memory_mb: u64,
    pub js_runtime_wasm: String,
    pub py_runtime_wasm: String,
    /// Connexions du workspace résolues par l'API (connection_id → JSON)
    pub connections: std::sync::Arc<HashMap<String, Value>>,
    /// Plugins WASM du workspace (nom → chemin relatif à DATA_DIR)
    pub plugins: std::sync::Arc<HashMap<String, String>>,
    /// Sous-pipelines résolus par l'API (template_id → template_json) (T-048)
    pub sub_templates: std::sync::Arc<HashMap<String, String>>,
    /// Variables du pipeline (pour les sous-pipelines exécutés récursivement)
    pub variables: std::sync::Arc<HashMap<String, String>>,
    /// Lignes injectées par le parent, émises par `input/upstream`
    pub upstream_input: std::sync::Arc<Batch>,
    /// Profondeur d'imbrication (garde anti-récursion infinie)
    pub depth: u32,
    /// Mode test (retour test 04) : les connecteurs en écriture ne modifient
    /// rien — ils laissent passer leurs lignes d'entrée telles quelles.
    pub dry_run: bool,
}

/// Un nœud connecteur qui écrit dans une destination externe ? (dispatch du
/// dry-run et des logs de test). `file_write` écrit toujours ; les connecteurs
/// tabulaires écrivent quand `operation == "write"`.
pub fn is_write_connector(node_type: &str, config: &Value) -> bool {
    node_type == "connector/file_write"
        || (node_type.starts_with("connector/")
            && config.get("operation").and_then(Value::as_str) == Some("write"))
}

/// Exécute un nœud. `config` a déjà les variables résolues.
pub async fn execute(
    node_type: &str,
    config: &Value,
    inputs: &HashMap<String, Batch>,
    env: &NodeEnv,
) -> anyhow::Result<Outputs> {
    // Mapping d'écriture (retour test 03) : colonnes ← champ / constante,
    // appliqué avant le connecteur — agnostique du type de destination.
    let mapped;
    let inputs = if node_type.starts_with("connector/") && write_mapping(config).is_some() {
        mapped = HashMap::from([(
            "input".to_string(),
            apply_write_mapping(config, main_input(inputs))?,
        )]);
        &mapped
    } else {
        inputs
    };
    // Mode test (retour test 06) : les requêtes libres autour du nœud
    // (`pre_sql`/`post_sql`) et le vidage de table modifient la base — on les
    // retire du dry-run, y compris sur un nœud en lecture.
    let sandboxed;
    let config = if env.dry_run
        && node_type.starts_with("connector/")
        && ["pre_sql", "post_sql", "truncate"]
            .iter()
            .any(|key| config.get(key).is_some())
    {
        let mut copy = config.clone();
        if let Some(object) = copy.as_object_mut() {
            object.remove("pre_sql");
            object.remove("post_sql");
            object.remove("truncate");
        }
        sandboxed = copy;
        &sandboxed
    } else {
        config
    };

    // Mode test (retour test 04) : une écriture ne modifie rien, les lignes
    // passent telles quelles (le log « écriture simulée » est émis par
    // l'orchestrateur, qui a l'émetteur d'événements).
    if env.dry_run && is_write_connector(node_type, config) {
        return Ok(single("output", main_input(inputs)));
    }
    match node_type {
        // Sources de test
        "input/inline" => inline_input(config),
        // Sous-pipelines (T-048)
        "input/upstream" => Ok(single("output", env.upstream_input.as_ref().clone())),
        "pipeline/call" => sub_pipeline(config, main_input(inputs), env).await,
        // Contrôle de flux (T-043 → T-047)
        "control/if_else" => if_else(config, main_input(inputs)),
        "control/switch" => switch(config, main_input(inputs)),
        "control/wait" => wait(config, main_input(inputs)).await,
        "control/foreach" => foreach(config, main_input(inputs), env.parallelism),
        // Transformations (T-050 → T-055)
        "transform/passthrough" => Ok(single("output", main_input(inputs))),
        "transform/filter" => transform::filter(config, main_input(inputs)),
        "transform/map" => transform::map(config, main_input(inputs)),
        "transform/join" => transform::join(config, inputs),
        "transform/aggregate" => transform::aggregate(config, main_input(inputs)),
        "transform/sort" => transform::sort(config, main_input(inputs)),
        "transform/deduplicate" => transform::deduplicate(config, main_input(inputs)),
        // Parsers (T-058/T-059/T-060)
        "parser/json" => parsers::json_node(config, main_input(inputs)),
        "parser/csv" => parsers::csv_node(config, main_input(inputs)),
        "parser/xml" => parsers::xml_node(config, main_input(inputs)),
        "parser/html" => parsers::html_node(config, main_input(inputs)),
        "parser/yaml" => parsers::yaml_node(config, main_input(inputs)),
        "parser/toml" => parsers::toml_node(config, main_input(inputs)),
        // Connecteurs (T-061/T-062/T-067)
        "connector/file_read" => connectors::file_read(config, &env.data_dir).await,
        "connector/file_write" => {
            connectors::file_write(config, &env.data_dir, main_input(inputs)).await
        }
        "connector/http_request" => connectors::http_request(config).await,
        "connector/postgresql" => {
            connectors::postgresql(config, main_input(inputs), &env.connections).await
        }
        "connector/sqlite" => {
            connectors::sql::sqlite(config, main_input(inputs), &env.connections, &env.data_dir)
                .await
        }
        "connector/mysql" => {
            connectors::sql::mysql(config, main_input(inputs), &env.connections).await
        }
        "connector/mongodb" => {
            connectors::mongo::mongodb(config, main_input(inputs), &env.connections).await
        }
        "connector/redis" => {
            connectors::redis::redis(config, main_input(inputs), &env.connections).await
        }
        "connector/sqlserver" => {
            connectors::mssql::sqlserver(config, main_input(inputs), &env.connections).await
        }
        "connector/graphql" => {
            connectors::rest::graphql(config, main_input(inputs), &env.connections).await
        }
        "connector/airtable" => {
            connectors::rest::airtable(config, main_input(inputs), &env.connections).await
        }
        "connector/supabase" => {
            connectors::rest::supabase(config, main_input(inputs), &env.connections).await
        }
        "connector/baserow" => {
            connectors::rest::baserow(config, main_input(inputs), &env.connections).await
        }
        "connector/nocodb" => {
            connectors::rest::nocodb(config, main_input(inputs), &env.connections).await
        }
        "connector/snowflake" => {
            connectors::rest::snowflake(config, main_input(inputs), &env.connections).await
        }
        "connector/ftp" => connectors::ftp::ftp(config, main_input(inputs), &env.connections).await,
        "connector/sftp" => {
            connectors::sftp::sftp(config, main_input(inputs), &env.connections).await
        }
        "connector/telegram" => {
            connectors::rest::telegram(config, main_input(inputs), &env.connections).await
        }
        "connector/discord" => {
            connectors::rest::discord(config, main_input(inputs), &env.connections).await
        }
        "connector/imap" => {
            connectors::mail::imap(config, main_input(inputs), &env.connections).await
        }
        "connector/google_sheets" => {
            connectors::google::sheets(config, main_input(inputs), &env.connections).await
        }
        "connector/google_drive" => {
            connectors::google::drive(config, main_input(inputs), &env.connections).await
        }
        "connector/gmail" => {
            connectors::google::gmail(config, main_input(inputs), &env.connections).await
        }
        "connector/ms_excel" => {
            connectors::microsoft::excel(config, main_input(inputs), &env.connections).await
        }
        "connector/ms_outlook" => {
            connectors::microsoft::outlook(config, main_input(inputs), &env.connections).await
        }
        "connector/ms_teams" => {
            connectors::microsoft::teams(config, main_input(inputs), &env.connections).await
        }
        "connector/reddit" => {
            connectors::rest::reddit(config, main_input(inputs), &env.connections).await
        }
        "connector/oauth_request" => {
            connectors::rest::oauth_request(config, main_input(inputs), &env.connections).await
        }
        // Scripts sandboxés WASM (T-056/T-057)
        "script/javascript" => {
            crate::scripts::javascript(
                config,
                main_input(inputs),
                env.max_memory_mb,
                env.js_runtime_wasm.clone(),
            )
            .await
        }
        "script/python" => {
            crate::scripts::python(
                config,
                main_input(inputs),
                env.max_memory_mb,
                env.py_runtime_wasm.clone(),
            )
            .await
        }
        // Plugins WASM tiers (T-070)
        plugin if plugin.starts_with("plugin/") => {
            crate::plugins::run_plugin(plugin, config, main_input(inputs), env).await
        }
        other => anyhow::bail!("type de nœud inconnu : {other}"),
    }
}

/// Mapping d'écriture actif ? (operation=write + mapping non vide)
fn write_mapping(config: &Value) -> Option<&Vec<Value>> {
    if config.get("operation").and_then(Value::as_str) != Some("write") {
        return None;
    }
    config
        .get("mapping")
        .and_then(Value::as_array)
        .filter(|m| !m.is_empty())
}

/// Transforme chaque ligne selon `config.mapping` :
/// `[{ "column": "nom", "from": "field"|"const", "value": … }]` —
/// `field` copie `row[value]`, `const` prend la valeur telle quelle.
fn apply_write_mapping(config: &Value, rows: Batch) -> anyhow::Result<Batch> {
    let mapping = write_mapping(config).expect("vérifié par l'appelant");
    rows.iter()
        .map(|row| {
            let mut out = serde_json::Map::new();
            for entry in mapping {
                let column = entry
                    .get("column")
                    .and_then(Value::as_str)
                    .filter(|c| !c.is_empty())
                    .ok_or_else(|| anyhow::anyhow!("mapping : column requis"))?;
                let from = entry.get("from").and_then(Value::as_str).unwrap_or("field");
                let value = match from {
                    "field" => {
                        let key = entry.get("value").and_then(Value::as_str).ok_or_else(|| {
                            anyhow::anyhow!("mapping {column} : value (nom de champ) requis")
                        })?;
                        row.get(key).cloned().unwrap_or(Value::Null)
                    }
                    "const" => entry.get("value").cloned().unwrap_or(Value::Null),
                    other => anyhow::bail!("mapping {column} : from inconnu « {other} »"),
                };
                out.insert(column.to_string(), value);
            }
            Ok(Value::Object(out))
        })
        .collect()
}

/// Concatène tous les ports d'entrée (la plupart des nœuds n'ont qu'un port `input`).
fn main_input(inputs: &HashMap<String, Batch>) -> Batch {
    let mut rows = Vec::new();
    for batch in inputs.values() {
        rows.extend(batch.iter().cloned());
    }
    rows
}

fn single(port: &str, rows: Batch) -> Outputs {
    HashMap::from([(port.to_string(), rows)])
}

/// `pipeline/call` (T-048) : exécute un sous-pipeline référencé par son id.
/// Les lignes d'entrée sont injectées dans ses nœuds `input/upstream` ; la
/// sortie des nœuds terminaux devient la sortie du nœud.
async fn sub_pipeline(config: &Value, input: Batch, env: &NodeEnv) -> anyhow::Result<Outputs> {
    const MAX_DEPTH: u32 = 5;
    if env.depth >= MAX_DEPTH {
        anyhow::bail!("pipeline/call : profondeur maximale ({MAX_DEPTH}) atteinte (récursion ?)");
    }
    let id = config
        .get("template_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("pipeline/call : config.template_id requis"))?;
    let json = env.sub_templates.get(id).ok_or_else(|| {
        anyhow::anyhow!("pipeline/call : sous-template {id} non résolu (droits ou workspace ?)")
    })?;
    let template = crate::template::Template::parse(json)
        .map_err(|e| anyhow::anyhow!("sous-template {id} invalide : {e}"))?;

    let mut sub_env = env.clone();
    sub_env.upstream_input = std::sync::Arc::new(input);
    sub_env.depth = env.depth + 1;
    // Box::pin : rompt la récursion de type execute → run_subgraph → execute.
    let out = Box::pin(crate::orchestrator::run_subgraph(&template, &sub_env)).await?;
    Ok(single("output", out))
}

/// `input/inline` : source de test — les lignes sont dans la config.
/// Config : `{ "rows": [ {...}, {...} ] }`. Accepte aussi une CHAÎNE JSON
/// (tableau sérialisé) : permet `"rows": "{{var.trigger_payload}}"` pour
/// consommer la charge utile d'un trigger connecteur.
fn inline_input(config: &Value) -> anyhow::Result<Outputs> {
    let rows = match config.get("rows") {
        Some(Value::Array(rows)) => rows.clone(),
        Some(Value::String(raw)) => serde_json::from_str::<Vec<Value>>(raw)
            .map_err(|e| anyhow::anyhow!("input/inline : rows (chaîne) n'est pas un tableau JSON : {e}"))?,
        _ => anyhow::bail!("input/inline : config.rows (tableau) requis"),
    };
    Ok(single("output", rows))
}

/// `control/if_else` (T-043) : route chaque ligne vers `true` ou `false`.
/// Config : `{ "condition": "row.age >= 18" }`
fn if_else(config: &Value, rows: Batch) -> anyhow::Result<Outputs> {
    let condition = config
        .get("condition")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("control/if_else : config.condition requise"))?;
    let mut yes = Vec::new();
    let mut no = Vec::new();
    for row in rows {
        if expr::eval(condition, &row)? {
            yes.push(row);
        } else {
            no.push(row);
        }
    }
    Ok(HashMap::from([
        ("true".to_string(), yes),
        ("false".to_string(), no),
    ]))
}

/// `control/switch` (T-044) : route chaque ligne vers le port du premier cas
/// dont la condition matche, sinon vers `default`.
/// Config : `{ "cases": [ { "condition": "row.type == 'a'", "port": "cas_a" }, … ] }`
fn switch(config: &Value, rows: Batch) -> anyhow::Result<Outputs> {
    let cases = config
        .get("cases")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("control/switch : config.cases (tableau) requis"))?;

    let mut parsed = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        let condition = case
            .get("condition")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow::anyhow!("control/switch : cases[{i}].condition requise"))?;
        let port = case
            .get("port")
            .and_then(Value::as_str)
            .map(String::from)
            .unwrap_or_else(|| format!("case_{i}"));
        parsed.push((condition, port));
    }

    let mut outputs: Outputs = parsed
        .iter()
        .map(|(_, port)| (port.clone(), Vec::new()))
        .collect();
    outputs.entry("default".to_string()).or_default();

    'rows: for row in rows {
        for (condition, port) in &parsed {
            if expr::eval(condition, &row)? {
                outputs.get_mut(port).expect("port créé").push(row);
                continue 'rows;
            }
        }
        outputs.get_mut("default").expect("créé").push(row);
    }
    Ok(outputs)
}

/// `control/wait` (T-047) : pause puis passe les données telles quelles.
/// Config : `{ "duration_ms": 500 }` (borné à 5 minutes en v1).
async fn wait(config: &Value, rows: Batch) -> anyhow::Result<Outputs> {
    let ms = config
        .get("duration_ms")
        .and_then(Value::as_u64)
        .ok_or_else(|| anyhow::anyhow!("control/wait : config.duration_ms requise"))?;
    let ms = ms.min(5 * 60 * 1000);
    tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
    Ok(single("output", rows))
}

/// `control/foreach` v1 (T-045, simplifié) : « explose » un tableau de chaque
/// ligne en lignes individuelles. L'exécution d'un sous-graphe par élément
/// (et son parallélisme) arrive avec les sous-flux (T-048).
/// Config : `{ "path": "items" }` — chemin du tableau dans la ligne.
fn foreach(config: &Value, rows: Batch, _default_parallelism: u32) -> anyhow::Result<Outputs> {
    let path = config
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("control/foreach : config.path requis"))?;

    let mut out = Vec::new();
    for row in rows {
        let mut current = &row;
        for part in path.split('.') {
            current = current.get(part).unwrap_or(&Value::Null);
        }
        match current {
            Value::Array(items) => out.extend(items.iter().cloned()),
            Value::Null => {}
            other => out.push(other.clone()),
        }
    }
    Ok(single("output", out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn input_of(rows: Value) -> HashMap<String, Batch> {
        HashMap::from([("input".to_string(), rows.as_array().unwrap().clone())])
    }

    #[test]
    fn write_mapping_transforms_rows() {
        let config = json!({ "operation": "write", "mapping": [
            { "column": "nom", "from": "field", "value": "prenom" },
            { "column": "age", "from": "field", "value": "annees" },
            { "column": "origine", "from": "const", "value": "import" }
        ]});
        let rows = vec![json!({ "prenom": "Zoé", "annees": 44, "ignore": true })];
        let out = apply_write_mapping(&config, rows).unwrap();
        assert_eq!(out[0], json!({ "nom": "Zoé", "age": 44, "origine": "import" }));
    }

    #[test]
    fn write_mapping_missing_field_becomes_null() {
        let config = json!({ "operation": "write", "mapping": [
            { "column": "nom", "from": "field", "value": "absent" }
        ]});
        let out = apply_write_mapping(&config, vec![json!({ "x": 1 })]).unwrap();
        assert_eq!(out[0], json!({ "nom": null }));
    }

    #[test]
    fn write_mapping_only_for_write_operation() {
        let mapping = json!([{ "column": "x", "from": "const", "value": 1 }]);
        assert!(write_mapping(&json!({ "operation": "read", "mapping": mapping })).is_none());
        assert!(write_mapping(&json!({ "operation": "write", "mapping": [] })).is_none());
        assert!(write_mapping(&json!({ "operation": "write", "mapping": mapping })).is_some());
    }

    #[test]
    fn detects_write_connectors() {
        // file_write écrit toujours ; les tabulaires en operation=write.
        assert!(is_write_connector("connector/file_write", &json!({})));
        assert!(is_write_connector(
            "connector/postgresql",
            &json!({ "operation": "write" })
        ));
        assert!(!is_write_connector(
            "connector/postgresql",
            &json!({ "operation": "read" })
        ));
        assert!(!is_write_connector("transform/filter", &json!({})));
    }

    #[tokio::test]
    async fn dry_run_skips_write() {
        // En mode test, une écriture fichier ne crée rien et laisse passer les lignes.
        let dir = std::env::temp_dir().join(format!("dryrun-{}", uuid_like()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut env = env();
        env.data_dir = dir.to_string_lossy().into_owned();
        env.dry_run = true;
        let config = json!({ "path": "out.csv", "format": "csv" });
        let rows = vec![json!({ "a": 1 }), json!({ "a": 2 })];
        let out = execute(
            "connector/file_write",
            &config,
            &HashMap::from([("input".to_string(), rows)]),
            &env,
        )
        .await
        .unwrap();
        assert_eq!(out["output"].len(), 2, "les lignes passent telles quelles");
        assert!(
            !dir.join("out.csv").exists(),
            "aucun fichier écrit en mode test"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn uuid_like() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    }

    fn env() -> NodeEnv {
        NodeEnv {
            parallelism: 4,
            data_dir: ".".into(),
            max_memory_mb: 256,
            js_runtime_wasm: "assets/js_runtime.wasm".into(),
            py_runtime_wasm: "assets/py_runtime.wasm".into(),
            connections: std::sync::Arc::new(HashMap::new()),
            plugins: std::sync::Arc::new(HashMap::new()),
            sub_templates: std::sync::Arc::new(HashMap::new()),
            variables: std::sync::Arc::new(HashMap::new()),
            upstream_input: std::sync::Arc::new(Vec::new()),
            depth: 0,
        dry_run: false,
        }
    }

    #[tokio::test]
    async fn inline_then_if_else() {
        let out = execute(
            "input/inline",
            &json!({ "rows": [{ "age": 20 }, { "age": 15 }] }),
            &HashMap::new(),
            &env(),
        )
        .await
        .unwrap();
        assert_eq!(out["output"].len(), 2);

        let routed = execute(
            "control/if_else",
            &json!({ "condition": "row.age >= 18" }),
            &input_of(json!([{ "age": 20 }, { "age": 15 }, { "age": 30 }])),
            &env(),
        )
        .await
        .unwrap();
        assert_eq!(routed["true"].len(), 2);
        assert_eq!(routed["false"].len(), 1);
    }

    #[tokio::test]
    async fn switch_routes_first_match() {
        let out = execute(
            "control/switch",
            &json!({ "cases": [
                { "condition": "row.n > 10", "port": "grand" },
                { "condition": "row.n > 5", "port": "moyen" }
            ]}),
            &input_of(json!([{ "n": 20 }, { "n": 7 }, { "n": 1 }])),
            &env(),
        )
        .await
        .unwrap();
        assert_eq!(out["grand"].len(), 1);
        assert_eq!(out["moyen"].len(), 1);
        assert_eq!(out["default"].len(), 1);
    }

    #[tokio::test]
    async fn foreach_explodes() {
        let out = execute(
            "control/foreach",
            &json!({ "path": "items" }),
            &input_of(json!([{ "items": [1, 2] }, { "items": [3] }, { "autre": true }])),
            &env(),
        )
        .await
        .unwrap();
        assert_eq!(out["output"], vec![json!(1), json!(2), json!(3)]);
    }

    #[tokio::test]
    async fn unknown_type_fails() {
        assert!(
            execute("nimporte/quoi", &json!({}), &HashMap::new(), &env())
                .await
                .is_err()
        );
    }
}
