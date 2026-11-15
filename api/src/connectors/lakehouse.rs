//! Delta Lake / Apache Iceberg log resolution (FT-74).
//! Résout les chemins Parquet via `_delta_log` / `metadata.json`, lecture multi-fichiers bornée,
//! append cible + entrée log/manifest minimale.

use serde_json::{json, Value};

use crate::error::AppError;

const MAX_PARQUET_FILES: usize = 32;
const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;

fn join_path(base: &str, rel: &str) -> String {
    let base = base.trim_end_matches('/');
    let rel = rel.trim_start_matches('/');
    if rel.is_empty() {
        base.to_string()
    } else {
        format!("{base}/{rel}")
    }
}

fn parent_dir(path: &str) -> String {
    path.rsplit_once('/')
        .map(|(p, _)| p.to_string())
        .unwrap_or_else(|| path.to_string())
}

/// Liste les fichiers Parquet actifs d’une table Delta (`_delta_log/*.json`).
/// FT-83 : `version` (u64) borne le log à cette version inclusive (time-travel).
pub async fn resolve_delta_files(
    connector_type: &str,
    merged: &Value,
    table_path: &str,
) -> Result<Vec<String>, AppError> {
    let log_dir = join_path(table_path, "_delta_log");
    let entries = crate::connectors::list_dir(connector_type, merged, &log_dir).await?;
    let mut json_logs: Vec<String> = entries
        .into_iter()
        .filter(|e| !e.is_dir && e.name.ends_with(".json") && !e.name.contains("checkpoint"))
        .map(|e| e.path)
        .collect();
    json_logs.sort();
    if let Some(ver) = merged.get("version").and_then(Value::as_u64) {
        json_logs.retain(|p| {
            let name = p.rsplit('/').next().unwrap_or(p);
            let num = name.trim_end_matches(".json").parse::<u64>().ok();
            num.map(|n| n <= ver).unwrap_or(true)
        });
    }
    if json_logs.is_empty() {
        // Fallback : data/*.parquet sous la table
        return list_parquet_under(connector_type, merged, table_path).await;
    }

    let mut active: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for log_path in json_logs.iter().rev().take(50).collect::<Vec<_>>().into_iter().rev() {
        let bytes = crate::connectors::read_bytes(connector_type, merged, log_path).await?;
        let text = String::from_utf8_lossy(&bytes);
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if let Some(path) = v
                .pointer("/add/path")
                .and_then(Value::as_str)
                .map(str::to_string)
            {
                active.insert(join_path(table_path, &path));
            }
            if let Some(path) = v
                .pointer("/remove/path")
                .and_then(Value::as_str)
                .map(str::to_string)
            {
                active.remove(&join_path(table_path, &path));
            }
        }
    }
    let mut files: Vec<String> = active.into_iter().collect();
    files.sort();
    files.truncate(MAX_PARQUET_FILES);
    if files.is_empty() {
        return list_parquet_under(connector_type, merged, table_path).await;
    }
    Ok(files)
}

/// Iceberg v0 : lit `metadata/metadata.json` (ou path fourni) → data files.
pub async fn resolve_iceberg_files(
    connector_type: &str,
    merged: &Value,
    table_path: &str,
) -> Result<Vec<String>, AppError> {
    let meta_candidates = [
        join_path(table_path, "metadata/metadata.json"),
        join_path(table_path, "metadata.json"),
        join_path(table_path, "metadata/v1.metadata.json"),
    ];
    let mut meta: Option<Value> = None;
    for cand in &meta_candidates {
        if let Ok(bytes) = crate::connectors::read_bytes(connector_type, merged, cand).await {
            if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                meta = Some(v);
                break;
            }
        }
    }
    let Some(meta) = meta else {
        return list_parquet_under(connector_type, merged, table_path).await;
    };

    let mut files = Vec::new();
    // snapshots → manifest-list → manifests → data files (v0: follow current-snapshot-id)
    if let Some(arr) = meta.get("snapshots").and_then(Value::as_array) {
        // FT-83 time-travel : snapshot_id config prioritaire
        let current_id = merged
            .get("snapshot_id")
            .and_then(Value::as_i64)
            .or_else(|| meta.get("current-snapshot-id").and_then(Value::as_i64));
        let snap = arr
            .iter()
            .find(|s| current_id.is_some() && s.get("snapshot-id").and_then(Value::as_i64) == current_id)
            .or_else(|| arr.last());
        if let Some(manifest_list) = snap.and_then(|s| s.get("manifest-list")).and_then(Value::as_str)
        {
            let ml_path = if manifest_list.starts_with('/') || manifest_list.contains("://") {
                // absolute / URI — try as relative under table
                join_path(table_path, manifest_list.rsplit('/').next().unwrap_or(manifest_list))
            } else {
                join_path(table_path, manifest_list)
            };
            if let Ok(bytes) = crate::connectors::read_bytes(connector_type, merged, &ml_path).await {
                // Avro manifest-list is complex; v0: also accept JSON array of paths in sidecar
                if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                    collect_paths(&v, &mut files, table_path);
                }
            }
        }
    }
    // Direct data-files in metadata (some writers)
    collect_paths(&meta, &mut files, table_path);
    if let Some(arr) = meta.get("data-files").and_then(Value::as_array) {
        for f in arr {
            if let Some(p) = f.get("file-path").or_else(|| f.get("path")).and_then(Value::as_str) {
                files.push(join_path(table_path, p));
            }
        }
    }
    files.sort();
    files.dedup();
    files.truncate(MAX_PARQUET_FILES);
    if files.is_empty() {
        return list_parquet_under(connector_type, merged, table_path).await;
    }
    Ok(files)
}

