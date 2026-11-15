//! Exécution synchrone d’un flux (FT-07 / FT-11 v0).
//! Chemin linéaire source → filter → transform → target (+ join basique).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::connections::{decrypt_credentials, load_row};
use crate::connectors;
use crate::error::AppError;
use crate::expr;
use crate::script_runtime;
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct RunResult {
    pub ok: bool,
    pub message: String,
    pub rows_read: usize,
    pub rows_written: usize,
    pub steps: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEvent {
    pub at: DateTime<Utc>,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct NodeLog {
    pub node_id: String,
    pub node_type: String,
    pub label: String,
    pub status: String,
    pub events: Vec<LogEvent>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct LogTree {
    pub nodes: Vec<NodeLog>,
}

#[derive(Clone, Debug)]
struct Table {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

#[derive(Clone)]
struct EdgeRef {
    source: String,
    source_port: String,
    target: String,
    target_port: String,
}

fn out_key(node_id: &str, port: &str) -> String {
    format!("{node_id}::{port}")
}

fn put_table(outputs: &mut HashMap<String, Table>, node_id: &str, port: &str, table: Table) {
    outputs.insert(out_key(node_id, port), table.clone());
    if port == "output" {
        outputs.insert(node_id.to_string(), table);
    }
}

pub async fn run_graph(
    state: &AppState,
    environment_id: Uuid,
    graph: &Value,
) -> Result<RunResult, AppError> {
    let (result, _, _) =
        execute_graph(state, environment_id, graph, None, true, None, None).await?;
    Ok(result)
}

pub async fn run_graph_traced(
    state: &AppState,
    environment_id: Uuid,
    graph: &Value,
    execution_id: Option<Uuid>,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<(RunResult, LogTree, Option<SchemaDrift>), AppError> {
    let (result, outputs, tree) =
        execute_graph(state, environment_id, graph, None, true, execution_id, cancel).await?;
    let drift = compute_execution_drift(graph, &outputs);
    Ok((result, tree, drift))
}

/// FT-77 — drift agrégé sur nœuds Source/connexion avec `fields` déclarés.
fn compute_execution_drift(
    graph: &Value,
    outputs: &HashMap<String, Table>,
) -> Option<SchemaDrift> {
    let nodes = graph.get("nodes").and_then(Value::as_array)?;
    let mut added = HashSet::new();
    let mut removed = HashSet::new();
    for node in nodes {
        let cfg = node.get("config")?;
        let expected: Vec<String> = cfg
            .get("fields")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|f| {
                        f.get("name")
                            .and_then(Value::as_str)
                            .or_else(|| f.as_str())
                            .map(|s| s.to_string())
                    })
                    .collect()
            })
            .unwrap_or_default();
        if expected.is_empty() {
            continue;
        }
        let id = node.get("id").and_then(Value::as_str)?;
        let Some(table) = collect_node_table(outputs, id) else {
            continue;
        };
        let actual: HashSet<_> = table.headers.iter().cloned().collect();
        let exp: HashSet<_> = expected.into_iter().collect();
        for a in actual.difference(&exp) {
            added.insert(a.clone());
        }
        for r in exp.difference(&actual) {
            removed.insert(r.clone());
        }
    }
    if added.is_empty() && removed.is_empty() {
        None
    } else {
        let mut added: Vec<_> = added.into_iter().collect();
        let mut removed: Vec<_> = removed.into_iter().collect();
        added.sort();
        removed.sort();
        Some(SchemaDrift { added, removed })
    }
}

#[derive(Debug, Serialize)]
pub struct NodeTestPreview {
    pub fields: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Serialize)]
pub struct SchemaDrift {
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct NodeTestResult {
    pub ok: bool,
    pub message: String,
    pub preview: Option<NodeTestPreview>,
    pub schema_drift: Option<SchemaDrift>,
}

pub async fn test_node(
    state: &AppState,
    environment_id: Uuid,
    graph: &Value,
    node_id: &str,
    limit: usize,
) -> Result<NodeTestResult, AppError> {
    let (_run, outputs, _) =
        execute_graph(state, environment_id, graph, Some(node_id), false, None, None).await?;
    let node = graph
        .get("nodes")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .find(|n| n.get("id").and_then(Value::as_str) == Some(node_id))
        })
        .ok_or_else(|| AppError::BadRequest(format!("nœud introuvable : {node_id}")))?;
    let cfg = node.get("config").cloned().unwrap_or(json!({}));
    let table = collect_node_table(&outputs, node_id).ok_or_else(|| {
        AppError::BadRequest(format!(
            "aucune donnée produite par « {} »",
            label_of(node)
        ))
    })?;
    let expected: Vec<String> = cfg
        .get("fields")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|f| {
                    f.get("name")
                        .and_then(Value::as_str)
                        .or_else(|| f.as_str())
                        .map(|s| s.to_string())
                })
                .collect()
        })
        .unwrap_or_default();
    let drift = if expected.is_empty() {
        None
    } else {
        let actual: std::collections::HashSet<_> = table.headers.iter().cloned().collect();
        let exp: std::collections::HashSet<_> = expected.iter().cloned().collect();
        let added: Vec<_> = actual.difference(&exp).cloned().collect();
        let removed: Vec<_> = exp.difference(&actual).cloned().collect();
        if added.is_empty() && removed.is_empty() {
            None
        } else {
            Some(SchemaDrift { added, removed })
        }
    };
    let lim = if limit == 0 { 20 } else { limit.min(200) };
    let rows: Vec<Vec<String>> = table.rows.into_iter().take(lim).collect();
    let n = rows.len();
    Ok(NodeTestResult {
        ok: true,
        message: format!("Aperçu — {n} ligne(s)"),
        preview: Some(NodeTestPreview {
            fields: table.headers,
            rows,
        }),
        schema_drift: drift,
    })
}

fn collect_node_table(outputs: &HashMap<String, Table>, node_id: &str) -> Option<Table> {
    if let Some(t) = outputs.get(node_id) {
        return Some(t.clone());
    }
    if let Some(t) = outputs.get(&out_key(node_id, "output")) {
        return Some(t.clone());
    }
    let prefix = format!("{node_id}::");
    let mut parts: Vec<(String, Table)> = outputs
        .iter()
        .filter_map(|(k, v)| {
            k.strip_prefix(&prefix)
                .map(|port| (port.to_string(), v.clone()))
        })
        .collect();
    if parts.is_empty() {
        return None;
    }
    parts.sort_by(|a, b| a.0.cmp(&b.0));
    let mut headers = vec!["_port".to_string()];
    headers.extend(parts[0].1.headers.clone());
    let mut rows = Vec::new();
    for (port, table) in parts {
        for row in table.rows {
            let mut out = vec![port.clone()];
            out.extend(row);
            rows.push(out);
        }
    }
    Some(Table { headers, rows })
}

fn cancelled(cancel: &Option<Arc<AtomicBool>>) -> bool {
    cancel
        .as_ref()
        .is_some_and(|c| c.load(Ordering::SeqCst))
}

fn eval_ctx<'a>(
    state: &'a AppState,
    execution_id: Option<Uuid>,
    cancel: &'a Option<Arc<AtomicBool>>,
) -> Option<script_runtime::EvalCtx<'a>> {
    let execution_id = execution_id?;
    Some(script_runtime::EvalCtx {
        state,
        execution_id,
        cancel: cancel.as_deref(),
    })
}

