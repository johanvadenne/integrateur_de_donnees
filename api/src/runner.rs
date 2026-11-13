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
) -> Result<(RunResult, LogTree), AppError> {
    let (result, _, tree) =
        execute_graph(state, environment_id, graph, None, true, execution_id, cancel).await?;
    Ok((result, tree))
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
                let table = read_source(state, environment_id, &cfg).await?;
                let n = table.rows.len();
                total_read += n;
                steps.push(format!("{} : {n} ligne(s) lue(s)", label_of(node)));
                put_table(&mut outputs, &id, "output", table);
            }
            "connection" if connection_is_read(&cfg) => {
                let table = read_source(state, environment_id, &cfg).await?;
                let n = table.rows.len();
                total_read += n;
                steps.push(format!("{} : {n} ligne(s) lue(s)", label_of(node)));
                put_table(&mut outputs, &id, "output", table);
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

async fn read_source(
    state: &AppState,
    environment_id: Uuid,
    cfg: &Value,
) -> Result<Table, AppError> {
    let source_conn = parse_uuid(cfg.get("connection_id"), "connexion source")?;
    let source_path = required_str(cfg.get("path"), "chemin source")?;
    let source_format = cfg.get("format").and_then(Value::as_str).unwrap_or("csv");
    let source_seps = separators(cfg);

    let (src_type, src_config, src_creds) = load_row(state, environment_id, source_conn).await?;
    let src_merged = connectors::merge_config_credentials(
        &src_config,
        &match src_creds {
            Some(b) => decrypt_credentials(state, &b)?,
            None => json!({}),
        },
    );
    let read = connectors::read_file(&src_type, &src_merged, &source_path, source_format).await?;
    let rows = parse_tabular(&read.bytes, source_format, &source_seps)?;
    if rows.is_empty() {
        return Err(AppError::BadRequest(format!(
            "fichier source vide ({source_path})"
        )));
    }
    let headers = rows[0].clone();
    let data_rows = rows[1..].to_vec();
    Ok(Table {
        headers,
        rows: data_rows,
    })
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
    let target_path = required_str(cfg.get("path"), "chemin cible")?;
    let target_format = cfg.get("format").and_then(Value::as_str).unwrap_or("csv");
    let target_seps = separators(cfg);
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

    let mut out_rows: Vec<Vec<String>> = Vec::with_capacity(input.rows.len() + 1);
    out_rows.push(out_headers.clone());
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
        out_rows.push(out);
    }

    let out_bytes = encode_tabular(&out_rows, target_format, &target_seps)?;
    let (dst_type, dst_config, dst_creds) = load_row(state, environment_id, target_conn).await?;
    let dst_merged = connectors::merge_config_credentials(
        &dst_config,
        &match dst_creds {
            Some(b) => decrypt_credentials(state, &b)?,
            None => json!({}),
        },
    );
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

fn column_sep(seps: &[String]) -> char {
    seps.iter()
        .find(|s| s.as_str() != "newline")
        .map(|s| sep_char(s))
        .unwrap_or(',')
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

fn parse_tabular(
    bytes: &[u8],
    format: &str,
    seps: &[String],
) -> Result<Vec<Vec<String>>, AppError> {
    let text = String::from_utf8_lossy(bytes);
    match format {
        "csv" | "raw" => {
            let col = if format == "csv" {
                seps.iter()
                    .find(|s| s.as_str() != "newline")
                    .map(|s| sep_char(s))
                    .unwrap_or(',')
            } else {
                column_sep(seps)
            };
            let rows: Vec<Vec<String>> = text
                .lines()
                .filter(|line| !line.trim().is_empty())
                .map(|line| {
                    line.split(col)
                        .map(|c| c.trim().trim_matches('"').to_string())
                        .collect()
                })
                .collect();
            Ok(rows)
        }
        "json" => parse_json_tabular(&text),
        "jsonl" => parse_jsonl_tabular(&text),
        other => Err(AppError::BadRequest(format!(
            "format non supporté pour l’exécution : {other}"
        ))),
    }
}

fn value_cell(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn objects_to_tabular(objs: &[serde_json::Map<String, Value>]) -> Vec<Vec<String>> {
    let mut headers = Vec::new();
    for obj in objs {
        for k in obj.keys() {
            if !headers.iter().any(|h| h == k) {
                headers.push(k.clone());
            }
        }
    }
    let mut rows = Vec::with_capacity(objs.len() + 1);
    rows.push(headers.clone());
    for obj in objs {
        rows.push(
            headers
                .iter()
                .map(|h| obj.get(h).map(value_cell).unwrap_or_default())
                .collect(),
        );
    }
    rows
}

fn parse_json_tabular(text: &str) -> Result<Vec<Vec<String>>, AppError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let parsed: Value = serde_json::from_str(trimmed)
        .map_err(|e| AppError::BadRequest(format!("JSON invalide : {e}")))?;
    let objs: Vec<serde_json::Map<String, Value>> = match parsed {
        Value::Array(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for (i, item) in arr.into_iter().enumerate() {
                match item {
                    Value::Object(map) => out.push(map),
                    other => {
                        return Err(AppError::BadRequest(format!(
                            "JSON : élément {i} n’est pas un objet ({other})"
                        )))
                    }
                }
            }
            out
        }
        Value::Object(map) => vec![map],
        other => {
            return Err(AppError::BadRequest(format!(
                "JSON : attendu array/objet, reçu {other}"
            )))
        }
    };
    Ok(objects_to_tabular(&objs))
}

fn parse_jsonl_tabular(text: &str) -> Result<Vec<Vec<String>>, AppError> {
    let mut objs = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parsed: Value = serde_json::from_str(line)
            .map_err(|e| AppError::BadRequest(format!("JSONL ligne {} : {e}", i + 1)))?;
        match parsed {
            Value::Object(map) => objs.push(map),
            other => {
                return Err(AppError::BadRequest(format!(
                    "JSONL ligne {} : attendu un objet ({other})",
                    i + 1
                )))
            }
        }
    }
    Ok(objects_to_tabular(&objs))
}

fn encode_tabular(
    rows: &[Vec<String>],
    format: &str,
    seps: &[String],
) -> Result<Vec<u8>, AppError> {
    match format {
        "csv" | "raw" => {
            let col = if format == "csv" {
                seps.iter()
                    .find(|s| s.as_str() != "newline")
                    .map(|s| sep_char(s))
                    .unwrap_or(',')
            } else {
                column_sep(seps)
            };
            let mut out = String::new();
            for (i, row) in rows.iter().enumerate() {
                if i > 0 {
                    out.push('\n');
                }
                for (j, cell) in row.iter().enumerate() {
                    if j > 0 {
                        out.push(col);
                    }
                    if cell.contains(col) || cell.contains('"') || cell.contains('\n') {
                        out.push('"');
                        out.push_str(&cell.replace('"', "\"\""));
                        out.push('"');
                    } else {
                        out.push_str(cell);
                    }
                }
            }
            if !out.is_empty() {
                out.push('\n');
            }
            Ok(out.into_bytes())
        }
        "json" => {
            if rows.is_empty() {
                return Ok(b"[]\n".to_vec());
            }
            let headers = &rows[0];
            let mut arr = Vec::with_capacity(rows.len().saturating_sub(1));
            for row in rows.iter().skip(1) {
                let mut map = serde_json::Map::new();
                for (i, h) in headers.iter().enumerate() {
                    map.insert(h.clone(), Value::String(row.get(i).cloned().unwrap_or_default()));
                }
                arr.push(Value::Object(map));
            }
            let mut bytes = serde_json::to_vec_pretty(&Value::Array(arr))
                .map_err(|e| AppError::BadRequest(format!("encode JSON : {e}")))?;
            bytes.push(b'\n');
            Ok(bytes)
        }
        "jsonl" => {
            if rows.is_empty() {
                return Ok(Vec::new());
            }
            let headers = &rows[0];
            let mut out = String::new();
            for row in rows.iter().skip(1) {
                let mut map = serde_json::Map::new();
                for (i, h) in headers.iter().enumerate() {
                    map.insert(h.clone(), Value::String(row.get(i).cloned().unwrap_or_default()));
                }
                let line = serde_json::to_string(&Value::Object(map))
                    .map_err(|e| AppError::BadRequest(format!("encode JSONL : {e}")))?;
                out.push_str(&line);
                out.push('\n');
            }
            Ok(out.into_bytes())
        }
        other => Err(AppError::BadRequest(format!(
            "format cible non supporté : {other}"
        ))),
    }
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
        let raw = br#"[{"a":"1","b":"2"},{"a":"3","b":"4"}]"#;
        let rows = parse_tabular(raw, "json", &[]).unwrap();
        assert_eq!(rows[0], vec!["a", "b"]);
        let encoded = encode_tabular(&rows, "jsonl", &[]).unwrap();
        let text = String::from_utf8(encoded).unwrap();
        assert!(text.lines().count() >= 2);
    }
}
