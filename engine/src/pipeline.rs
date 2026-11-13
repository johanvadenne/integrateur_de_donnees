//! ExecutePipeline trivial (FT-05 P2) : inline → filter / script / passthrough.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Map, Value};

use crate::scripts;

#[derive(Debug, Clone)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    pub fn row_count(&self) -> u64 {
        self.rows.len() as u64
    }

    pub fn to_objects(&self) -> Vec<Value> {
        self.rows
            .iter()
            .map(|row| {
                let mut map = Map::new();
                for (i, h) in self.headers.iter().enumerate() {
                    map.insert(
                        h.clone(),
                        Value::String(row.get(i).cloned().unwrap_or_default()),
                    );
                }
                Value::Object(map)
            })
            .collect()
    }

    pub fn from_objects(objs: &[Map<String, Value>]) -> Self {
        let mut headers = Vec::new();
        for map in objs {
            for k in map.keys() {
                if !headers.iter().any(|h| h == k) {
                    headers.push(k.clone());
                }
            }
        }
        let rows = objs
            .iter()
            .map(|map| {
                headers
                    .iter()
                    .map(|h| match map.get(h) {
                        Some(Value::String(s)) => s.clone(),
                        Some(Value::Number(n)) => n.to_string(),
                        Some(Value::Bool(b)) => b.to_string(),
                        Some(Value::Null) | None => String::new(),
                        Some(other) => other.to_string(),
                    })
                    .collect()
            })
            .collect();
        Self { headers, rows }
    }
}

#[derive(Debug, Clone)]
pub enum PipelineEvent {
    NodeStarted {
        node_id: String,
        node_type: String,
    },
    NodeCompleted {
        node_id: String,
        duration_ms: u64,
        rows_out: u64,
    },
    NodeFailed {
        node_id: String,
        error_message: String,
    },
    Log {
        node_id: String,
        level: String,
        message: String,
    },
    Completed {
        duration_ms: u64,
        rows_processed: u64,
        output_json: String,
    },
    Failed {
        error_message: String,
        cancelled: bool,
    },
}

#[derive(Clone)]
struct Edge {
    source: String,
    target: String,
}

pub fn run_pipeline(
    graph_json: &str,
    fuel: u64,
    max_memory_mb: u64,
    cancel: &AtomicBool,
    mut emit: impl FnMut(PipelineEvent),
) -> Result<()> {
    let started = Instant::now();
    let graph: Value = serde_json::from_str(graph_json)
        .map_err(|e| anyhow!("graph_json invalide : {e}"))?;
    let nodes = graph
        .get("nodes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let edges_raw = graph
        .get("edges")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    if nodes.is_empty() {
        bail!("flux vide");
    }

    let mut by_id: HashMap<String, Value> = HashMap::new();
    for n in &nodes {
        let id = n
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("nœud sans id"))?
            .to_string();
        by_id.insert(id, n.clone());
    }

    let mut edges = Vec::new();
    for e in &edges_raw {
        let source = e
            .get("source")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("edge.source manquant"))?
            .to_string();
        let target = e
            .get("target")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("edge.target manquant"))?
            .to_string();
        edges.push(Edge { source, target });
    }

    let order = topo_order(&by_id, &edges)?;
    let mut outputs: HashMap<String, Table> = HashMap::new();
    let mut last_rows = 0u64;

    for id in order {
        if cancel.load(Ordering::SeqCst) {
            emit(PipelineEvent::Failed {
                error_message: "cancelled".into(),
                cancelled: true,
            });
            return Ok(());
        }

        let node = by_id
            .get(&id)
            .ok_or_else(|| anyhow!("nœud introuvable : {id}"))?;
        let ntype = node_type(node);
        let cfg = node.get("config").cloned().unwrap_or(json!({}));

        emit(PipelineEvent::NodeStarted {
            node_id: id.clone(),
            node_type: ntype.clone(),
        });
        emit(PipelineEvent::Log {
            node_id: id.clone(),
            level: "info".into(),
            message: format!("démarrage {ntype}"),
        });

        let step_start = Instant::now();
        let result = run_node(
            &ntype,
            &cfg,
            &id,
            &edges,
            &outputs,
            fuel,
            max_memory_mb,
            cancel,
        );

        match result {
            Ok(table) => {
                let rows_out = table.row_count();
                last_rows = rows_out;
                outputs.insert(id.clone(), table);
                emit(PipelineEvent::NodeCompleted {
                    node_id: id.clone(),
                    duration_ms: step_start.elapsed().as_millis() as u64,
                    rows_out,
                });
            }
            Err(e) => {
                let msg = e.to_string();
                let cancelled = msg.contains("cancelled") || cancel.load(Ordering::SeqCst);
                emit(PipelineEvent::NodeFailed {
                    node_id: id.clone(),
                    error_message: msg.clone(),
                });
                emit(PipelineEvent::Failed {
                    error_message: msg,
                    cancelled,
                });
                return Ok(());
            }
        }
    }

    let output_json = outputs
        .values()
        .last()
        .map(|t| json!({ "headers": t.headers, "rows": t.rows }).to_string())
        .unwrap_or_else(|| "null".into());

    emit(PipelineEvent::Completed {
        duration_ms: started.elapsed().as_millis() as u64,
        rows_processed: last_rows,
        output_json,
    });
    Ok(())
}