async fn execute_graph(
    state: &AppState,
    environment_id: Uuid,
    graph: &Value,
    stop_at: Option<&str>,
    write_targets: bool,
    execution_id: Option<Uuid>,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<(RunResult, HashMap<String, Table>, LogTree), AppError> {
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
        return Err(AppError::BadRequest("flux vide".into()));
    }

    let mut by_id: HashMap<String, Value> = HashMap::new();
    for n in &nodes {
        let id = n
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::BadRequest("nœud sans id".into()))?
            .to_string();
        by_id.insert(id, n.clone());
    }

    let mut edges: Vec<EdgeRef> = Vec::new();
    for e in &edges_raw {
        let source = e
            .get("source")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::BadRequest("edge.source manquant".into()))?
            .to_string();
        let target = e
            .get("target")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::BadRequest("edge.target manquant".into()))?
            .to_string();
        let source_port = e
            .get("source_port")
            .or_else(|| e.get("sourceOutput"))
            .and_then(Value::as_str)
            .unwrap_or("output")
            .to_string();
        let target_port = e
            .get("target_port")
            .or_else(|| e.get("targetInput"))
            .and_then(Value::as_str)
            .unwrap_or("input")
            .to_string();
        edges.push(EdgeRef {
            source,
            source_port,
            target,
            target_port,
        });
    }

    if edges.is_empty() {
        return Err(AppError::BadRequest(
            "aucune liaison dans le flux".into(),
        ));
    }

    let order = topo_order(&by_id, &edges)?;
    let mut outputs: HashMap<String, Table> = HashMap::new();
    let mut steps = Vec::new();
    let mut log_nodes: Vec<NodeLog> = Vec::new();
    let mut total_read = 0usize;
    let mut total_written = 0usize;
    // FT-34 : payload webhook injecté une fois sur le premier nœud source.
    let mut webhook_rows: Option<Vec<Vec<String>>> = graph
        .get("_webhook_rows")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok());

    for id in order {
        if cancelled(&cancel) {
            return Err(AppError::Cancelled);
        }

        let node = by_id
            .get(&id)
            .ok_or_else(|| AppError::BadRequest(format!("nœud introuvable : {id}")))?;
        let ntype = node_type(node);
        let cfg = node.get("config").cloned().unwrap_or(json!({}));
        let label = label_of(node);
        let step_before = steps.len();
        let ctx = eval_ctx(state, execution_id, &cancel);

        match ntype.as_str() {
            "source" => {
                let tables = if let Some(rows) = webhook_rows.take() {
                    let table = rows_to_table(rows, "webhook")?;
                    vec![("output".into(), table)]
                } else {
                    read_source_ports(state, environment_id, &cfg).await?
                };
                let mut n_total = 0usize;
                for (port, table) in tables {
                    n_total += table.rows.len();
                    put_table(&mut outputs, &id, &port, table);
                }
                total_read += n_total;
                steps.push(format!("{} : {n_total} ligne(s) lue(s)", label_of(node)));
            }
            "connection" if connection_is_read(&cfg) => {
                let tables = if let Some(rows) = webhook_rows.take() {
                    let table = rows_to_table(rows, "webhook")?;
                    vec![("output".into(), table)]
                } else {
                    read_source_ports(state, environment_id, &cfg).await?
                };
                let mut n_total = 0usize;
                for (port, table) in tables {
                    n_total += table.rows.len();
                    put_table(&mut outputs, &id, &port, table);
                }
                total_read += n_total;
                steps.push(format!("{} : {n_total} ligne(s) lue(s)", label_of(node)));
            }
            "connection" => {
                let input = require_one_input(&id, &edges, &outputs)?;
                if cancelled(&cancel) {
                    return Err(AppError::Cancelled);
                }
                if write_targets {
                    let written =
                        write_target(state, environment_id, node, &cfg, &input, &mut steps).await?;
                    total_written += written;
                } else {
                    steps.push(format!("{} : aperçu (pas d’écriture)", label_of(node)));
                }
                put_table(&mut outputs, &id, "output", input);
            }
            "filter" => {
                let raw = require_one_input(&id, &edges, &outputs)?;
                let input = apply_incoming(&raw, &cfg)?;
                let lang = cfg
                    .get("language")
                    .and_then(Value::as_str)
                    .unwrap_or("expression")
                    .trim()
                    .to_ascii_lowercase();
                let expr_s = cfg
                    .get("expression")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if expr_s.is_empty() {
                    return Err(AppError::BadRequest(format!(
                        "{} : expression vide",
                        label_of(node)
                    )));
                }
                let mut kept = Vec::new();
                match lang.as_str() {
                    "expression" | "" => {
                        for row in &input.rows {
                            if cancelled(&cancel) {
                                return Err(AppError::Cancelled);
                            }
                            let map = row_map(&input.headers, row);
                            if expr::eval_bool(expr_s, &map)? {
                                kept.push(row.clone());
                            }
                        }
                    }
                    "javascript" | "js" | "python" | "py" | "rust" => {
                        for row in &input.rows {
                            if cancelled(&cancel) {
                                return Err(AppError::Cancelled);
                            }
                            if script_runtime::filter_row(
                                &lang,
                                expr_s,
                                &input.headers,
                                row,
                                ctx.as_ref(),
                            )
                            .await?
                            {
                                kept.push(row.clone());
                            }
                        }
                    }
                    other => {
                        return Err(AppError::BadRequest(format!(
                            "{} : langage filtre « {other} » inconnu",
                            label_of(node)
                        )));
                    }
                }
                steps.push(format!(
                    "{} : {} → {} ligne(s)",
                    label_of(node),
                    input.rows.len(),
                    kept.len()
                ));
                put_table(
                    &mut outputs,
                    &id,
                    "output",
                    Table {
                        headers: input.headers.clone(),
                        rows: kept,
                    },
                );
            }
            "transform" => {
                let raw = require_one_input(&id, &edges, &outputs)?;
                let input = apply_incoming(&raw, &cfg)?;
                let vars = parse_variables(cfg.get("variables").or_else(|| cfg.get("rules")));
                let mut headers = input.headers.clone();
                for (name, _) in &vars {
                    if !headers.iter().any(|h| h == name) {
                        headers.push(name.clone());
                    }
                }
                let mut out_rows = Vec::with_capacity(input.rows.len());
                for row in &input.rows {
                    let mut map = row_map(&input.headers, row);
                    for (name, expression) in &vars {
                        let val = if expression.trim().is_empty() {
                            String::new()
                        } else {
                            expr::eval_to_string(expression, &map)?
                        };
                        map.insert(name.clone(), val);
                    }
                    let mut out = Vec::with_capacity(headers.len());
                    for h in &headers {
                        out.push(map.get(h).cloned().unwrap_or_default());
                    }
                    out_rows.push(out);
                }
                steps.push(format!(
                    "{} : {} variable(s), {} ligne(s)",
                    label_of(node),
                    vars.len(),
                    out_rows.len()
                ));
                put_table(
                    &mut outputs,
                    &id,
                    "output",
                    Table {
                        headers,
                        rows: out_rows,
                    },
                );
            }
            "join" => {
                let (left, right) = require_join_inputs(&id, &edges, &outputs)?;
                let join_type = cfg
                    .get("join_type")
                    .and_then(Value::as_str)
                    .unwrap_or("inner");
                let left_key = required_str(cfg.get("left_key"), "clé gauche")?;
                let right_key = required_str(cfg.get("right_key"), "clé droite")?;
                let prefix_right = cfg
                    .get("prefix_right")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let right_prefix = resolve_right_prefix(&cfg, &id, &edges, &by_id);
                let table = join_tables(
                    &left,
                    &right,
                    join_type,
                    &left_key,
                    &right_key,
                    prefix_right,
                    &right_prefix,
                )?;
                steps.push(format!(
                    "{} ({join_type}) : {} ligne(s)",
                    label_of(node),
                    table.rows.len()
                ));
                put_table(&mut outputs, &id, "output", table);
            }
            "sort" => {
                let raw = require_one_input(&id, &edges, &outputs)?;
                let input = apply_incoming(&raw, &cfg)?;
                let table = sort_table(&input, cfg.get("keys"))?;
                steps.push(format!(
                    "{} : {} ligne(s)",
                    label_of(node),
                    table.rows.len()
                ));
                put_table(&mut outputs, &id, "output", table);
            }
            "deduplicate" => {
                let raw = require_one_input(&id, &edges, &outputs)?;
                let input = apply_incoming(&raw, &cfg)?;
                let keep = cfg.get("keep").and_then(Value::as_str).unwrap_or("first");
                let table = dedupe_table(&input, cfg.get("keys"), keep)?;
                steps.push(format!(
                    "{} : {} → {} ligne(s)",
                    label_of(node),
                    input.rows.len(),
                    table.rows.len()
                ));
                put_table(&mut outputs, &id, "output", table);
            }
            "aggregate" => {
                let raw = require_one_input(&id, &edges, &outputs)?;
                let input = apply_incoming(&raw, &cfg)?;
                let table = aggregate_table(&input, &cfg)?;
                steps.push(format!(
                    "{} : {} groupe(s)",
                    label_of(node),
                    table.rows.len()
                ));
                put_table(&mut outputs, &id, "output", table);
            }
            "switch" => {
                let raw = require_one_input(&id, &edges, &outputs)?;
                let input = apply_incoming(&raw, &cfg)?;
                let field = required_str(cfg.get("field"), "champ switch")?;
                let cases = parse_case_values(cfg.get("cases"));
                let fi = input
                    .headers
                    .iter()
                    .position(|h| h == &field)
                    .ok_or_else(|| {
                        AppError::BadRequest(format!("champ switch introuvable : {field}"))
                    })?;
                let mut buckets: Vec<Vec<Vec<String>>> = cases.iter().map(|_| Vec::new()).collect();
                let mut default_rows = Vec::new();
                for row in &input.rows {
                    let val = row.get(fi).cloned().unwrap_or_default();
                    if let Some(idx) = cases.iter().position(|c| c == &val) {
                        buckets[idx].push(row.clone());
                    } else {
                        default_rows.push(row.clone());
                    }
                }
                for (i, rows) in buckets.into_iter().enumerate() {
                    put_table(
                        &mut outputs,
                        &id,
                        &format!("case_{i}"),
                        Table {
                            headers: input.headers.clone(),
                            rows,
                        },
                    );
                }
                put_table(
                    &mut outputs,
                    &id,
                    "default",
                    Table {
                        headers: input.headers.clone(),
                        rows: default_rows,
                    },
                );
                steps.push(format!("{} : aiguillage sur « {field} »", label_of(node)));
            }
            "if_else" => {
                let raw = require_one_input(&id, &edges, &outputs)?;
                let input = apply_incoming(&raw, &cfg)?;
                let expr_s = cfg
                    .get("expression")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if expr_s.is_empty() {
                    return Err(AppError::BadRequest(format!(
                        "{} : expression vide",
                        label_of(node)
                    )));
                }
                let mut yes = Vec::new();
                let mut no = Vec::new();
                for row in &input.rows {
                    let map = row_map(&input.headers, row);
                    if expr::eval_bool(expr_s, &map)? {
                        yes.push(row.clone());
                    } else {
                        no.push(row.clone());
                    }
                }
                put_table(
                    &mut outputs,
                    &id,
                    "true",
                    Table {
                        headers: input.headers.clone(),
                        rows: yes,
                    },
                );
                put_table(
                    &mut outputs,
                    &id,
                    "false",
                    Table {
                        headers: input.headers.clone(),
                        rows: no,
                    },
                );
                steps.push(format!("{} : branchement if/else", label_of(node)));
            }
            "script" => {
                let raw = require_one_input(&id, &edges, &outputs)?;
                let input = apply_incoming(&raw, &cfg)?;
                let table = run_script_node(node, &cfg, &input, ctx.as_ref(), &cancel).await?;
                steps.push(format!(
                    "{} : {} → {} ligne(s)",
                    label_of(node),
                    input.rows.len(),
                    table.rows.len()
                ));
                put_table(&mut outputs, &id, "output", table);
            }
            "target" => {
                let input = require_one_input(&id, &edges, &outputs)?;
                if cancelled(&cancel) {
                    return Err(AppError::Cancelled);
                }
                if write_targets {
                    let written =
                        write_target(state, environment_id, node, &cfg, &input, &mut steps).await?;
                    total_written += written;
                } else {
                    steps.push(format!("{} : aperçu (pas d’écriture)", label_of(node)));
                }
                put_table(&mut outputs, &id, "output", input);
            }
            other => {
                return Err(AppError::BadRequest(format!(
                    "type de module non supporté à l’exécution : {other}"
                )));
            }
        }

        let events: Vec<LogEvent> = steps[step_before..]
            .iter()
            .map(|message| LogEvent {
                at: Utc::now(),
                level: "info".into(),
                message: message.clone(),
            })
            .collect();
        log_nodes.push(NodeLog {
            node_id: id.clone(),
            node_type: ntype,
            label,
            status: "succeeded".into(),
            events,
        });

        if stop_at == Some(id.as_str()) {
            break;
        }
    }

    if write_targets
        && total_written == 0
        && !by_id.values().any(|n| is_write_node(n))
    {
        return Err(AppError::BadRequest("aucune cible dans le flux".into()));
    }

    let result = RunResult {
        ok: true,
        message: format!(
            "Exécution terminée — {total_read} lue(s), {total_written} écrite(s)"
        ),
        rows_read: total_read,
        rows_written: total_written,
        steps,
    };
    Ok((result, outputs, LogTree { nodes: log_nodes }))
}

