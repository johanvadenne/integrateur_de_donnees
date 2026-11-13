//! Orchestrateur de pipeline (T-041/T-049) : exécution du DAG avec
//! parallélisme des branches indépendantes, retry par nœud, on_error
//! stop/continue, événements streamés, annulation.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::sync::{mpsc, Semaphore};
use tokio_util::sync::CancellationToken;

use crate::checkpoint::{self, Checkpoint};
use crate::grpc::proto;
use crate::nodes::{self, Batch, Outputs};
use crate::template::{OnError, Template};
use crate::vars::VarContext;

pub struct RunOptions {
    pub execution_id: String,
    pub variables: HashMap<String, String>,
    pub max_execution_time_s: u64,
    pub max_parallel_branches: u32,
    pub max_memory_mb: u64,
    pub data_dir: String,
    pub js_runtime_wasm: String,
    pub py_runtime_wasm: String,
    /// connection_id → JSON résolu (venant d'ExecuteRequest.connections)
    pub connections: HashMap<String, String>,
    /// nom de plugin → chemin relatif à DATA_DIR (ExecuteRequest.plugins)
    pub plugins: HashMap<String, String>,
    /// template_id → template_json des sous-pipelines référencés (T-048)
    pub sub_templates: HashMap<String, String>,
    /// Exécution partielle : id du nœud cible (vide = pipeline complet).
    /// Le graphe a déjà été réduit en amont ; sert à capturer l'entrée reçue
    /// par la cible (DataPreview `<id>::input`, jeu de données mémorisable).
    pub target_node_id: String,
    /// Mode test (retour test 04) : les écritures de connecteurs sont simulées.
    pub dry_run: bool,
    /// Verbosité des logs (0 normal, 1 détaillé, 2 max).
    pub verbosity: u32,
    /// Checkpoint après chaque nœud réussi (T-072)
    pub checkpoint_enabled: bool,
    /// Repartir du dernier checkpoint de cette execution_id (T-073)
    pub resume: bool,
}

/// Exécute le pipeline et pousse les événements dans `events`.
pub async fn run(
    template: Template,
    opts: RunOptions,
    events: mpsc::Sender<proto::ExecutionEvent>,
    cancel: CancellationToken,
) {
    let started = Instant::now();
    let emitter = Emitter {
        execution_id: opts.execution_id.clone(),
        events,
    };
    let timeout = Duration::from_secs(opts.max_execution_time_s.max(1));

    let result = tokio::select! {
        r = tokio::time::timeout(timeout, run_graph(&template, &opts, &emitter, &cancel)) => {
            match r {
                Ok(inner) => inner,
                Err(_) => Err(RunError {
                    node_id: String::new(),
                    message: format!("timeout après {}s", opts.max_execution_time_s),
                }),
            }
        }
        _ = cancel.cancelled() => Err(RunError { node_id: String::new(), message: "exécution annulée".into() }),
    };

    let duration_ms = started.elapsed().as_millis() as u64;
    match result {
        Ok(stats) => {
            // Succès : le checkpoint n'a plus de raison d'être
            if opts.checkpoint_enabled {
                checkpoint::delete(&opts.data_dir, &opts.execution_id);
            }
            emitter
                .send(proto::execution_event::Event::Completed(
                    proto::PipelineCompleted {
                        duration_ms,
                        rows_processed: stats.rows_processed,
                        bytes_processed: stats.bytes_processed,
                    },
                ))
                .await;
        }
        Err(e) => {
            emitter
                .send(proto::execution_event::Event::Failed(
                    proto::PipelineFailed {
                        error_message: e.message,
                        failed_node_id: e.node_id,
                    },
                ))
                .await;
        }
    }
}

#[derive(Default)]
struct Stats {
    rows_processed: u64,
    bytes_processed: u64,
}

struct RunError {
    node_id: String,
    message: String,
}