fn collect_paths(v: &Value, out: &mut Vec<String>, table_path: &str) {
    match v {
        Value::Object(m) => {
            for (k, val) in m {
                if (k == "file-path" || k == "path" || k == "dataFile") && val.is_string() {
                    if let Some(p) = val.as_str() {
                        if p.ends_with(".parquet") {
                            out.push(join_path(table_path, p));
                        }
                    }
                } else {
                    collect_paths(val, out, table_path);
                }
            }
        }
        Value::Array(a) => {
            for x in a {
                collect_paths(x, out, table_path);
            }
        }
        _ => {}
    }
}

async fn list_parquet_under(
    connector_type: &str,
    merged: &Value,
    table_path: &str,
) -> Result<Vec<String>, AppError> {
    let mut files = Vec::new();
    for sub in ["", "data"] {
        let dir = if sub.is_empty() {
            table_path.to_string()
        } else {
            join_path(table_path, sub)
        };
        if let Ok(entries) = crate::connectors::list_dir(connector_type, merged, &dir).await {
            for e in entries {
                if !e.is_dir && e.name.ends_with(".parquet") {
                    files.push(e.path);
                }
            }
        }
    }
    files.sort();
    files.truncate(MAX_PARQUET_FILES);
    if files.is_empty() {
        return Err(AppError::BadRequest(
            "Delta/Iceberg : aucun fichier Parquet résolu".into(),
        ));
    }
    Ok(files)
}

/// Lit et fusionne plusieurs Parquet (headers de la première feuille).
pub async fn read_multi_parquet(
    connector_type: &str,
    merged: &Value,
    files: &[String],
) -> Result<Vec<Vec<String>>, AppError> {
    let mut total_bytes = 0usize;
    let mut all: Vec<Vec<String>> = Vec::new();
    let mut headers: Option<Vec<String>> = None;
    for path in files.iter().take(MAX_PARQUET_FILES) {
        let bytes = crate::connectors::read_bytes(connector_type, merged, path).await?;
        total_bytes += bytes.len();
        if total_bytes > MAX_TOTAL_BYTES {
            break;
        }
        let rows = crate::tabular::parse_parquet(&bytes)?;
        if rows.is_empty() {
            continue;
        }
        if headers.is_none() {
            headers = Some(rows[0].clone());
            all.push(rows[0].clone());
        }
        let hdr = headers.as_ref().unwrap();
        for row in rows.into_iter().skip(1) {
            if row.len() == hdr.len() {
                all.push(row);
            } else {
                let mut padded = row;
                padded.resize(hdr.len(), String::new());
                all.push(padded);
            }
        }
    }
    Ok(all)
}

pub async fn read_table(
    connector_type: &str,
    merged: &Value,
    table_path: &str,
    format: &str,
) -> Result<Vec<Vec<String>>, AppError> {
    let files = match format {
        "delta" => resolve_delta_files(connector_type, merged, table_path).await?,
        "iceberg" => resolve_iceberg_files(connector_type, merged, table_path).await?,
        _ => {
            return Err(AppError::BadRequest(format!(
                "format lakehouse inconnu : {format}"
            )))
        }
    };
    read_multi_parquet(connector_type, merged, &files).await
}

/// Append Parquet + entrée log Delta / manifest Iceberg minimale.
pub async fn write_append(
    connector_type: &str,
    merged: &Value,
    table_path: &str,
    format: &str,
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    let ts = chrono::Utc::now().timestamp_millis();
    let data_name = format!("part-{ts}-bf.parquet");
    let data_rel = format!("data/{data_name}");
    let data_path = join_path(table_path, &data_rel);
    let bytes = crate::tabular::encode_parquet(rows)?;
    crate::connectors::write_file(connector_type, merged, &data_path, &bytes).await?;

    match format {
        "delta" => {
            let log_dir = join_path(table_path, "_delta_log");
            // next version: count existing json
            let ver = crate::connectors::list_dir(connector_type, merged, &log_dir)
                .await
                .map(|e| {
                    e.iter()
                        .filter(|x| x.name.ends_with(".json"))
                        .count()
                })
                .unwrap_or(0);
            let log_name = format!("{ver:020}.json");
            let log_path = join_path(&log_dir, &log_name);
            let entry = json!({
                "add": {
                    "path": data_rel,
                    "size": bytes.len(),
                    "modificationTime": ts,
                    "dataChange": true
                }
            });
            let line = format!("{entry}\n");
            crate::connectors::write_file(connector_type, merged, &log_path, line.as_bytes())
                .await?;
        }
        "iceberg" => {
            let meta_path = join_path(table_path, "metadata/bf-append.json");
            let meta = json!({
                "format-version": 2,
                "data-files": [{ "file-path": data_rel, "file-size-in-bytes": bytes.len() }],
                "note": "BorderFlow FT-74 minimal append manifest (not a full Iceberg commit)"
            });
            let body = serde_json::to_vec_pretty(&meta).unwrap_or_default();
            crate::connectors::write_file(connector_type, merged, &meta_path, &body).await?;
            let _ = parent_dir(&meta_path);
        }
        _ => {}
    }
    Ok(rows.len().saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_and_parent() {
        assert_eq!(join_path("s3://b/t", "data/a.parquet"), "s3://b/t/data/a.parquet");
        assert_eq!(parent_dir("a/b/c"), "a/b");
    }
}