fn node_type(node: &Value) -> String {
    node.get("type")
        .and_then(Value::as_str)
        .unwrap_or("source")
        .to_string()
}

/// Mode lecture/écriture du nœud `connection` (`mode` FT-06, sinon `operation` legacy).
fn connection_is_read(cfg: &Value) -> bool {
    let raw = cfg
        .get("mode")
        .or_else(|| cfg.get("operation"))
        .and_then(Value::as_str)
        .unwrap_or("read")
        .trim()
        .to_ascii_lowercase();
    !(raw == "write" || raw == "target")
}

fn is_write_node(node: &Value) -> bool {
    let t = node_type(node);
    if t == "target" {
        return true;
    }
    if t == "connection" {
        let cfg = node.get("config").cloned().unwrap_or(json!({}));
        return !connection_is_read(&cfg);
    }
    false
}

fn topo_order(
    by_id: &HashMap<String, Value>,
    edges: &[EdgeRef],
) -> Result<Vec<String>, AppError> {
    let mut indeg: HashMap<String, usize> = by_id.keys().map(|k| (k.clone(), 0)).collect();
    let mut adj: HashMap<String, Vec<String>> = HashMap::new();
    for e in edges {
        if !by_id.contains_key(&e.source) || !by_id.contains_key(&e.target) {
            return Err(AppError::BadRequest(
                "liaison vers un nœud inconnu".into(),
            ));
        }
        *indeg.entry(e.target.clone()).or_insert(0) += 1;
        adj.entry(e.source.clone())
            .or_default()
            .push(e.target.clone());
    }
    let mut q: VecDeque<String> = indeg
        .iter()
        .filter(|(_, d)| **d == 0)
        .map(|(k, _)| k.clone())
        .collect();
    let mut order = Vec::new();
    while let Some(n) = q.pop_front() {
        order.push(n.clone());
        if let Some(nexts) = adj.get(&n) {
            for t in nexts {
                if let Some(d) = indeg.get_mut(t) {
                    *d -= 1;
                    if *d == 0 {
                        q.push_back(t.clone());
                    }
                }
            }
        }
    }
    if order.len() != by_id.len() {
        // Isolated nodes without edges: include them if not already
        for id in by_id.keys() {
            if !order.contains(id) {
                // cycle among connected, or orphan — orphans ok at end
                let connected = edges.iter().any(|e| e.source == *id || e.target == *id);
                if connected {
                    return Err(AppError::BadRequest(
                        "cycle détecté dans le graphe".into(),
                    ));
                }
                order.push(id.clone());
            }
        }
        if order.len() != by_id.len() {
            return Err(AppError::BadRequest(
                "cycle détecté dans le graphe".into(),
            ));
        }
    }
    Ok(order)
}

fn resolve_output(
    outputs: &HashMap<String, Table>,
    source: &str,
    source_port: &str,
) -> Result<Table, AppError> {
    if let Some(t) = outputs.get(&out_key(source, source_port)) {
        return Ok(t.clone());
    }
    if source_port == "output" {
        if let Some(t) = outputs.get(source) {
            return Ok(t.clone());
        }
    }
    // fallback: sole default/match legacy
    if let Some(t) = outputs.get(source) {
        return Ok(t.clone());
    }
    Err(AppError::BadRequest(format!(
        "données amont manquantes ({source}:{source_port})"
    )))
}

fn require_one_input(
    id: &str,
    edges: &[EdgeRef],
    outputs: &HashMap<String, Table>,
) -> Result<Table, AppError> {
    let sources: Vec<&EdgeRef> = edges.iter().filter(|e| e.target == id).collect();
    if sources.is_empty() {
        return Err(AppError::BadRequest(format!(
            "aucune entrée pour le nœud {id}"
        )));
    }
    if sources.len() > 1 {
        return Err(AppError::BadRequest(format!(
            "plusieurs entrées pour le nœud {id} — utilisez join"
        )));
    }
    resolve_output(outputs, &sources[0].source, &sources[0].source_port)
}

/// FT-20 : filtre les colonnes avant le cœur process.
fn apply_incoming(table: &Table, cfg: &Value) -> Result<Table, AppError> {
    let mode = cfg
        .get("incoming_mode")
        .and_then(Value::as_str)
        .unwrap_or("all")
        .trim()
        .to_ascii_lowercase();
    if mode.is_empty() || mode == "all" {
        return Ok(table.clone());
    }
    let listed: Vec<String> = cfg
        .get("incoming_fields")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

    match mode.as_str() {
        "include" => {
            if listed.is_empty() {
                return Err(AppError::BadRequest(
                    "incoming_mode=include : liste de champs vide".into(),
                ));
            }
            let idxs: Vec<(String, usize)> = listed
                .into_iter()
                .filter_map(|name| {
                    table
                        .headers
                        .iter()
                        .position(|h| h == &name)
                        .map(|i| (name, i))
                })
                .collect();
            let headers: Vec<String> = idxs.iter().map(|(n, _)| n.clone()).collect();
            let rows = table
                .rows
                .iter()
                .map(|row| {
                    idxs.iter()
                        .map(|(_, i)| row.get(*i).cloned().unwrap_or_default())
                        .collect()
                })
                .collect();
            Ok(Table { headers, rows })
        }
        "exclude" => {
            let skip: HashSet<String> = listed.into_iter().collect();
            let idxs: Vec<(String, usize)> = table
                .headers
                .iter()
                .enumerate()
                .filter(|(_, h)| !skip.contains(*h))
                .map(|(i, h)| (h.clone(), i))
                .collect();
            let headers: Vec<String> = idxs.iter().map(|(n, _)| n.clone()).collect();
            let rows = table
                .rows
                .iter()
                .map(|row| {
                    idxs.iter()
                        .map(|(_, i)| row.get(*i).cloned().unwrap_or_default())
                        .collect()
                })
                .collect();
            Ok(Table { headers, rows })
        }
        other => Err(AppError::BadRequest(format!(
            "incoming_mode inconnu : {other}"
        ))),
    }
}