async fn run_graph(
    template: &Template,
    opts: &RunOptions,
    emitter: &Emitter,
    cancel: &CancellationToken,
) -> Result<Stats, RunError> {
    let var_ctx = VarContext::build(template, &opts.variables, &opts.execution_id);

    // Parse les connexions une seule fois, partagées entre les nœuds
    let connections: std::sync::Arc<HashMap<String, serde_json::Value>> = std::sync::Arc::new(
        opts.connections
            .iter()
            .filter_map(|(id, raw)| {
                serde_json::from_str(raw)
                    .map(|v| (id.clone(), v))
                    .map_err(|e| tracing::warn!("connexion {id} illisible : {e}"))
                    .ok()
            })
            .collect(),
    );
    let plugins = std::sync::Arc::new(opts.plugins.clone());
    let sub_templates = std::sync::Arc::new(opts.sub_templates.clone());
    let variables = std::sync::Arc::new(opts.variables.clone());

    // Dépendances : nombre d'edges entrants par nœud
    let mut remaining: HashMap<String, usize> =
        template.nodes.iter().map(|n| (n.id.clone(), 0)).collect();
    for edge in &template.edges {
        *remaining.get_mut(&edge.target).expect("validé") += 1;
    }

    let mut pending_inputs: HashMap<String, HashMap<String, Batch>> = HashMap::new();
    let mut done: HashSet<String> = HashSet::new();

    // Reprise (T-073) : restaure l'état du dernier checkpoint
    if opts.resume {
        if let Some(saved) = checkpoint::load(&opts.data_dir, &opts.execution_id) {
            // Ne garder que les nœuds encore présents dans le template
            done = saved
                .completed
                .into_iter()
                .filter(|id| template.node(id).is_some())
                .collect();
            pending_inputs = saved.pending_inputs;
            for (id, value) in saved.remaining {
                if let Some(slot) = remaining.get_mut(&id) {
                    *slot = value;
                }
            }
            emitter
                .log(
                    "",
                    proto::LogLevel::Info,
                    format!(
                        "reprise depuis le checkpoint : {} nœud(s) déjà terminé(s), dernier = {}",
                        done.len(),
                        saved.last_node
                    ),
                )
                .await;
        } else {
            emitter
                .log(
                    "",
                    proto::LogLevel::Warn,
                    "aucun checkpoint trouvé : exécution complète".to_string(),
                )
                .await;
        }
    }

    let mut ready: Vec<String> = remaining
        .iter()
        .filter(|(id, d)| **d == 0 && !done.contains(*id))
        .map(|(id, _)| id.clone())
        .collect();
    ready.sort(); // ordre déterministe

    let semaphore = Arc::new(Semaphore::new(opts.max_parallel_branches.max(1) as usize));
    let mut running: tokio::task::JoinSet<(String, Result<Outputs, String>, u64)> =
        tokio::task::JoinSet::new();
    let mut stats = Stats::default();
    let mut completed = done.len();

    loop {
        // Lance tous les nœuds prêts (le sémaphore borne la concurrence réelle)
        for node_id in ready.drain(..) {
            let node = template.node(&node_id).expect("validé").clone();
            let config = var_ctx.substitute(&node.config).map_err(|e| RunError {
                node_id: node_id.clone(),
                message: e.to_string(),
            })?;
            let inputs = pending_inputs.remove(&node_id).unwrap_or_default();
            // Nœud cible d'une exécution partielle : son entrée est émise en
            // aperçu élargi (`<id>::input`) pour être mémorisée côté éditeur.
            if !opts.target_node_id.is_empty() && node_id == opts.target_node_id {
                if let Some(capture) = input_capture(&node_id, &inputs) {
                    emitter
                        .send(proto::execution_event::Event::DataPreview(capture))
                        .await;
                }
            }
            // Mode test / verbosité (retour test 04) : logs supplémentaires.
            let input_rows: usize = inputs.values().map(|b| b.len()).sum();
            if opts.verbosity >= 1 {
                emitter
                    .log(
                        &node_id,
                        proto::LogLevel::Info,
                        format!("→ {} : {input_rows} ligne(s) en entrée", node.node_type),
                    )
                    .await;
            }
            if opts.dry_run && nodes::is_write_connector(&node.node_type, &config) {
                emitter
                    .log(
                        &node_id,
                        proto::LogLevel::Warn,
                        format!("🧪 mode test : écriture simulée, {input_rows} ligne(s) non écrite(s)"),
                    )
                    .await;
            }
            let semaphore = semaphore.clone();
            let emitter = emitter.clone();
            let env = nodes::NodeEnv {
                parallelism: opts.max_parallel_branches,
                data_dir: opts.data_dir.clone(),
                max_memory_mb: opts.max_memory_mb,
                js_runtime_wasm: opts.js_runtime_wasm.clone(),
                py_runtime_wasm: opts.py_runtime_wasm.clone(),
                connections: connections.clone(),
                plugins: plugins.clone(),
                sub_templates: sub_templates.clone(),
                variables: variables.clone(),
                upstream_input: std::sync::Arc::new(Vec::new()),
                depth: 0,
                dry_run: opts.dry_run,
            };

            running.spawn(async move {
                let _permit = semaphore.acquire().await.expect("sémaphore ouvert");
                emitter
                    .send(proto::execution_event::Event::NodeStarted(
                        proto::NodeStarted {
                            node_id: node.id.clone(),
                        },
                    ))
                    .await;
                let started = Instant::now();

                // Retry par nœud (T-046)
                let mut attempt = 0;
                let result = loop {
                    match nodes::execute(&node.node_type, &config, &inputs, &env).await {
                        Ok(out) => break Ok(out),
                        Err(e) if attempt < node.error_handling.retry_count => {
                            attempt += 1;
                            emitter
                                .log(
                                    &node.id,
                                    proto::LogLevel::Warn,
                                    format!(
                                        "échec (tentative {attempt}/{}) : {e} — retry dans {}ms",
                                        node.error_handling.retry_count,
                                        node.error_handling.retry_delay_ms
                                    ),
                                )
                                .await;
                            tokio::time::sleep(Duration::from_millis(
                                node.error_handling.retry_delay_ms,
                            ))
                            .await;
                        }
                        Err(e) => break Err(e.to_string()),
                    }
                };
                (node.id, result, started.elapsed().as_millis() as u64)
            });
        }

        if completed == template.nodes.len() {
            break;
        }
        let Some(joined) = running.join_next().await else {
            // Plus rien ne tourne mais des nœuds n'ont pas été atteints :
            // branches jamais alimentées (toutes les dépendances ont échoué en mode continue)
            break;
        };
        if cancel.is_cancelled() {
            return Err(RunError {
                node_id: String::new(),
                message: "exécution annulée".into(),
            });
        }

        let (node_id, result, duration_ms) = joined.map_err(|e| RunError {
            node_id: String::new(),
            message: e.to_string(),
        })?;
        completed += 1;
        let node = template.node(&node_id).expect("validé");

        let outputs = match result {
            Ok(outputs) => {
                let rows_out: u64 = outputs.values().map(|b| b.len() as u64).sum();
                let bytes_out: u64 = outputs
                    .values()
                    .flatten()
                    .map(|v| v.to_string().len() as u64)
                    .sum();
                stats.rows_processed += rows_out;
                stats.bytes_processed += bytes_out;
                emitter
                    .send(proto::execution_event::Event::NodeCompleted(
                        proto::NodeCompleted {
                            node_id: node_id.clone(),
                            duration_ms,
                            rows_out,
                            bytes_out,
                        },
                    ))
                    .await;
                if let Some(preview) = data_preview(&node_id, &outputs) {
                    emitter
                        .send(proto::execution_event::Event::DataPreview(preview))
                        .await;
                }
                // Verbosité maximale (retour test 04) : détaille les colonnes de
                // sortie pour un maximum d'informations lors d'un test.
                if opts.verbosity >= 2 {
                    let columns = outputs
                        .values()
                        .flatten()
                        .find_map(|v| v.as_object())
                        .map(|o| o.keys().cloned().collect::<Vec<_>>().join(", "))
                        .unwrap_or_default();
                    emitter
                        .log(
                            &node_id,
                            proto::LogLevel::Debug,
                            format!("← sortie : {rows_out} ligne(s) · colonnes : [{columns}]"),
                        )
                        .await;
                }
                outputs
            }
            Err(message) => {
                let stop = node.error_handling.on_error == OnError::Stop;
                emitter
                    .send(proto::execution_event::Event::NodeFailed(
                        proto::NodeFailed {
                            node_id: node_id.clone(),
                            error_message: message.clone(),
                            pipeline_stopped: stop,
                        },
                    ))
                    .await;
                if stop {
                    return Err(RunError { node_id, message });
                }
                Outputs::new() // continue : sorties vides
            }
        };

        // Routage des sorties vers les nœuds aval
        for edge in template.edges.iter().filter(|e| e.source == node_id) {
            let batch = outputs.get(&edge.source_port).cloned().unwrap_or_default();
            pending_inputs
                .entry(edge.target.clone())
                .or_default()
                .entry(edge.target_port.clone())
                .or_default()
                .extend(batch);
            let d = remaining.get_mut(&edge.target).expect("validé");
            *d -= 1;
            if *d == 0 && !done.contains(&edge.target) {
                ready.push(edge.target.clone());
            }
        }
        ready.sort();
        done.insert(node_id.clone());

        // Checkpoint (T-072) : instantané cohérent post-routage
        if opts.checkpoint_enabled {
            let snapshot = Checkpoint {
                completed: done.clone(),
                pending_inputs: pending_inputs.clone(),
                remaining: remaining.clone(),
                last_node: node_id.clone(),
            };
            match checkpoint::save(&opts.data_dir, &opts.execution_id, &snapshot) {
                Ok(()) => {
                    emitter
                        .send(proto::execution_event::Event::Checkpoint(
                            proto::CheckpointSaved {
                                checkpoint_id: format!("{}-{}", opts.execution_id, done.len()),
                                node_id: node_id.clone(),
                            },
                        ))
                        .await;
                }
                Err(e) => {
                    emitter
                        .log(
                            &node_id,
                            proto::LogLevel::Warn,
                            format!("checkpoint non sauvegardé : {e}"),
                        )
                        .await;
                }
            }
        }
    }

    Ok(stats)
}

