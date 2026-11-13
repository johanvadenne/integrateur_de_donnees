//! Façade filtre/script → engine gRPC (FT-05 / FT-19 / FT-21 / FT-25).

use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use uuid::Uuid;

use crate::engine_client::EngineClient;
use crate::error::AppError;
use crate::state::AppState;

fn client() -> Result<&'static EngineClient, AppError> {
    static CLIENT: OnceLock<Result<EngineClient, String>> = OnceLock::new();
    match CLIENT.get_or_init(|| EngineClient::from_env().map_err(|e| e.to_string())) {
        Ok(c) => Ok(c),
        Err(e) => Err(AppError::BadRequest(e.clone())),
    }
}

/// Contexte d’annulation pour une eval WASM (FT-07 / audit P0).
pub struct EvalCtx<'a> {
    pub state: &'a AppState,
    pub execution_id: Uuid,
    pub cancel: Option<&'a AtomicBool>,
}

fn ensure_not_cancelled(cancel: Option<&AtomicBool>) -> Result<(), AppError> {
    if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
        return Err(AppError::Cancelled);
    }
    Ok(())
}

fn register_active_eval(state: &AppState, execution_id: Uuid, eval_id: &str) {
    if let Ok(mut map) = state.active_evals.lock() {
        map.insert(execution_id, eval_id.to_string());
    }
}

fn clear_active_eval(state: &AppState, execution_id: Uuid, eval_id: &str) {
    if let Ok(mut map) = state.active_evals.lock() {
        if map.get(&execution_id).map(|s| s.as_str()) == Some(eval_id) {
            map.remove(&execution_id);
        }
    }
}