fn resolve_right_prefix(
    cfg: &Value,
    join_id: &str,
    edges: &[EdgeRef],
    by_id: &HashMap<String, Value>,
) -> String {
    if let Some(p) = cfg
        .get("right_prefix")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return p.trim_end_matches('_').to_string();
    }
    let right_src = edges
        .iter()
        .find(|e| e.target == join_id && e.target_port == "right")
        .map(|e| e.source.as_str());
    if let Some(src) = right_src {
        if let Some(node) = by_id.get(src) {
            let label = label_of(node)
                .trim()
                .replace(|c: char| c.is_whitespace(), "_");
            if !label.is_empty() {
                return label.trim_end_matches('_').to_string();
            }
        }
    }
    "right".into()
}

async fn run_script_node(
    node: &Value,
    cfg: &Value,
    input: &Table,
    ctx: Option<&script_runtime::EvalCtx<'_>>,
    cancel: &Option<Arc<AtomicBool>>,
) -> Result<Table, AppError> {
    let lang = cfg
        .get("language")
        .and_then(Value::as_str)
        .unwrap_or("javascript")
        .trim()
        .to_ascii_lowercase();
    let mode = cfg
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("batch")
        .trim()
        .to_ascii_lowercase();
    let source = cfg
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if source.is_empty() {
        return Err(AppError::BadRequest(format!(
            "{} : code vide",
            label_of(node)
        )));
    }
    match lang.as_str() {
        "javascript" | "js" | "python" | "py" | "rust" => {
            let maps = match mode.as_str() {
                "row" => {
                    let mut out = Vec::with_capacity(input.rows.len());
                    for row in &input.rows {
                        if cancelled(cancel) {
                            return Err(AppError::Cancelled);
                        }
                        out.push(
                            script_runtime::script_row(
                                &lang,
                                source,
                                &input.headers,
                                row,
                                ctx,
                            )
                            .await?,
                        );
                    }
                    out
                }
                "batch" => {
                    script_runtime::script_batch(
                        &lang,
                        source,
                        &input.headers,
                        &input.rows,
                        ctx,
                    )
                    .await?
                }
                other => {
                    return Err(AppError::BadRequest(format!(
                        "{} : mode script « {other} » inconnu (row|batch)",
                        label_of(node)
                    )));
                }
            };
            let (headers, rows) = script_runtime::maps_to_table(&maps);
            Ok(Table { headers, rows })
        }
        other => Err(AppError::BadRequest(format!(
            "{} : langage script « {other} » inconnu",
            label_of(node)
        ))),
    }
}

fn require_join_inputs(
    id: &str,
    edges: &[EdgeRef],
    outputs: &HashMap<String, Table>,
) -> Result<(Table, Table), AppError> {
    let mut left: Option<Table> = None;
    let mut right: Option<Table> = None;
    for e in edges.iter().filter(|e| e.target == id) {
        let table = resolve_output(outputs, &e.source, &e.source_port)?;
        match e.target_port.as_str() {
            "left" => left = Some(table),
            "right" => right = Some(table),
            other => {
                return Err(AppError::BadRequest(format!(
                    "port join inconnu : {other}"
                )))
            }
        }
    }
    match (left, right) {
        (Some(l), Some(r)) => Ok((l, r)),
        _ => Err(AppError::BadRequest(
            "join : entrées left et right requises".into(),
        )),
    }
}

fn parse_case_values(value: Option<&Value>) -> Vec<String> {
    let Some(arr) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            if let Some(s) = item.as_str() {
                let t = s.trim();
                return (!t.is_empty()).then(|| t.to_string());
            }
            let v = item.get("value")?.as_str()?.trim();
            (!v.is_empty()).then(|| v.to_string())
        })
        .collect()
}

fn sort_table(input: &Table, keys_val: Option<&Value>) -> Result<Table, AppError> {
    let Some(arr) = keys_val.and_then(Value::as_array) else {
        return Err(AppError::BadRequest("clés de tri manquantes".into()));
    };
    let keys: Vec<(usize, bool)> = arr
        .iter()
        .filter_map(|item| {
            let field = item.get("field")?.as_str()?.trim();
            if field.is_empty() {
                return None;
            }
            let desc = item.get("dir").and_then(Value::as_str) == Some("desc");
            let idx = input.headers.iter().position(|h| h == field)?;
            Some((idx, desc))
        })
        .collect();
    if keys.is_empty() {
        return Err(AppError::BadRequest("clés de tri manquantes".into()));
    }
    let mut rows = input.rows.clone();
    rows.sort_by(|a, b| {
        for &(idx, desc) in &keys {
            let av = a.get(idx).map(|s| s.as_str()).unwrap_or("");
            let bv = b.get(idx).map(|s| s.as_str()).unwrap_or("");
            let ord = match (av.parse::<f64>(), bv.parse::<f64>()) {
                (Ok(an), Ok(bn)) => an.partial_cmp(&bn).unwrap_or(std::cmp::Ordering::Equal),
                _ => av.cmp(bv),
            };
            if ord != std::cmp::Ordering::Equal {
                return if desc { ord.reverse() } else { ord };
            }
        }
        std::cmp::Ordering::Equal
    });
    Ok(Table {
        headers: input.headers.clone(),
        rows,
    })
}

fn dedupe_table(
    input: &Table,
    keys_val: Option<&Value>,
    keep: &str,
) -> Result<Table, AppError> {
    let key_fields: Vec<String> = keys_val
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let idxs: Vec<usize> = if key_fields.is_empty() {
        (0..input.headers.len()).collect()
    } else {
        key_fields
            .iter()
            .filter_map(|f| input.headers.iter().position(|h| h == f))
            .collect()
    };
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    let iter: Box<dyn Iterator<Item = &Vec<String>>> = if keep == "last" {
        Box::new(input.rows.iter().rev())
    } else {
        Box::new(input.rows.iter())
    };
    for row in iter {
        let key = idxs
            .iter()
            .map(|i| row.get(*i).cloned().unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\u{1f}");
        if seen.insert(key) {
            rows.push(row.clone());
        }
    }
    if keep == "last" {
        rows.reverse();
    }
    Ok(Table {
        headers: input.headers.clone(),
        rows,
    })
}

fn aggregate_table(input: &Table, cfg: &Value) -> Result<Table, AppError> {
    let group_by: Vec<String> = cfg
        .get("group_by")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let group_idxs: Vec<usize> = group_by
        .iter()
        .map(|f| {
            input
                .headers
                .iter()
                .position(|h| h == f)
                .ok_or_else(|| AppError::BadRequest(format!("group_by introuvable : {f}")))
        })
        .collect::<Result<_, _>>()?;

    let metrics_raw = cfg
        .get("metrics")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if metrics_raw.is_empty() {
        return Err(AppError::BadRequest("aucune métrique".into()));
    }
    struct Metric {
        fn_name: String,
        field_idx: Option<usize>,
        alias: String,
    }
    let mut metrics = Vec::new();
    for m in &metrics_raw {
        let fn_name = m
            .get("fn")
            .and_then(Value::as_str)
            .unwrap_or("count")
            .to_string();
        let field = m.get("field").and_then(Value::as_str).unwrap_or("").trim();
        let alias = m
            .get("as")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if field.is_empty() {
                    fn_name.clone()
                } else {
                    format!("{fn_name}_{field}")
                }
            });
        let field_idx = if fn_name == "count" && field.is_empty() {
            None
        } else {
            Some(
                input
                    .headers
                    .iter()
                    .position(|h| h == field)
                    .ok_or_else(|| {
                        AppError::BadRequest(format!("champ métrique introuvable : {field}"))
                    })?,
            )
        };
        metrics.push(Metric {
            fn_name,
            field_idx,
            alias,
        });
    }

    let mut headers = group_by.clone();
    for m in &metrics {
        headers.push(m.alias.clone());
    }

    let mut groups: HashMap<String, Vec<&Vec<String>>> = HashMap::new();
    let mut order_keys = Vec::new();
    for row in &input.rows {
        let key = group_idxs
            .iter()
            .map(|i| row.get(*i).cloned().unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\u{1f}");
        if !groups.contains_key(&key) {
            order_keys.push(key.clone());
        }
        groups.entry(key).or_default().push(row);
    }

    let mut out_rows = Vec::new();
    for key in order_keys {
        let rows = groups.get(&key).cloned().unwrap_or_default();
        let mut out = if group_idxs.is_empty() {
            Vec::new()
        } else {
            key.split('\u{1f}').map(|s| s.to_string()).collect()
        };
        for m in &metrics {
            let val = match m.fn_name.as_str() {
                "count" => rows.len().to_string(),
                "sum" | "avg" | "min" | "max" => {
                    let idx = m.field_idx.ok_or_else(|| {
                        AppError::BadRequest("champ requis pour la métrique".into())
                    })?;
                    let nums: Vec<f64> = rows
                        .iter()
                        .filter_map(|r| r.get(idx)?.parse::<f64>().ok())
                        .collect();
                    if nums.is_empty() {
                        String::new()
                    } else {
                        match m.fn_name.as_str() {
                            "sum" => format_num(nums.iter().sum()),
                            "avg" => format_num(nums.iter().sum::<f64>() / nums.len() as f64),
                            "min" => format_num(nums.iter().cloned().fold(f64::INFINITY, f64::min)),
                            "max" => {
                                format_num(nums.iter().cloned().fold(f64::NEG_INFINITY, f64::max))
                            }
                            _ => String::new(),
                        }
                    }
                }
                other => {
                    return Err(AppError::BadRequest(format!("métrique inconnue : {other}")));
                }
            };
            out.push(val);
        }
        out_rows.push(out);
    }

    Ok(Table {
        headers,
        rows: out_rows,
    })
}

