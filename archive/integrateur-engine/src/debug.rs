//! Exécuteur pas-à-pas (T-095/096) : parcourt le DAG **séquentiellement** en
//! marquant des pauses avant chaque nœud (mode step) ou aux points d'arrêt
//! (mode continue). Émet les données d'entrée/sortie de chaque nœud pour
//! l'inspection. Piloté par un flux de commandes (Step / Continue / Stop).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use tokio::sync::mpsc;

use crate::grpc::proto;
use crate::nodes::{self, Batch, NodeEnv};
use crate::orchestrator::RunOptions;
use crate::template::Template;
use crate::vars::VarContext;

/// Commande de pilotage (extraite du flux gRPC entrant).
pub enum DebugSignal {
    Step,
    Continue,
    Stop,
}

enum Mode {
    /// Pause avant chaque nœud.
    Step,
    /// Court jusqu'au prochain point d'arrêt.
    Run,
}

const PREVIEW_MAX_ROWS: usize = 50;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Boucle de debug : lit les commandes, exécute nœud par nœud, émet les événements.
pub async fn debug_run(
    template: Template,
    opts: RunOptions,
    breakpoints: HashSet<String>,
    watch_vars: Vec<String>,
    mut commands: mpsc::Receiver<DebugSignal>,
    events: mpsc::Sender<proto::DebugEvent>,
) {
    let exec_id = opts.execution_id.clone();
    let emitter = DebugEmitter {
        exec_id: exec_id.clone(),
        events,
    };
    let started = Instant::now();

    let var_ctx = VarContext::build(&template, &opts.variables, &opts.execution_id);
    let connections: Arc<HashMap<String, Value>> = Arc::new(
        opts.connections
            .iter()
            .filter_map(|(id, raw)| serde_json::from_str(raw).ok().map(|v| (id.clone(), v)))
            .collect(),
    );
    let plugins = Arc::new(opts.plugins.clone());
    let sub_templates = Arc::new(opts.sub_templates.clone());
    let variables = Arc::new(opts.variables.clone());

    // Degrés entrants (comme l'orchestrateur, mais parcours séquentiel).
    let mut remaining: HashMap<String, usize> =
        template.nodes.iter().map(|n| (n.id.clone(), 0)).collect();
    for edge in &template.edges {
        if let Some(d) = remaining.get_mut(&edge.target) {
            *d += 1;
        }
    }
    let mut pending: HashMap<String, HashMap<String, Batch>> = HashMap::new();
    let mut done: HashSet<String> = HashSet::new();
    let mut ready: Vec<String> = remaining
        .iter()
        .filter(|(_, d)| **d == 0)
        .map(|(id, _)| id.clone())
        .collect();

    let mut mode = Mode::Step; // démarre en pause avant le premier nœud
    let mut rows_processed = 0u64;

    while done.len() < template.nodes.len() {
        ready.sort();
        let Some(node_id) = ready.first().cloned() else {
            break; // plus rien d'atteignable
        };

        // Pause ?
        let pause = matches!(mode, Mode::Step) || breakpoints.contains(&node_id);
        if pause {
            emitter
                .send(proto::debug_event::Event::BreakpointHit(
                    proto::BreakpointHit {
                        node_id: node_id.clone(),
                    },
                ))
                .await;
            match commands.recv().await {
                Some(DebugSignal::Step) => mode = Mode::Step,
                Some(DebugSignal::Continue) => mode = Mode::Run,
                Some(DebugSignal::Stop) | None => {
                    emitter
                        .relay(proto::execution_event::Event::Failed(
                            proto::PipelineFailed {
                                error_message: "debug arrêté".into(),
                                failed_node_id: node_id.clone(),
                            },
                        ))
                        .await;
                    return;
                }
            }
        }

        ready.retain(|id| id != &node_id);
        let node = template.node(&node_id).expect("nœud validé").clone();
        let config = match var_ctx.substitute(&node.config) {
            Ok(c) => c,
            Err(e) => {
                emitter.fail(&node_id, e.to_string()).await;
                return;
            }
        };
        let inputs = pending.remove(&node_id).unwrap_or_default();
        let env = NodeEnv {
            parallelism: 1,
            data_dir: opts.data_dir.clone(),
            max_memory_mb: opts.max_memory_mb,
            js_runtime_wasm: opts.js_runtime_wasm.clone(),
            py_runtime_wasm: opts.py_runtime_wasm.clone(),
            connections: connections.clone(),
            plugins: plugins.clone(),
            sub_templates: sub_templates.clone(),
            variables: variables.clone(),
            upstream_input: Arc::new(Vec::new()),
            depth: 0,
        dry_run: false,
        };

        emitter
            .relay(proto::execution_event::Event::NodeStarted(
                proto::NodeStarted {
                    node_id: node_id.clone(),
                },
            ))
            .await;
        let node_started = Instant::now();
        let result = nodes::execute(&node.node_type, &config, &inputs, &env).await;
        let duration_ms = node_started.elapsed().as_millis() as u64;

        match result {
            Ok(outputs) => {
                let rows_out: u64 = outputs.values().map(|b| b.len() as u64).sum();
                rows_processed += rows_out;
                emitter
                    .relay(proto::execution_event::Event::NodeCompleted(
                        proto::NodeCompleted {
                            node_id: node_id.clone(),
                            duration_ms,
                            rows_out,
                            bytes_out: 0,
                        },
                    ))
                    .await;
                emitter
                    .send(proto::debug_event::Event::DataAvailable(
                        proto::DebugDataAvailable {
                            node_id: node_id.clone(),
                            input_json: preview_map(&inputs),
                            output_json: preview_map(&outputs),
                            watched_variables: watched(&opts.variables, &watch_vars),
                        },
                    ))
                    .await;

                // Routage vers l'aval.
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
                done.insert(node_id.clone());
            }
            Err(e) => {
                emitter.fail(&node_id, e.to_string()).await;
                return;
            }
        }
    }

    emitter
        .relay(proto::execution_event::Event::Completed(
            proto::PipelineCompleted {
                duration_ms: started.elapsed().as_millis() as u64,
                rows_processed,
                bytes_processed: 0,
            },
        ))
        .await;
}

