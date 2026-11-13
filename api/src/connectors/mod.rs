//! Connecteurs FTP / SFTP (test + lecture) — tranche moteur minimale dans l’API.

pub mod file;
mod ftp;
mod sftp;

use serde_json::{json, Value};

use crate::error::AppError;

#[derive(Debug)]
pub struct TestResult {
    pub ok: bool,
    pub message: String,
    pub duration_ms: u64,
}

#[derive(Debug)]
pub struct ReadResult {
    pub ok: bool,
    pub message: String,
    pub bytes: Vec<u8>,
    pub preview: Value,
}

pub async fn test_connection(connector_type: &str, merged: &Value) -> TestResult {
    let started = std::time::Instant::now();
    let result = match connector_type {
        "sftp" => sftp::test(merged).await,
        "ftp" => ftp::test(merged).await,
        "file" => file::test(merged).await,
        other => Err(AppError::BadRequest(format!(
            "type de connecteur non supporté : {other}"
        ))),
    };
    let duration_ms = started.elapsed().as_millis() as u64;
    match result {
        Ok(message) => TestResult {
            ok: true,
            message,
            duration_ms,
        },
        Err(e) => TestResult {
            ok: false,
            message: e.to_string(),
            duration_ms,
        },
    }
}

pub async fn list_dir(
    connector_type: &str,
    merged: &Value,
    path: &str,
) -> Result<Vec<file::DirEntry>, AppError> {
    match connector_type {
        "sftp" => sftp::list(merged, path).await,
        "ftp" => ftp::list(merged, path).await,
        "file" => file::list(merged, path).await,
        other => Err(AppError::BadRequest(format!(
            "type de connecteur non supporté : {other}"
        ))),
    }
}

pub async fn read_file(
    connector_type: &str,
    merged: &Value,
    path: &str,
    format: &str,
) -> Result<ReadResult, AppError> {
    let bytes = match connector_type {
        "sftp" => sftp::read(merged, path).await?,
        "ftp" => ftp::read(merged, path).await?,
        "file" => file::read(merged, path).await?,
        other => {
            return Err(AppError::BadRequest(format!(
                "type de connecteur non supporté : {other}"
            )))
        }
    };

    let preview = preview_bytes(&bytes, format);
    Ok(ReadResult {
        ok: true,
        message: format!("{} octet(s) lus", bytes.len()),
        bytes,
        preview,
    })
}

pub async fn write_file(
    connector_type: &str,
    merged: &Value,
    path: &str,
    bytes: &[u8],
) -> Result<(), AppError> {
    match connector_type {
        "sftp" => sftp::write(merged, path, bytes).await,
        "ftp" => ftp::write(merged, path, bytes).await,
        "file" => file::write(merged, path, bytes).await,
        other => Err(AppError::BadRequest(format!(
            "type de connecteur non supporté : {other}"
        ))),
    }
}

pub fn merge_config_credentials(config: &Value, credentials: &Value) -> Value {
    let mut merged = config.clone();
    if let Some(obj) = merged.as_object_mut() {
        if let Some(creds) = credentials.as_object() {
            for (k, v) in creds {
                obj.insert(k.clone(), v.clone());
            }
        }
    } else {
        merged = json!({}).as_object().cloned().map(Value::Object).unwrap_or(merged);
        if let Some(obj) = merged.as_object_mut() {
            if let Some(cfg) = config.as_object() {
                for (k, v) in cfg {
                    obj.insert(k.clone(), v.clone());
                }
            }
            if let Some(creds) = credentials.as_object() {
                for (k, v) in creds {
                    obj.insert(k.clone(), v.clone());
                }
            }
        }
    }
    merged
}

fn preview_bytes(bytes: &[u8], format: &str) -> Value {
    let text = String::from_utf8_lossy(bytes);
    match format {
        "json" => match objects_preview_from_json(&text) {
            Some(rows) => json!({ "rows": rows }),
            None => json!({ "raw": text.chars().take(2000).collect::<String>() }),
        },
        "jsonl" => match objects_preview_from_jsonl(&text) {
            Some(rows) => json!({ "rows": rows }),
            None => json!({ "raw": text.chars().take(2000).collect::<String>() }),
        },
        "csv" => {
            let rows: Vec<Vec<String>> = text
                .lines()
                .take(21)
                .map(|line| line.split(',').map(|c| c.trim().to_string()).collect())
                .collect();
            json!({ "rows": rows })
        }
        _ => json!({ "raw": text.chars().take(2000).collect::<String>() }),
    }
}

fn value_as_cell(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn maps_to_preview_rows(objs: &[serde_json::Map<String, Value>]) -> Vec<Vec<String>> {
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
    for obj in objs.iter().take(20) {
        rows.push(
            headers
                .iter()
                .map(|h| obj.get(h).map(value_as_cell).unwrap_or_default())
                .collect(),
        );
    }
    rows
}

fn objects_preview_from_json(text: &str) -> Option<Vec<Vec<String>>> {
    let parsed: Value = serde_json::from_str(text.trim()).ok()?;
    let objs: Vec<serde_json::Map<String, Value>> = match parsed {
        Value::Array(arr) => arr
            .into_iter()
            .filter_map(|v| v.as_object().cloned())
            .take(20)
            .collect(),
        Value::Object(map) => vec![map],
        _ => return None,
    };
    if objs.is_empty() {
        return None;
    }
    Some(maps_to_preview_rows(&objs))
}

fn objects_preview_from_jsonl(text: &str) -> Option<Vec<Vec<String>>> {
    let mut objs = Vec::new();
    for line in text.lines().take(20) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parsed: Value = serde_json::from_str(line).ok()?;
        match parsed {
            Value::Object(map) => objs.push(map),
            _ => return None,
        }
    }
    if objs.is_empty() {
        return None;
    }
    Some(maps_to_preview_rows(&objs))
}