fn format_num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        n.to_string()
    }
}

fn row_map(headers: &[String], row: &[String]) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for (i, h) in headers.iter().enumerate() {
        m.insert(h.clone(), row.get(i).cloned().unwrap_or_default());
    }
    m
}

fn parse_variables(value: Option<&Value>) -> Vec<(String, String)> {
    let Some(arr) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.trim();
            if name.is_empty() {
                return None;
            }
            let expression = item
                .get("expression")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some((name.to_string(), expression))
        })
        .collect()
}

fn join_tables(
    left: &Table,
    right: &Table,
    join_type: &str,
    left_key: &str,
    right_key: &str,
    prefix_right: bool,
    right_prefix: &str,
) -> Result<Table, AppError> {
    let li = left
        .headers
        .iter()
        .position(|h| h == left_key)
        .ok_or_else(|| AppError::BadRequest(format!("clé gauche introuvable : {left_key}")))?;
    let ri = right
        .headers
        .iter()
        .position(|h| h == right_key)
        .ok_or_else(|| AppError::BadRequest(format!("clé droite introuvable : {right_key}")))?;

    let prefix = right_prefix.trim().trim_end_matches('_');
    let mut headers = left.headers.clone();
    let mut right_cols: Vec<Option<usize>> = Vec::new();
    for (idx, h) in right.headers.iter().enumerate() {
        if idx == ri && h == left_key && !prefix_right {
            right_cols.push(None);
            continue;
        }
        // Préfixe uniquement si demandé ; sinon garder le nom (même en collision).
        let name = if prefix_right {
            format!("{prefix}_{h}")
        } else {
            h.clone()
        };
        headers.push(name);
        right_cols.push(Some(idx));
    }

    let mut index: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, row) in right.rows.iter().enumerate() {
        let key = row.get(ri).cloned().unwrap_or_default();
        index.entry(key).or_default().push(i);
    }

    let mut out_rows = Vec::new();
    let mut matched_right: HashSet<usize> = HashSet::new();

    for lrow in &left.rows {
        let key = lrow.get(li).cloned().unwrap_or_default();
        match index.get(&key) {
            Some(idxs) => {
                for &ri_row in idxs {
                    matched_right.insert(ri_row);
                    let mut out = lrow.clone();
                    let rrow = &right.rows[ri_row];
                    for col in &right_cols {
                        if let Some(ci) = col {
                            out.push(rrow.get(*ci).cloned().unwrap_or_default());
                        }
                    }
                    out_rows.push(out);
                }
            }
            None if join_type == "left" || join_type == "full" => {
                let mut out = lrow.clone();
                for col in &right_cols {
                    if col.is_some() {
                        out.push(String::new());
                    }
                }
                out_rows.push(out);
            }
            None => {}
        }
    }

    if join_type == "right" || join_type == "full" {
        for (i, rrow) in right.rows.iter().enumerate() {
            if matched_right.contains(&i) {
                continue;
            }
            let mut out = vec![String::new(); left.headers.len()];
            for col in &right_cols {
                if let Some(ci) = col {
                    out.push(rrow.get(*ci).cloned().unwrap_or_default());
                }
            }
            out_rows.push(out);
        }
    }

    if join_type == "union" {
        // stack rows with aligned headers (left schema + right-only cols empty on left side already done separately)
        out_rows.clear();
        for lrow in &left.rows {
            let mut out = lrow.clone();
            for col in &right_cols {
                if col.is_some() {
                    out.push(String::new());
                }
            }
            out_rows.push(out);
        }
        for rrow in &right.rows {
            let mut out = vec![String::new(); left.headers.len()];
            for col in &right_cols {
                if let Some(ci) = col {
                    out.push(rrow.get(*ci).cloned().unwrap_or_default());
                }
            }
            out_rows.push(out);
        }
    }

    if !matches!(
        join_type,
        "inner" | "left" | "right" | "full" | "union"
    ) {
        return Err(AppError::BadRequest(format!(
            "join_type inconnu : {join_type}"
        )));
    }

    Ok(Table {
        headers,
        rows: out_rows,
    })
}

fn sheets_from_config(cfg: &Value) -> Vec<String> {
    if let Some(arr) = cfg.get("sheets").and_then(Value::as_array) {
        let names: Vec<String> = arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        if !names.is_empty() {
            return names;
        }
    }
    cfg.get("sheet")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| vec![s.to_string()])
        .unwrap_or_default()
}

fn rows_to_table(rows: Vec<Vec<String>>, path: &str) -> Result<Table, AppError> {
    if rows.is_empty() {
        return Err(AppError::BadRequest(format!("fichier source vide ({path})")));
    }
    Ok(Table {
        headers: rows[0].clone(),
        rows: rows[1..].to_vec(),
    })
}