/// Exécute un sous-pipeline (T-048) et renvoie la sortie de ses nœuds terminaux.
/// Parcours séquentiel, sans émetteur d'événements ni checkpoint. L'`env`
/// porte déjà `upstream_input` (les lignes du parent) et `depth` incrémenté.
pub async fn run_subgraph(
    template: &Template,
    env: &nodes::NodeEnv,
) -> anyhow::Result<nodes::Batch> {
    let var_ctx = VarContext::build(template, &env.variables, "sub");

    let mut remaining: HashMap<String, usize> =
        template.nodes.iter().map(|n| (n.id.clone(), 0)).collect();
    for edge in &template.edges {
        if let Some(d) = remaining.get_mut(&edge.target) {
            *d += 1;
        }
    }
    let mut pending: HashMap<String, HashMap<String, nodes::Batch>> = HashMap::new();
    let mut done: HashSet<String> = HashSet::new();
    let mut node_outputs: HashMap<String, nodes::Outputs> = HashMap::new();
    let mut ready: Vec<String> = remaining
        .iter()
        .filter(|(_, d)| **d == 0)
        .map(|(id, _)| id.clone())
        .collect();

    while done.len() < template.nodes.len() {
        ready.sort();
        let Some(node_id) = ready.first().cloned() else {
            break;
        };
        ready.retain(|id| id != &node_id);
        let node = template.node(&node_id).expect("nœud validé").clone();
        let config = var_ctx
            .substitute(&node.config)
            .map_err(|e| anyhow::anyhow!("sous-pipeline, nœud {node_id} : {e}"))?;
        let inputs = pending.remove(&node_id).unwrap_or_default();
        let outputs = nodes::execute(&node.node_type, &config, &inputs, env)
            .await
            .map_err(|e| anyhow::anyhow!("sous-pipeline, nœud {node_id} : {e}"))?;

        for edge in template.edges.iter().filter(|e| e.source == node_id) {
            let batch = outputs.get(&edge.source_port).cloned().unwrap_or_default();
            pending
                .entry(edge.target.clone())
                .or_default()
                .entry(edge.target_port.clone())
                .or_default()
                .extend(batch);
            if let Some(d) = remaining.get_mut(&edge.target) {
                *d -= 1;
                if *d == 0 && !done.contains(&edge.target) {
                    ready.push(edge.target.clone());
                }
            }
        }
        node_outputs.insert(node_id.clone(), outputs);
        done.insert(node_id);
    }

    // Sortie = concaténation des sorties des nœuds terminaux (sans edge sortant).
    let mut out = nodes::Batch::new();
    for node in &template.nodes {
        let terminal = !template.edges.iter().any(|e| e.source == node.id);
        if terminal {
            if let Some(outputs) = node_outputs.get(&node.id) {
                for batch in outputs.values() {
                    out.extend(batch.iter().cloned());
                }
            }
        }
    }
    Ok(out)
}