async fn eval_with_ctx(
    language: &str,
    mode: &str,
    source: &str,
    rows: &[Value],
    ctx: Option<&EvalCtx<'_>>,
) -> Result<Value, AppError> {
    ensure_not_cancelled(ctx.and_then(|c| c.cancel))?;
    let eval_id = Uuid::new_v4().to_string();
    if let Some(c) = ctx {
        register_active_eval(c.state, c.execution_id, &eval_id);
    }
    let result = client()?
        .eval_with_id(language, mode, source, rows, &eval_id)
        .await;
    if let Some(c) = ctx {
        clear_active_eval(c.state, c.execution_id, &eval_id);
    }
    ensure_not_cancelled(ctx.and_then(|c| c.cancel))?;
    result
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

fn rows_objects(headers: &[String], rows: &[Vec<String>]) -> Vec<Value> {
    rows.iter().map(|r| row_object(headers, r)).collect()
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

pub async fn filter_row(
    language: &str,
    expression: &str,
    headers: &[String],
    row: &[String],
    ctx: Option<&EvalCtx<'_>>,
) -> Result<bool, AppError> {
    let lang = normalize_lang(language)?;
    let out = eval_with_ctx(lang, "filter", expression, &[row_object(headers, row)], ctx)
        .await
        .map_err(|e| match e {
            AppError::Cancelled => AppError::Cancelled,
            other => AppError::BadRequest(format!("filtre : {other}")),
        })?;
    Ok(as_bool(&out))
}

pub async fn script_row(
    language: &str,
    source: &str,
    headers: &[String],
    row: &[String],
    ctx: Option<&EvalCtx<'_>>,
) -> Result<Map<String, Value>, AppError> {
    let lang = normalize_lang(language)?;
    let out = eval_with_ctx(lang, "row", source, &[row_object(headers, row)], ctx)
        .await
        .map_err(|e| match e {
            AppError::Cancelled => AppError::Cancelled,
            other => AppError::BadRequest(format!("script : {other}")),
        })?;
    match out {
        Value::Object(map) => Ok(map),
        other => Err(AppError::BadRequest(format!(
            "script row : attendu un objet, reçu {other}"
        ))),
    }
}

pub async fn script_batch(
    language: &str,
    source: &str,
    headers: &[String],
    rows: &[Vec<String>],
    ctx: Option<&EvalCtx<'_>>,
) -> Result<Vec<Map<String, Value>>, AppError> {
    let lang = normalize_lang(language)?;
    let objs = rows_objects(headers, rows);
    let out = eval_with_ctx(lang, "batch", source, &objs, ctx)
        .await
        .map_err(|e| match e {
            AppError::Cancelled => AppError::Cancelled,
            other => AppError::BadRequest(format!("script : {other}")),
        })?;
    match out {
        Value::Array(arr) => {
            let mut maps = Vec::with_capacity(arr.len());
            for (i, item) in arr.into_iter().enumerate() {
                match item {
                    Value::Object(map) => maps.push(map),
                    other => {
                        return Err(AppError::BadRequest(format!(
                            "script batch : ligne {i} n’est pas un objet ({other})"
                        )))
                    }
                }
            }
            Ok(maps)
        }
        other => Err(AppError::BadRequest(format!(
            "script batch : attendu un tableau, reçu {other}"
        ))),
    }
}

fn normalize_lang(language: &str) -> Result<&'static str, AppError> {
    match language.trim().to_ascii_lowercase().as_str() {
        "javascript" | "js" => Ok("javascript"),
        "python" | "py" => Ok("python"),
        "rust" => Ok("rust"),
        other => Err(AppError::BadRequest(format!(
            "langage script/filtre inconnu : {other}"
        ))),
    }
}

pub fn maps_to_table(maps: &[Map<String, Value>]) -> (Vec<String>, Vec<Vec<String>>) {
    let mut headers = Vec::new();
    for map in maps {
        for k in map.keys() {
            if !headers.iter().any(|h| h == k) {
                headers.push(k.clone());
            }
        }
    }
    let rows = maps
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
    (headers, rows)
}

/// Helper sync tests without engine (table shaping only).
#[allow(dead_code)]
pub fn row_json_for_tests(headers: &[String], row: &[String]) -> Value {
    json!(row_object(headers, row))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_accepts_rust() {
        assert_eq!(normalize_lang("rust").unwrap(), "rust");
        assert_eq!(normalize_lang("JavaScript").unwrap(), "javascript");
    }

    #[tokio::test]
    async fn rust_filter_via_engine_if_up() {
        let Ok(client) = EngineClient::from_env() else {
            return;
        };
        if client.health().await.is_err() {
            eprintln!("engine down — test rust_filter sauté");
            return;
        }
        let headers = vec!["n".into()];
        let row = vec!["3".into()];
        let keep = filter_row("rust", "row.n > 1", &headers, &row, None)
            .await
            .expect("filter rust");
        assert!(keep);
        let drop = filter_row("rust", "row.n > 10", &headers, &row, None)
            .await
            .expect("filter rust drop");
        assert!(!drop);
    }

    #[tokio::test]
    async fn execute_pipeline_trivial_if_engine_up() {
        let Ok(client) = EngineClient::from_env() else {
            return;
        };
        if client.health().await.is_err() {
            eprintln!("engine down — test pipeline sauté");
            return;
        }
        let graph = serde_json::json!({
            "nodes": [
                {"id": "src", "type": "inline", "config": {
                    "headers": ["n"],
                    "rows": [["1"], ["3"]]
                }},
                {"id": "f", "type": "filter", "config": {
                    "language": "javascript",
                    "expression": "Number(row.n) > 1"
                }}
            ],
            "edges": [{"source": "src", "target": "f"}]
        })
        .to_string();
        let ev = client
            .execute_pipeline("test-p2-pipeline", &graph)
            .await
            .expect("execute_pipeline");
        match ev.event {
            Some(crate::engine_client::pb::execution_event::Event::Completed(c)) => {
                assert_eq!(c.rows_processed, 1);
            }
            other => panic!("attendu Completed, reçu {other:?}"),
        }
    }
}