/// Une ou plusieurs tables selon `sheets` (xlsx multi-feuilles → ports `sheet_i`).
async fn read_source_ports(
    state: &AppState,
    environment_id: Uuid,
    cfg: &Value,
) -> Result<Vec<(String, Table)>, AppError> {
    let source_conn = parse_uuid(cfg.get("connection_id"), "connexion source")?;
    let (src_type, src_config, src_creds) = load_row(state, environment_id, source_conn).await?;
    let src_merged = connectors::merge_config_credentials(
        &src_config,
        &match src_creds {
            Some(b) => decrypt_credentials(state, &b)?,
            None => json!({}),
        },
    );

    if src_type == "postgresql"
        || src_type == "mysql"
        || src_type == "sqlite"
        || src_type == "sqlserver"
        || src_type == "duckdb"
        || src_type == "oracle"
        || src_type == "snowflake"
        || src_type == "bigquery"
    {
        let table = cfg
            .get("table")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let query = cfg
            .get("query")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let rows = match src_type.as_str() {
            "mysql" => {
                connectors::mysql::read_tabular(&src_merged, table, query, limit).await?
            }
            "sqlite" => {
                connectors::sqlite::read_tabular(&src_merged, table, query, limit).await?
            }
            "sqlserver" => {
                connectors::sqlserver::read_tabular(&src_merged, table, query, limit).await?
            }
            "duckdb" => {
                connectors::duckdb_conn::read_tabular(&src_merged, table, query, limit).await?
            }
            "oracle" => {
                connectors::oracle_conn::read_tabular(&src_merged, table, query, limit).await?
            }
            "snowflake" => {
                connectors::snowflake::read_tabular(&src_merged, table, query, limit).await?
            }
            "bigquery" => {
                connectors::bigquery::read_tabular(&src_merged, table, query, limit).await?
            }
            _ => connectors::postgres::read_tabular(&src_merged, table, query, limit).await?,
        };
        let label = table.unwrap_or_else(|| query.unwrap_or("query"));
        let table = rows_to_table(rows, label)?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "mongodb" {
        let database = cfg.get("database").and_then(Value::as_str);
        let collection = cfg.get("collection").and_then(Value::as_str);
        let filter = cfg.get("filter").and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let rows = connectors::mongodb::read_tabular(
            &src_merged,
            database,
            collection,
            filter,
            limit,
        )
        .await?;
        let label = collection.unwrap_or("mongodb");
        let table = rows_to_table(rows, label)?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "redis" {
        let operation = cfg
            .get("redis_operation")
            .or_else(|| cfg.get("operation"))
            .and_then(Value::as_str);
        let key = cfg.get("key").and_then(Value::as_str);
        let pattern = cfg.get("pattern").and_then(Value::as_str);
        let rows =
            connectors::redis_conn::read_tabular(&src_merged, operation, key, pattern).await?;
        let table = rows_to_table(rows, "redis")?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "elasticsearch" {
        let index = cfg.get("index").and_then(Value::as_str);
        let query = cfg.get("query").and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let rows =
            connectors::elasticsearch::read_tabular(&src_merged, index, query, limit).await?;
        let label = index.unwrap_or("elasticsearch");
        let table = rows_to_table(rows, label)?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "opensearch" {
        let index = cfg.get("index").and_then(Value::as_str);
        let query = cfg.get("query").and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let rows =
            connectors::opensearch::read_tabular(&src_merged, index, query, limit).await?;
        let label = index.unwrap_or("opensearch");
        let table = rows_to_table(rows, label)?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "http" {
        let path = cfg.get("path").and_then(Value::as_str);
        let items_path = cfg.get("items_path").and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let pagination = cfg.get("pagination");
        let rows = connectors::http::read_tabular(
            &src_merged,
            path,
            items_path,
            limit,
            pagination,
        )
        .await?;
        let label = path.unwrap_or("http");
        let table = rows_to_table(rows, label)?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "graphql" {
        let query = cfg.get("query").and_then(Value::as_str);
        let variables = cfg
            .get("variables")
            .and_then(|v| v.as_str().map(str::to_string).or_else(|| {
                if v.is_object() || v.is_array() {
                    Some(v.to_string())
                } else {
                    None
                }
            }))
            .or_else(|| cfg.get("filter").and_then(Value::as_str).map(str::to_string));
        let items_path = cfg.get("items_path").and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let mut gql_merged = src_merged.clone();
        if let Some(mode) = cfg.get("mode").and_then(Value::as_str) {
            if let Some(obj) = gql_merged.as_object_mut() {
                obj.insert("mode".into(), json!(mode));
            }
        }
        let rows = connectors::graphql_conn::read_tabular(
            &gql_merged,
            query,
            variables.as_deref(),
            items_path,
            limit,
        )
        .await?;
        let table = rows_to_table(rows, "graphql")?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "kafka" {
        let topic = cfg
            .get("topic")
            .or_else(|| cfg.get("table"))
            .and_then(Value::as_str);
        let max = cfg
            .get("max_messages")
            .or_else(|| cfg.get("limit"))
            .and_then(Value::as_u64);
        let timeout_ms = cfg.get("timeout_ms").and_then(Value::as_u64);
        let mut merged = src_merged.clone();
        if let Some(obj) = merged.as_object_mut() {
            for key in ["eos_mode", "dedupe_ttl_secs", "idempotent_key_field"] {
                if let Some(v) = cfg.get(key) {
                    obj.insert(key.into(), v.clone());
                }
            }
        }
        let rows =
            connectors::kafka::read_tabular(&merged, topic, max, timeout_ms).await?;
        let table = rows_to_table(rows, topic.unwrap_or("kafka"))?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "rabbitmq" {
        let queue = cfg
            .get("queue")
            .or_else(|| cfg.get("routing_key"))
            .or_else(|| cfg.get("table"))
            .and_then(Value::as_str);
        let max = cfg
            .get("max_messages")
            .or_else(|| cfg.get("limit"))
            .and_then(Value::as_u64);
        let rows = connectors::rabbitmq::read_tabular(&src_merged, queue, max).await?;
        let table = rows_to_table(rows, queue.unwrap_or("rabbitmq"))?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "cassandra" {
        let query = cfg.get("query").and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let rows = connectors::cassandra::read_tabular(&src_merged, query, limit).await?;
        let table = rows_to_table(rows, "cassandra")?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "neo4j" {
        let query = cfg.get("query").and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let rows = connectors::neo4j::read_tabular(&src_merged, query, limit).await?;
        let table = rows_to_table(rows, "neo4j")?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "dynamodb" {
        let table = cfg.get("table").and_then(Value::as_str);
        let key_cond = cfg
            .get("key_condition")
            .or_else(|| cfg.get("key"))
            .and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let rows =
            connectors::dynamodb::read_tabular(&src_merged, table, key_cond, limit).await?;
        let table = rows_to_table(rows, table.unwrap_or("dynamodb"))?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "gremlin" {
        let query = cfg.get("query").and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let rows = connectors::gremlin::read_tabular(&src_merged, query, limit).await?;
        let table = rows_to_table(rows, "gremlin")?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "redshift" {
        let table = cfg.get("table").and_then(Value::as_str);
        let query = cfg.get("query").and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let mut merged = src_merged.clone();
        if let Some(obj) = merged.as_object_mut() {
            for key in ["mode", "redshift_mode", "s3_path", "iam_role", "unload_path"] {
                if let Some(v) = cfg.get(key) {
                    obj.insert(key.into(), v.clone());
                }
            }
        }
        let rows =
            connectors::redshift::read_tabular(&merged, table, query, limit).await?;
        let table = rows_to_table(rows, table.unwrap_or("redshift"))?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "databricks" {
        let query = cfg.get("query").and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let rows = connectors::databricks::read_tabular(&src_merged, query, limit).await?;
        let table = rows_to_table(rows, "databricks")?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "athena" {
        let query = cfg.get("query").and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let rows = connectors::athena::read_tabular(&src_merged, query, limit).await?;
        let table = rows_to_table(rows, "athena")?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "salesforce" {
        let query = cfg.get("query").and_then(Value::as_str);
        let object = cfg.get("object").or_else(|| cfg.get("table")).and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let mut merged = src_merged.clone();
        if let Some(obj) = merged.as_object_mut() {
            for key in ["mode", "api_mode", "start", "end", "startDate", "endDate"] {
                if let Some(v) = cfg.get(key) {
                    obj.insert(key.into(), v.clone());
                }
            }
        }
        let rows =
            connectors::salesforce::read_tabular(&merged, query, object, limit).await?;
        let table = rows_to_table(rows, object.unwrap_or("salesforce"))?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "hubspot" {
        let object = cfg.get("object").or_else(|| cfg.get("table")).and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let mut merged = src_merged.clone();
        if let Some(obj) = merged.as_object_mut() {
            for key in ["mode", "api_mode", "ids", "properties", "id_property"] {
                if let Some(v) = cfg.get(key) {
                    obj.insert(key.into(), v.clone());
                }
            }
        }
        let rows = connectors::hubspot::read_tabular(&merged, object, limit).await?;
        let table = rows_to_table(rows, object.unwrap_or("hubspot"))?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "slack" {
        let channel = cfg.get("channel").or_else(|| cfg.get("table")).and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let rows = connectors::slack::read_tabular(&src_merged, channel, limit).await?;
        let table = rows_to_table(rows, channel.unwrap_or("slack"))?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "azure_sql" {
        let table = cfg.get("table").and_then(Value::as_str);
        let query = cfg.get("query").and_then(Value::as_str);
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let rows =
            connectors::azure_sql::read_tabular(&src_merged, table, query, limit).await?;
        let table = rows_to_table(rows, table.unwrap_or("azure_sql"))?;
        return Ok(vec![("output".into(), table)]);
    }
    if src_type == "imap" {
        let limit = cfg.get("limit").and_then(Value::as_u64);
        let rows = connectors::imap_mail::read_tabular(&src_merged, limit).await?;
        let table = rows_to_table(rows, "imap")?;
        return Ok(vec![("output".into(), table)]);
    }

    let source_path = required_str(cfg.get("path"), "chemin source")?;
    let source_format = cfg.get("format").and_then(Value::as_str).unwrap_or("csv");
    let source_seps = separators(cfg);
    let sheets = sheets_from_config(cfg);
    let source_opts = crate::tabular::TabularOpts::from_config(cfg);

    let fmt_lc = source_format.to_ascii_lowercase();
    if matches!(fmt_lc.as_str(), "delta" | "iceberg") {
        let mut merged = src_merged.clone();
        if let Some(obj) = merged.as_object_mut() {
            for key in ["version", "snapshot_id"] {
                if let Some(v) = cfg.get(key) {
                    obj.insert(key.into(), v.clone());
                }
            }
        }
        let rows = connectors::lakehouse::read_table(
            &src_type,
            &merged,
            &source_path,
            &fmt_lc,
        )
        .await?;
        let table = rows_to_table(rows, &source_path)?;
        return Ok(vec![("output".into(), table)]);
    }

    let bytes = connectors::read_bytes(&src_type, &src_merged, &source_path).await?;

    let spreadsheet = matches!(
        source_format.to_ascii_lowercase().as_str(),
        "xlsx" | "xls" | "ods"
    );
    if spreadsheet && sheets.len() >= 2 {
        let mut out = Vec::with_capacity(sheets.len());
        for (i, name) in sheets.iter().enumerate() {
            let opts = crate::tabular::TabularOpts {
                sheet: Some(name.clone()),
                ..source_opts.clone()
            };
            let rows =
                crate::tabular::parse_tabular(&bytes, source_format, &source_seps, &opts)?;
            let table = rows_to_table(rows, &source_path)?;
            out.push((format!("sheet_{i}"), table));
        }
        return Ok(out);
    }

    let mut opts = source_opts;
    if opts.sheet.is_none() {
        if let Some(first) = sheets.first() {
            opts.sheet = Some(first.clone());
        }
    }
    let rows = crate::tabular::parse_tabular(&bytes, source_format, &source_seps, &opts)?;
    let table = rows_to_table(rows, &source_path)?;
    Ok(vec![("output".into(), table)])
}


async fn write_target(
    state: &AppState,
    environment_id: Uuid,
    node: &Value,
    cfg: &Value,
    input: &Table,
    steps: &mut Vec<String>,
) -> Result<usize, AppError> {
    let target_conn = parse_uuid(cfg.get("connection_id"), "connexion cible")?;
    let mappings = parse_mappings(cfg.get("mappings"));
    if mappings.is_empty() {
        return Err(AppError::BadRequest(format!(
            "aucune assignation sur la cible « {} »",
            label_of(node)
        )));
    }

    let target_fields = cfg
        .get("fields")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|f| {
                    if let Some(name) = f.get("name").and_then(Value::as_str) {
                        Some(name.to_string())
                    } else {
                        f.as_str().map(|s| s.to_string())
                    }
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let out_headers = if target_fields.is_empty() {
        mappings.iter().map(|(_, t)| t.clone()).collect::<Vec<_>>()
    } else {
        target_fields
    };

    let mut data_rows: Vec<Vec<String>> = Vec::with_capacity(input.rows.len());
    for row in &input.rows {
        let mut out = Vec::with_capacity(out_headers.len());
        for target_name in &out_headers {
            let value = mappings
                .iter()
                .find(|(_, t)| t == target_name)
                .and_then(|(source_name, _)| {
                    input
                        .headers
                        .iter()
                        .position(|h| h == source_name)
                        .and_then(|idx| row.get(idx).cloned())
                })
                .unwrap_or_default();
            out.push(value);
        }
        data_rows.push(out);
    }

    let (dst_type, dst_config, dst_creds) = load_row(state, environment_id, target_conn).await?;
    let dst_merged = connectors::merge_config_credentials(
        &dst_config,
        &match dst_creds {
            Some(b) => decrypt_credentials(state, &b)?,
            None => json!({}),
        },
    );

    if dst_type == "postgresql"
        || dst_type == "mysql"
        || dst_type == "sqlite"
        || dst_type == "sqlserver"
        || dst_type == "duckdb"
        || dst_type == "oracle"
        || dst_type == "snowflake"
        || dst_type == "bigquery"
    {
        let table = required_str(cfg.get("table"), "table cible")?;
        let truncate = cfg
            .get("truncate")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let n = match dst_type.as_str() {
            "mysql" => {
                connectors::mysql::write_rows(
                    &dst_merged,
                    &table,
                    &out_headers,
                    &data_rows,
                    truncate,
                )
                .await?
            }
            "sqlite" => {
                connectors::sqlite::write_rows(
                    &dst_merged,
                    &table,
                    &out_headers,
                    &data_rows,
                    truncate,
                )
                .await?
            }
            "sqlserver" => {
                connectors::sqlserver::write_rows(
                    &dst_merged,
                    &table,
                    &out_headers,
                    &data_rows,
                    truncate,
                )
                .await?
            }
            "duckdb" => {
                connectors::duckdb_conn::write_rows(
                    &dst_merged,
                    &table,
                    &out_headers,
                    &data_rows,
                    truncate,
                )
                .await?
            }
            "oracle" => {
                connectors::oracle_conn::write_rows(
                    &dst_merged,
                    &table,
                    &out_headers,
                    &data_rows,
                    truncate,
                )
                .await?
            }
            "snowflake" => {
                connectors::snowflake::write_rows(
                    &dst_merged,
                    &table,
                    &out_headers,
                    &data_rows,
                    truncate,
                )
                .await?
            }
            "bigquery" => {
                connectors::bigquery::write_rows(
                    &dst_merged,
                    &table,
                    &out_headers,
                    &data_rows,
                    truncate,
                )
                .await?
            }
            _ => {
                connectors::postgres::write_rows(
                    &dst_merged,
                    &table,
                    &out_headers,
                    &data_rows,
                    truncate,
                )
                .await?
            }
        };
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "mongodb" {
        let database = required_str(cfg.get("database"), "database cible")
            .or_else(|_| {
                dst_merged
                    .get("database")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .ok_or_else(|| AppError::BadRequest("database cible requise".into()))
            })?;
        let collection = required_str(cfg.get("collection"), "collection cible")?;
        let n = connectors::mongodb::write_rows(
            &dst_merged,
            &database,
            &collection,
            &out_headers,
            &data_rows,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "redis" {
        let operation = cfg
            .get("redis_operation")
            .or_else(|| cfg.get("operation"))
            .and_then(Value::as_str)
            .unwrap_or("set");
        let key = required_str(cfg.get("key"), "key Redis")?;
        let n = connectors::redis_conn::write_rows(
            &dst_merged,
            operation,
            &key,
            &out_headers,
            &data_rows,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "elasticsearch" {
        let index = required_str(cfg.get("index"), "index ES")?;
        let truncate = cfg
            .get("truncate")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let n = connectors::elasticsearch::write_rows(
            &dst_merged,
            &index,
            &out_headers,
            &data_rows,
            truncate,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "opensearch" {
        let index = required_str(cfg.get("index"), "index OpenSearch")?;
        let truncate = cfg
            .get("truncate")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let n = connectors::opensearch::write_rows(
            &dst_merged,
            &index,
            &out_headers,
            &data_rows,
            truncate,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "http" {
        let path = required_str(cfg.get("path"), "path HTTP cible")?;
        let method = cfg
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("POST");
        let n = connectors::http::write_rows(
            &dst_merged,
            method,
            &path,
            &out_headers,
            &data_rows,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "graphql" {
        let mutation = required_str(cfg.get("query").or_else(|| cfg.get("mutation")), "mutation GraphQL")?;
        let n = connectors::graphql_conn::write_rows(
            &dst_merged,
            &mutation,
            &out_headers,
            &data_rows,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "kafka" {
        let topic = cfg
            .get("topic")
            .or_else(|| cfg.get("table"))
            .and_then(Value::as_str);
        let mut merged = dst_merged.clone();
        if let Some(obj) = merged.as_object_mut() {
            for key in [
                "eos_mode",
                "dedupe_ttl_secs",
                "idempotent_key_field",
                "transactional_id",
            ] {
                if let Some(v) = cfg.get(key) {
                    obj.insert(key.into(), v.clone());
                }
            }
        }
        let n = connectors::kafka::write_rows(
            &merged,
            topic,
            &out_headers,
            &data_rows,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "rabbitmq" {
        let queue = cfg
            .get("queue")
            .or_else(|| cfg.get("routing_key"))
            .or_else(|| cfg.get("table"))
            .and_then(Value::as_str);
        let n = connectors::rabbitmq::write_rows(
            &dst_merged,
            queue,
            &out_headers,
            &data_rows,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "cassandra" {
        let table = cfg.get("table").and_then(Value::as_str);
        let n = connectors::cassandra::write_rows(
            &dst_merged,
            table,
            &out_headers,
            &data_rows,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "neo4j" {
        let cypher = cfg.get("query").and_then(Value::as_str);
        let n = connectors::neo4j::write_rows(
            &dst_merged,
            cypher,
            &out_headers,
            &data_rows,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "dynamodb" {
        let table = cfg.get("table").and_then(Value::as_str);
        let n = connectors::dynamodb::write_rows(
            &dst_merged,
            table,
            &out_headers,
            &data_rows,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "gremlin" {
        let script = cfg.get("query").and_then(Value::as_str);
        let n = connectors::gremlin::write_rows(
            &dst_merged,
            script,
            &out_headers,
            &data_rows,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "redshift" {
        let table = required_str(cfg.get("table"), "table Redshift")?;
        let truncate = cfg
            .get("truncate")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        // mode=copy : COPY FROM S3 (s3_path / iam_role dans config connexion ou nœud)
        let mut merged = dst_merged.clone();
        if let Some(obj) = merged.as_object_mut() {
            for key in ["mode", "redshift_mode", "s3_path", "iam_role", "unload_path"] {
                if let Some(v) = cfg.get(key) {
                    obj.insert(key.into(), v.clone());
                }
            }
        }
        let n = connectors::redshift::write_rows(
            &merged,
            &table,
            &out_headers,
            &data_rows,
            truncate,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "athena" {
        let table = required_str(cfg.get("table"), "table Athena CTAS")?;
        let mut merged = dst_merged.clone();
        if let Some(obj) = merged.as_object_mut() {
            for key in ["staging_s3", "ctas_location", "ctas_select", "output_location", "s3_output", "database"] {
                if let Some(v) = cfg.get(key) {
                    obj.insert(key.into(), v.clone());
                }
            }
        }
        let n = connectors::athena::write_ctas(&merged, &table, &out_headers, &data_rows).await?;
        steps.push(format!("{} : CTAS {n} ligne(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "databricks" {
        let table = cfg.get("table").and_then(Value::as_str);
        let n = connectors::databricks::write_rows(
            &dst_merged,
            table,
            &out_headers,
            &data_rows,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "salesforce" {
        let object = cfg.get("object").or_else(|| cfg.get("table")).and_then(Value::as_str);
        let mut merged = dst_merged.clone();
        if let Some(obj) = merged.as_object_mut() {
            for key in ["mode", "api_mode", "bulk_operation"] {
                if let Some(v) = cfg.get(key) {
                    obj.insert(key.into(), v.clone());
                }
            }
        }
        let n = connectors::salesforce::write_rows(
            &merged,
            object,
            &out_headers,
            &data_rows,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "hubspot" {
        let object = cfg.get("object").or_else(|| cfg.get("table")).and_then(Value::as_str);
        let mut merged = dst_merged.clone();
        if let Some(obj) = merged.as_object_mut() {
            for key in ["mode", "api_mode", "id_property"] {
                if let Some(v) = cfg.get(key) {
                    obj.insert(key.into(), v.clone());
                }
            }
        }
        let n = connectors::hubspot::write_rows(
            &merged,
            object,
            &out_headers,
            &data_rows,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "slack" {
        let channel = cfg.get("channel").or_else(|| cfg.get("table")).and_then(Value::as_str);
        let n = connectors::slack::write_rows(
            &dst_merged,
            channel,
            &out_headers,
            &data_rows,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "azure_sql" {
        let table = required_str(cfg.get("table"), "table Azure SQL")?;
        let truncate = cfg
            .get("truncate")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let n = connectors::azure_sql::write_rows(
            &dst_merged,
            &table,
            &out_headers,
            &data_rows,
            truncate,
        )
        .await?;
        steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
        return Ok(n);
    }
    if dst_type == "smtp" {
        let mut merged = dst_merged.clone();
        if let Some(obj) = merged.as_object_mut() {
            for key in ["from", "to", "subject", "body_mode"] {
                if let Some(v) = cfg.get(key) {
                    obj.insert(key.into(), v.clone());
                }
            }
        }
        let n = connectors::smtp_mail::write_rows(&merged, &out_headers, &data_rows).await?;
        steps.push(format!("{} : email {n} ligne(s)", label_of(node)));
        return Ok(n);
    }

    let target_path = required_str(cfg.get("path"), "chemin cible")?;
    let target_format = cfg.get("format").and_then(Value::as_str).unwrap_or("csv");
    let target_seps = separators(cfg);
    let target_opts = crate::tabular::TabularOpts::from_config(cfg);

    let mut out_rows: Vec<Vec<String>> = Vec::with_capacity(data_rows.len() + 1);
    out_rows.push(out_headers.clone());
    out_rows.extend(data_rows);

    let fmt_lc = target_format.to_ascii_lowercase();
    if matches!(fmt_lc.as_str(), "delta" | "iceberg") {
        let n = connectors::lakehouse::write_append(
            &dst_type,
            &dst_merged,
            &target_path,
            &fmt_lc,
            &out_rows,
        )
        .await?;
        steps.push(format!("{} : lakehouse append {n} ligne(s)", label_of(node)));
        return Ok(n);
    }

    let out_bytes =
        crate::tabular::encode_tabular(&out_rows, target_format, &target_seps, &target_opts)?;
    connectors::write_file(&dst_type, &dst_merged, &target_path, &out_bytes).await?;
    let n = input.rows.len();
    steps.push(format!("{} : {n} ligne(s) écrite(s)", label_of(node)));
    Ok(n)
}

fn label_of(node: &Value) -> String {
    node.get("config")
        .and_then(|c| c.get("label"))
        .and_then(Value::as_str)
        .or_else(|| node.get("label").and_then(Value::as_str))
        .unwrap_or("module")
        .to_string()
}

fn parse_uuid(value: Option<&Value>, label: &str) -> Result<Uuid, AppError> {
    let raw = value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest(format!("{label} requis")))?;
    Uuid::parse_str(raw).map_err(|_| AppError::BadRequest(format!("{label} invalide")))
}

fn required_str(value: Option<&Value>, label: &str) -> Result<String, AppError> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .ok_or_else(|| AppError::BadRequest(format!("{label} requis")))
}

fn separators(config: &Value) -> Vec<String> {
    config
        .get("separators")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.to_string())
                .collect()
        })
        .unwrap_or_else(|| vec!["comma".into(), "newline".into()])
}

fn sep_char(name: &str) -> char {
    match name {
        "semicolon" => ';',
        "colon" => ':',
        "tab" => '\t',
        "pipe" => '|',
        "newline" => '\n',
        _ => ',',
    }
}


fn parse_mappings(value: Option<&Value>) -> Vec<(String, String)> {
    let Some(arr) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let source = item.get("source")?.as_str()?.trim();
            let target = item.get("target")?.as_str()?.trim();
            if source.is_empty() || target.is_empty() {
                return None;
            }
            Some((source.to_string(), target.to_string()))
        })
        .collect()
}


#[cfg(test)]
mod tests {
    use super::*;

    fn sample_table() -> Table {
        Table {
            headers: vec!["a".into(), "b".into(), "c".into()],
            rows: vec![
                vec!["1".into(), "x".into(), "p".into()],
                vec!["2".into(), "y".into(), "q".into()],
            ],
        }
    }

    #[test]
    fn incoming_include_orders_and_filters() {
        let t = sample_table();
        let cfg = json!({"incoming_mode": "include", "incoming_fields": ["c", "a"]});
        let out = apply_incoming(&t, &cfg).unwrap();
        assert_eq!(out.headers, vec!["c", "a"]);
        assert_eq!(out.rows[0], vec!["p", "1"]);
    }

    #[test]
    fn incoming_exclude_and_empty_include_err() {
        let t = sample_table();
        let out = apply_incoming(
            &t,
            &json!({"incoming_mode": "exclude", "incoming_fields": ["b"]}),
        )
        .unwrap();
        assert_eq!(out.headers, vec!["a", "c"]);
        let err = apply_incoming(
            &t,
            &json!({"incoming_mode": "include", "incoming_fields": []}),
        );
        assert!(err.is_err());
    }

    #[test]
    fn join_prefix_off_no_invented_prefix() {
        let left = Table {
            headers: vec!["id".into(), "name".into()],
            rows: vec![vec!["1".into(), "A".into()]],
        };
        let right = Table {
            headers: vec!["id".into(), "name".into()],
            rows: vec![vec!["1".into(), "B".into()]],
        };
        let out = join_tables(&left, &right, "inner", "id", "id", false, "Clients").unwrap();
        assert_eq!(out.headers, vec!["id", "name", "name"]);
        assert!(!out.headers.iter().any(|h| h.starts_with("Clients_")));
    }

    #[test]
    fn join_prefix_on_applies_label() {
        let left = Table {
            headers: vec!["id".into()],
            rows: vec![vec!["1".into()]],
        };
        let right = Table {
            headers: vec!["id".into(), "x".into()],
            rows: vec![vec!["1".into(), "z".into()]],
        };
        let out = join_tables(&left, &right, "inner", "id", "id", true, "RightMod").unwrap();
        assert!(out.headers.iter().any(|h| h == "RightMod_x"));
    }

    #[test]
    fn json_roundtrip_headers() {
        use crate::tabular::{encode_tabular, parse_tabular, TabularOpts};
        let raw = br#"[{"a":"1","b":"2"},{"a":"3","b":"4"}]"#;
        let rows = parse_tabular(raw, "json", &[], &TabularOpts::default()).unwrap();
        assert_eq!(rows[0], vec!["a", "b"]);
        let encoded = encode_tabular(&rows, "jsonl", &[], &TabularOpts::default()).unwrap();
        let text = String::from_utf8(encoded).unwrap();
        assert!(text.lines().count() >= 2);
    }

    #[test]
    fn sheets_from_config_prefers_sheets_array() {
        let cfg = json!({
            "sheet": "ignored",
            "sheets": ["clients", "commandes", "  ", "produits"]
        });
        assert_eq!(
            sheets_from_config(&cfg),
            vec!["clients", "commandes", "produits"]
        );
    }

    #[test]
    fn sheets_from_config_falls_back_to_sheet() {
        let cfg = json!({ "sheet": "  Feuille1  " });
        assert_eq!(sheets_from_config(&cfg), vec!["Feuille1"]);
        assert!(sheets_from_config(&json!({})).is_empty());
    }

    #[test]
    fn xlsx_multi_sheet_ports_logic() {
        use crate::tabular::{parse_tabular, TabularOpts, list_xlsx_sheets};
        use rust_xlsxwriter::Workbook;

        let mut wb = Workbook::new();
        let a = wb.add_worksheet();
        a.set_name("A").unwrap();
        a.write(0, 0, "x").unwrap();
        a.write(1, 0, "1").unwrap();
        let b = wb.add_worksheet();
        b.set_name("B").unwrap();
        b.write(0, 0, "y").unwrap();
        b.write(1, 0, "2").unwrap();
        let bytes = wb.save_to_buffer().unwrap();

        let sheets = list_xlsx_sheets(&bytes).unwrap();
        assert_eq!(sheets.len(), 2);

        // Mimic runner multi-out: one table per sheet_i
        let mut ports = Vec::new();
        for (i, name) in sheets.iter().enumerate() {
            let rows = parse_tabular(
                &bytes,
                "xlsx",
                &[],
                &TabularOpts {
                    sheet: Some(name.clone()),
                    ..Default::default()
                },
            )
            .unwrap();
            let table = rows_to_table(rows, "mem.xlsx").unwrap();
            ports.push((format!("sheet_{i}"), table));
        }
        assert_eq!(ports[0].0, "sheet_0");
        assert_eq!(ports[1].0, "sheet_1");
        assert_eq!(ports[0].1.headers, vec!["x"]);
        assert_eq!(ports[1].1.headers, vec!["y"]);
        assert_eq!(ports[0].1.rows[0], vec!["1"]);
        assert_eq!(ports[1].1.rows[0], vec!["2"]);
    }
}