fn run_node(
    ntype: &str,
    cfg: &Value,
    id: &str,
    edges: &[Edge],
    outputs: &HashMap<String, Table>,
    fuel: u64,
    max_memory_mb: u64,
    cancel: &AtomicBool,
) -> Result<Table> {
    match ntype {
        "inline" | "const" => {
            let headers = cfg
                .get("headers")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            if let Some(rows) = cfg.get("rows").and_then(Value::as_array) {
                let table_rows: Vec<Vec<String>> = rows
                    .iter()
                    .filter_map(|r| r.as_array())
                    .map(|r| {
                        r.iter()
                            .map(|c| match c {
                                Value::String(s) => s.clone(),
                                other => other.to_string(),
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect();
                let headers = if headers.is_empty() {
                    (0..table_rows.first().map(|r| r.len()).unwrap_or(0))
                        .map(|i| format!("c{i}"))
                        .collect()
                } else {
                    headers
                };
                return Ok(Table {
                    headers,
                    rows: table_rows,
                });
            }
            if let Some(objs) = cfg.get("rows_json") {
                let arr: Vec<Map<String, Value>> = match objs {
                    Value::String(s) => serde_json::from_str(s)?,
                    Value::Array(a) => a
                        .iter()
                        .filter_map(|v| v.as_object().cloned())
                        .collect(),
                    other => bail!("rows_json invalide : {other}"),
                };
                return Ok(Table::from_objects(&arr));
            }
            bail!("inline : headers/rows ou rows_json requis");
        }
        "passthrough" => {
            let input = require_one_input(id, edges, outputs)?;
            Ok(input)
        }
        "filter" => {
            let input = require_one_input(id, edges, outputs)?;
            let lang = cfg
                .get("language")
                .and_then(Value::as_str)
                .unwrap_or("javascript");
            let expr = cfg
                .get("expression")
                .or_else(|| cfg.get("source"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if expr.is_empty() {
                bail!("filter : expression vide");
            }
            let mut kept = Vec::new();
            for row in &input.rows {
                if cancel.load(Ordering::SeqCst) {
                    bail!("cancelled");
                }
                let obj = row_object(&input.headers, row);
                let out = scripts::eval_guest_cancellable(
                    lang,
                    "filter",
                    expr,
                    &[obj],
                    fuel,
                    max_memory_mb,
                    Some(cancel),
                )?;
                if as_bool(&out) {
                    kept.push(row.clone());
                }
            }
            Ok(Table {
                headers: input.headers,
                rows: kept,
            })
        }
        "script" => {
            let input = require_one_input(id, edges, outputs)?;
            let lang = cfg
                .get("language")
                .and_then(Value::as_str)
                .unwrap_or("javascript");
            let mode = cfg
                .get("mode")
                .and_then(Value::as_str)
                .unwrap_or("batch");
            let source = cfg
                .get("source")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if source.is_empty() {
                bail!("script : code vide");
            }
            let objs = input.to_objects();
            let out = match mode {
                "row" => {
                    let mut maps = Vec::new();
                    for obj in objs {
                        if cancel.load(Ordering::SeqCst) {
                            bail!("cancelled");
                        }
                        let v = scripts::eval_guest_cancellable(
                            lang,
                            "row",
                            source,
                            &[obj],
                            fuel,
                            max_memory_mb,
                            Some(cancel),
                        )?;
                        match v {
                            Value::Object(m) => maps.push(m),
                            other => bail!("script row : objet attendu, reçu {other}"),
                        }
                    }
                    maps
                }
                "batch" => {
                    let v = scripts::eval_guest_cancellable(
                        lang,
                        "batch",
                        source,
                        &objs,
                        fuel,
                        max_memory_mb,
                        Some(cancel),
                    )?;
                    match v {
                        Value::Array(arr) => arr
                            .into_iter()
                            .map(|item| match item {
                                Value::Object(m) => Ok(m),
                                other => Err(anyhow!("script batch : objet attendu ({other})")),
                            })
                            .collect::<Result<Vec<_>>>()?,
                        other => bail!("script batch : tableau attendu, reçu {other}"),
                    }
                }
                other => bail!("mode script inconnu : {other}"),
            };
            Ok(Table::from_objects(&out))
        }
        other => bail!(
            "type de nœud non supporté dans l’engine : {other} (inline|filter|script|passthrough)"
        ),
    }
}

fn require_one_input(
    id: &str,
    edges: &[Edge],
    outputs: &HashMap<String, Table>,
) -> Result<Table> {
    let sources: Vec<_> = edges
        .iter()
        .filter(|e| e.target == id)
        .map(|e| e.source.clone())
        .collect();
    if sources.is_empty() {
        bail!("aucune entrée pour {id}");
    }
    if sources.len() > 1 {
        bail!("plusieurs entrées pour {id} (non supporté v0)");
    }
    outputs
        .get(&sources[0])
        .cloned()
        .ok_or_else(|| anyhow!("sortie amont absente pour {id}"))
}

fn row_object(headers: &[String], row: &[String]) -> Value {
    let mut map = Map::new();
    for (i, h) in headers.iter().enumerate() {
        map.insert(
            h.clone(),
            Value::String(row.get(i).cloned().unwrap_or_default()),
        );
    }
    Value::Object(map)
}

fn as_bool(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
        Value::String(s) => !s.is_empty() && s != "0" && s != "false",
        Value::Null => false,
        _ => true,
    }
}

fn node_type(node: &Value) -> String {
    node.get("type")
        .or_else(|| node.get("module"))
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_ascii_lowercase()
}

fn topo_order(by_id: &HashMap<String, Value>, edges: &[Edge]) -> Result<Vec<String>> {
    let mut indeg: HashMap<String, usize> = by_id.keys().map(|k| (k.clone(), 0)).collect();
    let mut adj: HashMap<String, Vec<String>> = HashMap::new();
    for e in edges {
        if !by_id.contains_key(&e.source) || !by_id.contains_key(&e.target) {
            continue;
        }
        *indeg.entry(e.target.clone()).or_default() += 1;
        adj.entry(e.source.clone())
            .or_default()
            .push(e.target.clone());
    }
    let mut q: VecDeque<String> = indeg
        .iter()
        .filter(|(_, d)| **d == 0)
        .map(|(k, _)| k.clone())
        .collect();
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    while let Some(n) = q.pop_front() {
        if !seen.insert(n.clone()) {
            continue;
        }
        out.push(n.clone());
        if let Some(nexts) = adj.get(&n) {
            for t in nexts {
                if let Some(d) = indeg.get_mut(t) {
                    *d = d.saturating_sub(1);
                    if *d == 0 {
                        q.push_back(t.clone());
                    }
                }
            }
        }
    }
    if out.len() != by_id.len() {
        bail!("cycle détecté dans le graphe");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn trivial_inline_passthrough() {
        let graph = json!({
            "nodes": [
                {"id": "a", "type": "inline", "config": {
                    "headers": ["n"],
                    "rows": [["1"], ["2"]]
                }},
                {"id": "b", "type": "passthrough", "config": {}}
            ],
            "edges": [{"source": "a", "target": "b"}]
        })
        .to_string();
        let cancel = AtomicBool::new(false);
        let events = Mutex::new(Vec::new());
        run_pipeline(&graph, 0, 64, &cancel, |ev| {
            events.lock().unwrap().push(ev);
        })
        .unwrap();
        let evs = events.lock().unwrap();
        assert!(evs.iter().any(|e| matches!(e, PipelineEvent::Completed { .. })));
    }

    #[test]
    fn trivial_inline_filter_js() {
        if !crate::scripts::js_ready() {
            eprintln!("js_runtime.wasm absent — test sauté");
            return;
        }
        let graph = json!({
            "nodes": [
                {"id": "src", "type": "inline", "config": {
                    "headers": ["n"],
                    "rows": [["1"], ["3"], ["2"]]
                }},
                {"id": "f", "type": "filter", "config": {
                    "language": "javascript",
                    "expression": "Number(row.n) > 1"
                }}
            ],
            "edges": [{"source": "src", "target": "f"}]
        })
        .to_string();
        let cancel = AtomicBool::new(false);
        let events = Mutex::new(Vec::new());
        run_pipeline(&graph, 0, 128, &cancel, |ev| {
            events.lock().unwrap().push(ev);
        })
        .unwrap();
        let evs = events.lock().unwrap();
        let completed = evs.iter().find_map(|e| match e {
            PipelineEvent::Completed {
                rows_processed,
                output_json,
                ..
            } => Some((*rows_processed, output_json.clone())),
            _ => None,
        });
        let (rows, out) = completed.expect("completed");
        assert_eq!(rows, 2, "{out}");
    }
}