#[derive(Clone)]
struct Emitter {
    execution_id: String,
    events: mpsc::Sender<proto::ExecutionEvent>,
}

impl Emitter {
    async fn send(&self, event: proto::execution_event::Event) {
        let _ = self
            .events
            .send(proto::ExecutionEvent {
                execution_id: self.execution_id.clone(),
                timestamp_ms: now_ms(),
                event: Some(event),
            })
            .await;
    }

    async fn log(&self, node_id: &str, level: proto::LogLevel, message: String) {
        self.send(proto::execution_event::Event::LogEntry(proto::LogEntry {
            node_id: node_id.to_string(),
            level: level as i32,
            message,
        }))
        .await;
    }
}

/// Aperçu des données de sortie d'un nœud (T-094) : échantillon plafonné en
/// lignes et en octets, colonnes dans l'ordre de première apparition.
const PREVIEW_MAX_ROWS: usize = 20;
const PREVIEW_MAX_BYTES: usize = 64 * 1024;

/// Capture de l'entrée du nœud cible (exécution partielle) : plafonds plus
/// larges que l'aperçu — c'est un jeu de données rejouable, pas un échantillon.
const CAPTURE_MAX_ROWS: usize = 1000;
const CAPTURE_MAX_BYTES: usize = 512 * 1024;