struct DebugEmitter {
    exec_id: String,
    events: mpsc::Sender<proto::DebugEvent>,
}

impl DebugEmitter {
    async fn send(&self, event: proto::debug_event::Event) {
        let _ = self
            .events
            .send(proto::DebugEvent {
                execution_id: self.exec_id.clone(),
                timestamp_ms: now_ms(),
                event: Some(event),
            })
            .await;
    }

    /// Relaie un événement d'exécution standard, enveloppé dans un DebugEvent.
    async fn relay(&self, event: proto::execution_event::Event) {
        self.send(proto::debug_event::Event::ExecutionEvent(
            proto::ExecutionEvent {
                execution_id: self.exec_id.clone(),
                timestamp_ms: now_ms(),
                event: Some(event),
            },
        ))
        .await;
    }

    async fn fail(&self, node_id: &str, message: String) {
        self.relay(proto::execution_event::Event::NodeFailed(
            proto::NodeFailed {
                node_id: node_id.to_string(),
                error_message: message.clone(),
                pipeline_stopped: true,
            },
        ))
        .await;
        self.relay(proto::execution_event::Event::Failed(
            proto::PipelineFailed {
                error_message: message,
                failed_node_id: node_id.to_string(),
            },
        ))
        .await;
    }
}

/// Sérialise une map port→lignes en JSON, plafonnée pour l'inspection.
fn preview_map(map: &HashMap<String, Batch>) -> String {
    let mut obj = serde_json::Map::new();
    for (port, batch) in map {
        let rows: Vec<Value> = batch.iter().take(PREVIEW_MAX_ROWS).cloned().collect();
        obj.insert(port.clone(), Value::Array(rows));
    }
    Value::Object(obj).to_string()
}