fn data_preview(node_id: &str, outputs: &Outputs) -> Option<proto::DataPreview> {
    preview_of(node_id, outputs, PREVIEW_MAX_ROWS, PREVIEW_MAX_BYTES)
}

fn input_capture(node_id: &str, inputs: &HashMap<String, Batch>) -> Option<proto::DataPreview> {
    preview_of(
        &format!("{node_id}::input"),
        inputs,
        CAPTURE_MAX_ROWS,
        CAPTURE_MAX_BYTES,
    )
}

fn preview_of(
    node_id: &str,
    outputs: &HashMap<String, Batch>,
    max_rows: usize,
    max_bytes: usize,
) -> Option<proto::DataPreview> {
    if outputs.is_empty() {
        return None;
    }
    let mut ports: Vec<&String> = outputs.keys().collect();
    ports.sort();

    let mut rows: Vec<serde_json::Value> = Vec::new();
    let mut bytes = 0usize;
    'ports: for port in ports {
        for row in &outputs[port] {
            let size = row.to_string().len();
            if rows.len() >= max_rows || (!rows.is_empty() && bytes + size > max_bytes) {
                break 'ports;
            }
            bytes += size;
            rows.push(row.clone());
        }
    }

    let mut columns: Vec<String> = Vec::new();
    for row in &rows {
        if let Some(object) = row.as_object() {
            for key in object.keys() {
                if !columns.iter().any(|c| c == key) {
                    columns.push(key.clone());
                }
            }
        }
    }

    Some(proto::DataPreview {
        node_id: node_id.to_string(),
        rows_json: serde_json::Value::Array(rows).to_string(),
        schema_json: serde_json::to_string(&columns).unwrap_or_else(|_| "[]".into()),
    })
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    async fn run_and_collect(
        template_json: serde_json::Value,
        variables: HashMap<String, String>,
    ) -> Vec<proto::ExecutionEvent> {
        let template = Template::parse(&template_json.to_string()).unwrap();
        let (tx, mut rx) = mpsc::channel(256);
        let opts = RunOptions {
            execution_id: "test".into(),
            variables,
            max_execution_time_s: 30,
            max_parallel_branches: 4,
            max_memory_mb: 256,
            data_dir: ".".into(),
            js_runtime_wasm: "assets/js_runtime.wasm".into(),
            py_runtime_wasm: "assets/py_runtime.wasm".into(),
            connections: HashMap::new(),
            plugins: HashMap::new(),
            sub_templates: HashMap::new(),
            target_node_id: String::new(),
            dry_run: false,
            verbosity: 0,
            checkpoint_enabled: false,
            resume: false,
        };
        run(template, opts, tx, CancellationToken::new()).await;
        let mut events = Vec::new();
        while let Ok(e) = rx.try_recv() {
            events.push(e);
        }
        events
    }

    #[tokio::test]
    async fn target_input_is_captured() {
        // Exécution partielle : la cible « maj » reçoit 2 lignes → un
        // DataPreview élargi `maj::input` doit être émis avec ces 2 lignes.
        let template = Template::parse(
            &json!({
                "nodes": [
                    { "id": "src", "type": "input/inline",
                      "config": { "rows": [{ "age": 36 }, { "age": 12 }] } },
                    { "id": "maj", "type": "transform/filter",
                      "config": { "condition": "row.age >= 18" } }
                ],
                "edges": [{ "source": "src", "target": "maj" }]
            })
            .to_string(),
        )
        .unwrap();
        let (tx, mut rx) = mpsc::channel(256);
        let opts = RunOptions {
            execution_id: "test".into(),
            variables: HashMap::new(),
            max_execution_time_s: 30,
            max_parallel_branches: 4,
            max_memory_mb: 256,
            data_dir: ".".into(),
            js_runtime_wasm: "assets/js_runtime.wasm".into(),
            py_runtime_wasm: "assets/py_runtime.wasm".into(),
            connections: HashMap::new(),
            plugins: HashMap::new(),
            sub_templates: HashMap::new(),
            target_node_id: "maj".into(),
            dry_run: false,
            verbosity: 0,
            checkpoint_enabled: false,
            resume: false,
        };
        run(template, opts, tx, CancellationToken::new()).await;
        let mut events = Vec::new();
        while let Ok(e) = rx.try_recv() {
            events.push(e);
        }
        let capture = events
            .iter()
            .find_map(|e| match &e.event {
                Some(proto::execution_event::Event::DataPreview(p))
                    if p.node_id == "maj::input" =>
                {
                    Some(p.clone())
                }
                _ => None,
            })
            .expect("capture d'entrée émise");
        let rows: Vec<serde_json::Value> = serde_json::from_str(&capture.rows_json).unwrap();
        assert_eq!(rows.len(), 2, "entrée complète, pas la sortie filtrée");
    }

    #[tokio::test]
    async fn sub_pipeline_executes() {
        // Sous-pipeline : entrée du parent → filtre (age >= 18).
        let sub = json!({
            "nodes": [
                { "id": "in", "type": "input/upstream" },
                { "id": "keep", "type": "transform/filter", "config": { "condition": "row.age >= 18" } }
            ],
            "edges": [{ "source": "in", "target": "keep" }]
        });
        // Parent : inline(2 lignes) → pipeline/call(sub).
        let parent = json!({
            "nodes": [
                { "id": "src", "type": "input/inline",
                  "config": { "rows": [{ "age": 36 }, { "age": 12 }] } },
                { "id": "call", "type": "pipeline/call", "config": { "template_id": "sub-1" } }
            ],
            "edges": [{ "source": "src", "target": "call" }]
        });
        let template = Template::parse(&parent.to_string()).unwrap();
        let (tx, mut rx) = mpsc::channel(256);
        let opts = RunOptions {
            execution_id: "test".into(),
            variables: HashMap::new(),
            max_execution_time_s: 30,
            max_parallel_branches: 4,
            max_memory_mb: 256,
            data_dir: ".".into(),
            js_runtime_wasm: "assets/js_runtime.wasm".into(),
            py_runtime_wasm: "assets/py_runtime.wasm".into(),
            connections: HashMap::new(),
            plugins: HashMap::new(),
            sub_templates: HashMap::from([("sub-1".to_string(), sub.to_string())]),
            target_node_id: String::new(),
            dry_run: false,
            verbosity: 0,
            checkpoint_enabled: false,
            resume: false,
        };
        run(template, opts, tx, CancellationToken::new()).await;
        let mut events = Vec::new();
        while let Ok(e) = rx.try_recv() {
            events.push(e);
        }
        assert!(completed(&events).is_some(), "pipeline terminé");
        // Le nœud pipeline/call émet la sortie du sous-pipeline (1 ligne filtrée).
        let call_rows = events.iter().find_map(|e| match &e.event {
            Some(proto::execution_event::Event::NodeCompleted(n)) if n.node_id == "call" => {
                Some(n.rows_out)
            }
            _ => None,
        });
        assert_eq!(call_rows, Some(1), "le sous-pipeline garde 1 ligne (age >= 18)");
    }

    #[tokio::test]
    async fn sub_pipeline_missing_fails_cleanly() {
        let parent = json!({
            "nodes": [{ "id": "call", "type": "pipeline/call", "config": { "template_id": "absent" } }],
            "edges": []
        });
        let events = run_and_collect(parent, HashMap::new()).await;
        let failed = failed(&events).expect("échec attendu");
        assert!(failed.error_message.contains("non résolu"));
    }

    fn completed(events: &[proto::ExecutionEvent]) -> Option<&proto::PipelineCompleted> {
        events.iter().find_map(|e| match &e.event {
            Some(proto::execution_event::Event::Completed(c)) => Some(c),
            _ => None,
        })
    }

    fn failed(events: &[proto::ExecutionEvent]) -> Option<&proto::PipelineFailed> {
        events.iter().find_map(|e| match &e.event {
            Some(proto::execution_event::Event::Failed(f)) => Some(f),
            _ => None,
        })
    }

    fn started_nodes(events: &[proto::ExecutionEvent]) -> Vec<String> {
        events
            .iter()
            .filter_map(|e| match &e.event {
                Some(proto::execution_event::Event::NodeStarted(s)) => Some(s.node_id.clone()),
                _ => None,
            })
            .collect()
    }

    /// Exécution avec checkpoints dans un répertoire dédié.
    async fn run_with_checkpoints(
        template_json: &serde_json::Value,
        data_dir: &str,
        execution_id: &str,
        resume: bool,
    ) -> Vec<proto::ExecutionEvent> {
        let template = Template::parse(&template_json.to_string()).unwrap();
        let (tx, mut rx) = mpsc::channel(256);
        let opts = RunOptions {
            execution_id: execution_id.into(),
            variables: HashMap::new(),
            max_execution_time_s: 30,
            max_parallel_branches: 4,
            max_memory_mb: 256,
            data_dir: data_dir.into(),
            js_runtime_wasm: String::new(),
            py_runtime_wasm: String::new(),
            connections: HashMap::new(),
            plugins: HashMap::new(),
            sub_templates: HashMap::new(),
            target_node_id: String::new(),
            dry_run: false,
            verbosity: 0,
            checkpoint_enabled: true,
            resume,
        };
        run(template, opts, tx, CancellationToken::new()).await;
        let mut events = Vec::new();
        while let Ok(e) = rx.try_recv() {
            events.push(e);
        }
        events
    }

    fn temp_dir(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("orch-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.to_string_lossy().into_owned()
    }

    #[tokio::test]
    async fn emits_data_preview_per_node() {
        let template = json!({
            "nodes": [
                { "id": "src", "type": "input/inline",
                  "config": { "rows": [{ "nom": "Ada", "age": 36 }, { "nom": "Tim", "age": 12 }] } },
                { "id": "majeurs", "type": "transform/filter",
                  "config": { "condition": "row.age >= 18" } }
            ],
            "edges": [{ "source": "src", "target": "majeurs" }]
        });
        let events = run_and_collect(template, HashMap::new()).await;
        assert!(completed(&events).is_some());

        let previews: HashMap<String, proto::DataPreview> = events
            .iter()
            .filter_map(|e| match &e.event {
                Some(proto::execution_event::Event::DataPreview(p)) => {
                    Some((p.node_id.clone(), p.clone()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(previews.len(), 2, "un aperçu par nœud");

        let filter_preview = &previews["majeurs"];
        let rows: Vec<serde_json::Value> = serde_json::from_str(&filter_preview.rows_json).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["nom"], json!("Ada"));
        let columns: Vec<String> = serde_json::from_str(&filter_preview.schema_json).unwrap();
        assert!(columns.contains(&"nom".to_string()) && columns.contains(&"age".to_string()));
    }

    #[tokio::test]
    async fn data_preview_caps_rows() {
        let many: Vec<serde_json::Value> = (0..100).map(|i| json!({ "i": i })).collect();
        let template = json!({
            "nodes": [{ "id": "src", "type": "input/inline", "config": { "rows": many } }],
            "edges": []
        });
        let events = run_and_collect(template, HashMap::new()).await;
        let preview = events
            .iter()
            .find_map(|e| match &e.event {
                Some(proto::execution_event::Event::DataPreview(p)) => Some(p),
                _ => None,
            })
            .expect("aperçu émis");
        let rows: Vec<serde_json::Value> = serde_json::from_str(&preview.rows_json).unwrap();
        assert_eq!(
            rows.len(),
            PREVIEW_MAX_ROWS,
            "plafonné à {PREVIEW_MAX_ROWS}"
        );
    }

    #[tokio::test]
    async fn resume_skips_completed_nodes() {
        let dir = temp_dir("resume");
        // src et etape réussissent, panne échoue (condition manquante) en stop
        let template = json!({
            "nodes": [
                { "id": "src", "type": "input/inline", "config": { "rows": [{ "n": 1 }] } },
                { "id": "etape", "type": "transform/passthrough" },
                { "id": "panne", "type": "control/if_else", "config": {} }
            ],
            "edges": [
                { "source": "src", "target": "etape" },
                { "source": "etape", "target": "panne" }
            ]
        });

        let first = run_with_checkpoints(&template, &dir, "exec-resume", false).await;
        assert!(failed(&first).is_some(), "premier passage en échec");
        assert_eq!(started_nodes(&first), vec!["src", "etape", "panne"]);
        assert!(
            crate::checkpoint::load(&dir, "exec-resume").is_some(),
            "checkpoint présent après échec"
        );

        // Reprise : seuls les nœuds non terminés sont rejoués
        let second = run_with_checkpoints(&template, &dir, "exec-resume", true).await;
        assert_eq!(started_nodes(&second), vec!["panne"], "src/etape sautés");
        assert!(failed(&second).is_some(), "échoue encore (même template)");
    }

    #[tokio::test]
    async fn checkpoint_removed_on_success() {
        let dir = temp_dir("success");
        let template = json!({
            "nodes": [
                { "id": "src", "type": "input/inline", "config": { "rows": [{}] } },
                { "id": "fin", "type": "transform/passthrough" }
            ],
            "edges": [{ "source": "src", "target": "fin" }]
        });
        let events = run_with_checkpoints(&template, &dir, "exec-ok", false).await;
        assert!(completed(&events).is_some());
        let checkpoints = events
            .iter()
            .filter(|e| matches!(e.event, Some(proto::execution_event::Event::Checkpoint(_))))
            .count();
        assert_eq!(checkpoints, 2, "un checkpoint par nœud");
        assert!(
            crate::checkpoint::load(&dir, "exec-ok").is_none(),
            "checkpoint supprimé après succès"
        );
    }

    #[tokio::test]
    async fn resume_without_checkpoint_runs_everything() {
        let dir = temp_dir("nockpt");
        let template = json!({
            "nodes": [{ "id": "src", "type": "input/inline", "config": { "rows": [{}] } }],
            "edges": []
        });
        let events = run_with_checkpoints(&template, &dir, "exec-nockpt", true).await;
        assert!(completed(&events).is_some());
        assert_eq!(started_nodes(&events), vec!["src"]);
    }

    #[tokio::test]
    async fn linear_pipeline_completes() {
        let events = run_and_collect(
            json!({
                "nodes": [
                    { "id": "src", "type": "input/inline",
                      "config": { "rows": [{ "age": 20 }, { "age": 15 }] } },
                    { "id": "cond", "type": "control/if_else",
                      "config": { "condition": "row.age >= {{var.min_age}}" } },
                    { "id": "adultes", "type": "transform/passthrough" }
                ],
                "edges": [
                    { "source": "src", "target": "cond" },
                    { "source": "cond", "target": "adultes", "source_port": "true" }
                ],
                "variables": { "min_age": { "default": 18 } }
            }),
            HashMap::new(),
        )
        .await;

        let done = completed(&events).expect("pipeline terminé");
        assert!(done.rows_processed >= 3, "src(2) + cond(2) + adultes(1)");
        let node_completed = events
            .iter()
            .filter(|e| {
                matches!(
                    e.event,
                    Some(proto::execution_event::Event::NodeCompleted(_))
                )
            })
            .count();
        assert_eq!(node_completed, 3);
    }

    #[tokio::test]
    async fn on_error_stop_fails_pipeline() {
        let events = run_and_collect(
            json!({
                "nodes": [
                    { "id": "bad", "type": "control/if_else", "config": {} }
                ],
                "edges": []
            }),
            HashMap::new(),
        )
        .await;
        let f = failed(&events).expect("pipeline en échec");
        assert_eq!(f.failed_node_id, "bad");
        assert!(f.error_message.contains("condition"));
    }

    #[tokio::test]
    async fn on_error_continue_keeps_going() {
        let events = run_and_collect(
            json!({
                "nodes": [
                    { "id": "bad", "type": "control/if_else", "config": {},
                      "error_handling": { "on_error": "continue" } },
                    { "id": "next", "type": "transform/passthrough" }
                ],
                "edges": [{ "source": "bad", "target": "next", "source_port": "true" }]
            }),
            HashMap::new(),
        )
        .await;
        assert!(
            completed(&events).is_some(),
            "le pipeline continue malgré l'échec"
        );
        let node_failed = events
            .iter()
            .any(|e| matches!(e.event, Some(proto::execution_event::Event::NodeFailed(_))));
        assert!(node_failed);
    }

    #[tokio::test]
    async fn parallel_branches_both_execute() {
        let events = run_and_collect(
            json!({
                "nodes": [
                    { "id": "src", "type": "input/inline", "config": { "rows": [{}] } },
                    { "id": "b1", "type": "transform/passthrough" },
                    { "id": "b2", "type": "transform/passthrough" }
                ],
                "edges": [
                    { "source": "src", "target": "b1" },
                    { "source": "src", "target": "b2" }
                ]
            }),
            HashMap::new(),
        )
        .await;
        assert!(completed(&events).is_some());
        let node_completed = events
            .iter()
            .filter(|e| {
                matches!(
                    e.event,
                    Some(proto::execution_event::Event::NodeCompleted(_))
                )
            })
            .count();
        assert_eq!(node_completed, 3);
    }

    #[tokio::test]
    async fn missing_variable_fails_cleanly() {
        let events = run_and_collect(
            json!({
                "nodes": [
                    { "id": "src", "type": "input/inline",
                      "config": { "rows": [], "path": "{{var.inexistante}}" } }
                ],
                "edges": []
            }),
            HashMap::new(),
        )
        .await;
        assert!(failed(&events).is_some());
    }
}