/// Valeurs des variables surveillées (toutes si la liste est vide).
fn watched(vars: &HashMap<String, String>, names: &[String]) -> HashMap<String, String> {
    if names.is_empty() {
        return vars.clone();
    }
    names
        .iter()
        .filter_map(|n| vars.get(n).map(|v| (n.clone(), v.clone())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    async fn collect_until_pause(
        events: &mut mpsc::Receiver<proto::DebugEvent>,
    ) -> Vec<proto::DebugEvent> {
        let mut out = Vec::new();
        while let Some(e) = events.recv().await {
            let is_bp = matches!(e.event, Some(proto::debug_event::Event::BreakpointHit(_)));
            out.push(e);
            if is_bp {
                break;
            }
        }
        out
    }

    fn opts(id: &str) -> RunOptions {
        RunOptions {
            execution_id: id.into(),
            variables: HashMap::new(),
            max_execution_time_s: 30,
            max_parallel_branches: 1,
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
        }
    }

    #[tokio::test]
    async fn steps_through_nodes_and_emits_data() {
        let template = Template::parse(
            &json!({
                "nodes": [
                    { "id": "src", "type": "input/inline",
                      "config": { "rows": [{ "n": 1 }, { "n": 2 }] } },
                    { "id": "keep", "type": "transform/filter",
                      "config": { "condition": "row.n >= 2" } }
                ],
                "edges": [{ "source": "src", "target": "keep" }]
            })
            .to_string(),
        )
        .unwrap();

        let (cmd_tx, cmd_rx) = mpsc::channel(8);
        let (evt_tx, mut evt_rx) = mpsc::channel(64);
        let handle = tokio::spawn(debug_run(
            template,
            opts("dbg"),
            HashSet::new(),
            Vec::new(),
            cmd_rx,
            evt_tx,
        ));

        // Pause initiale : point d'arrêt avant "src"
        let first = collect_until_pause(&mut evt_rx).await;
        let bp = first.last().unwrap();
        assert!(matches!(
            &bp.event,
            Some(proto::debug_event::Event::BreakpointHit(h)) if h.node_id == "src"
        ));

        // Step → exécute "src", émet ses données, puis pause avant "keep"
        cmd_tx.send(DebugSignal::Step).await.unwrap();
        let batch = collect_until_pause(&mut evt_rx).await;
        let data = batch.iter().find_map(|e| match &e.event {
            Some(proto::debug_event::Event::DataAvailable(d)) => Some(d),
            _ => None,
        });
        let data = data.expect("données de src");
        assert_eq!(data.node_id, "src");
        let out: Value = serde_json::from_str(&data.output_json).unwrap();
        assert_eq!(out["output"].as_array().unwrap().len(), 2);
        assert!(batch.iter().any(|e| matches!(
            &e.event,
            Some(proto::debug_event::Event::BreakpointHit(h)) if h.node_id == "keep"
        )));

        // Continue → exécute "keep" jusqu'à la fin (filtre → 1 ligne)
        cmd_tx.send(DebugSignal::Continue).await.unwrap();
        let mut completed = None;
        let mut keep_rows = None;
        while let Some(e) = evt_rx.recv().await {
            match &e.event {
                Some(proto::debug_event::Event::DataAvailable(d)) if d.node_id == "keep" => {
                    let out: Value = serde_json::from_str(&d.output_json).unwrap();
                    keep_rows = Some(out["output"].as_array().unwrap().len());
                }
                Some(proto::debug_event::Event::ExecutionEvent(ev)) => {
                    if let Some(proto::execution_event::Event::Completed(_)) = ev.event {
                        completed = Some(true);
                    }
                }
                _ => {}
            }
        }
        assert_eq!(keep_rows, Some(1), "filtre garde 1 ligne");
        assert_eq!(completed, Some(true), "pipeline terminé");
        handle.await.unwrap();
    }

    #[tokio::test]
    async fn continue_pauses_at_breakpoint() {
        let template = Template::parse(
            &json!({
                "nodes": [
                    { "id": "a", "type": "input/inline", "config": { "rows": [{ "n": 1 }] } },
                    { "id": "b", "type": "transform/passthrough" },
                    { "id": "c", "type": "transform/passthrough" }
                ],
                "edges": [
                    { "source": "a", "target": "b" },
                    { "source": "b", "target": "c" }
                ]
            })
            .to_string(),
        )
        .unwrap();

        let mut breakpoints = HashSet::new();
        breakpoints.insert("c".to_string());
        let (cmd_tx, cmd_rx) = mpsc::channel(8);
        let (evt_tx, mut evt_rx) = mpsc::channel(64);
        tokio::spawn(debug_run(
            template,
            opts("dbg2"),
            breakpoints,
            Vec::new(),
            cmd_rx,
            evt_tx,
        ));

        // Pause initiale sur "a" ; Continue → court jusqu'au breakpoint "c"
        let _ = collect_until_pause(&mut evt_rx).await;
        cmd_tx.send(DebugSignal::Continue).await.unwrap();
        let batch = collect_until_pause(&mut evt_rx).await;
        // a et b se sont exécutés, on est en pause sur c
        assert!(batch.iter().any(|e| matches!(
            &e.event,
            Some(proto::debug_event::Event::BreakpointHit(h)) if h.node_id == "c"
        )));
        let ran: Vec<String> = batch
            .iter()
            .filter_map(|e| match &e.event {
                Some(proto::debug_event::Event::ExecutionEvent(ev)) => match &ev.event {
                    Some(proto::execution_event::Event::NodeCompleted(n)) => {
                        Some(n.node_id.clone())
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect();
        assert!(ran.contains(&"a".to_string()) && ran.contains(&"b".to_string()));
        assert!(!ran.contains(&"c".to_string()), "c pas encore exécuté");
    }
}
