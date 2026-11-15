//! Connecteur DuckDB (FT-31 v0) — fichier local, test, lecture, INSERT.

use std::path::Path;

use duckdb::{params_from_iter, Connection};
use serde_json::Value;

use crate::error::AppError;

fn cfg_str(merged: &Value, key: &str) -> Option<String> {
    merged
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Quote DuckDB / SQL standard : "schema"."table"
pub fn quote_ident(raw: &str) -> Result<String, AppError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(AppError::BadRequest("identifiant SQL vide".into()));
    }
    let parts: Vec<&str> = raw.split('.').map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.is_empty() || parts.len() > 2 {
        return Err(AppError::BadRequest(format!(
            "identifiant invalide « {raw} » (attendu table ou schema.table)"
        )));
    }
    let mut out = String::new();
    for (i, part) in parts.iter().enumerate() {
        if !part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
        {
            return Err(AppError::BadRequest(format!(
                "identifiant invalide « {part} »"
            )));
        }
        if i > 0 {
            out.push('.');
        }
        out.push('"');
        out.push_str(&part.replace('"', "\"\""));
        out.push('"');
    }
    Ok(out)
}

pub fn assert_read_query(sql: &str) -> Result<(), AppError> {
    let q = sql.trim().trim_end_matches(';');
    if q.is_empty() {
        return Err(AppError::BadRequest("requête vide".into()));
    }
    let lower = q.to_ascii_lowercase();
    if !(lower.starts_with("select") || lower.starts_with("with")) {
        return Err(AppError::BadRequest(
            "lecture DuckDB : seules les requêtes SELECT/WITH sont autorisées".into(),
        ));
    }
    Ok(())
}

pub fn build_read_sql(
    table: Option<&str>,
    query: Option<&str>,
    limit: Option<u64>,
) -> Result<String, AppError> {
    if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
        assert_read_query(q)?;
        return Ok(q.trim_end_matches(';').to_string());
    }
    let table = table
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("table ou query requis".into()))?;
    let ident = quote_ident(table)?;
    Ok(match limit {
        Some(n) => format!("SELECT * FROM {ident} LIMIT {n}"),
        None => format!("SELECT * FROM {ident}"),
    })
}

pub fn build_insert_sql(table: &str, columns: &[String]) -> Result<String, AppError> {
    if columns.is_empty() {
        return Err(AppError::BadRequest("aucune colonne pour INSERT".into()));
    }
    let ident = quote_ident(table)?;
    let cols: Result<Vec<_>, _> = columns.iter().map(|c| quote_ident(c)).collect();
    let cols = cols?;
    let placeholders = vec!["?"; cols.len()].join(", ");
    Ok(format!(
        "INSERT INTO {ident} ({}) VALUES ({placeholders})",
        cols.join(", ")
    ))
}

fn db_path(merged: &Value) -> Result<String, AppError> {
    let path = cfg_str(merged, "path").ok_or_else(|| AppError::BadRequest("chemin DuckDB requis".into()))?;
    if !Path::new(&path).is_absolute() {
        return Err(AppError::BadRequest(
            "chemin DuckDB : chemin absolu requis".into(),
        ));
    }
    Ok(path)
}

fn open_conn(path: &str) -> Result<Connection, AppError> {
    Connection::open(path).map_err(|e| AppError::BadRequest(format!("connexion DuckDB : {e}")))
}

fn cell_string(value: duckdb::types::Value) -> String {
    match value {
        duckdb::types::Value::Null => String::new(),
        duckdb::types::Value::Boolean(b) => b.to_string(),
        duckdb::types::Value::TinyInt(v) => v.to_string(),
        duckdb::types::Value::SmallInt(v) => v.to_string(),
        duckdb::types::Value::Int(v) => v.to_string(),
        duckdb::types::Value::BigInt(v) => v.to_string(),
        duckdb::types::Value::HugeInt(v) => v.to_string(),
        duckdb::types::Value::UTinyInt(v) => v.to_string(),
        duckdb::types::Value::USmallInt(v) => v.to_string(),
        duckdb::types::Value::UInt(v) => v.to_string(),
        duckdb::types::Value::UBigInt(v) => v.to_string(),
        duckdb::types::Value::Float(v) => v.to_string(),
        duckdb::types::Value::Double(v) => v.to_string(),
        duckdb::types::Value::Text(s) => s,
        other => format!("{other:?}"),
    }
}

fn query_tabular(conn: &Connection, sql: &str) -> Result<Vec<Vec<String>>, AppError> {
    let mut stmt = conn
        .prepare(sql)
        .map_err(|e| AppError::BadRequest(format!("prépare DuckDB : {e}")))?;
    let col_count = stmt.column_count();
    let headers: Vec<String> = (0..col_count)
        .map(|i| {
            stmt.column_name(i)
                .map(|s| s.to_string())
                .unwrap_or_else(|_| format!("col{i}"))
        })
        .collect();
    let mut rows_iter = stmt
        .query([])
        .map_err(|e| AppError::BadRequest(format!("requête DuckDB : {e}")))?;
    let mut out = Vec::new();
    out.push(headers.clone());
    while let Some(row) = rows_iter
        .next()
        .map_err(|e| AppError::BadRequest(format!("ligne DuckDB : {e}")))?
    {
        let mut cells = Vec::with_capacity(col_count);
        for i in 0..col_count {
            let v: duckdb::types::Value = row.get(i).unwrap_or(duckdb::types::Value::Null);
            cells.push(cell_string(v));
        }
        out.push(cells);
    }
    if out.len() == 1 && headers.is_empty() {
        return Ok(Vec::new());
    }
    Ok(out)
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let path = db_path(merged)?;
    tokio::task::spawn_blocking(move || {
        let conn = open_conn(&path)?;
        let n: i32 = conn
            .query_row("SELECT 1", [], |r| r.get(0))
            .map_err(|e| AppError::BadRequest(format!("test DuckDB : {e}")))?;
        Ok(format!("DuckDB OK (SELECT 1 = {n})"))
    })
    .await
    .map_err(|_| AppError::Internal)?
}

pub async fn read_tabular(
    merged: &Value,
    table: Option<&str>,
    query: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let sql = build_read_sql(table, query, limit)?;
    let path = db_path(merged)?;
    tokio::task::spawn_blocking(move || {
        let conn = open_conn(&path)?;
        query_tabular(&conn, &sql)
    })
    .await
    .map_err(|_| AppError::Internal)?
}

pub async fn write_rows(
    merged: &Value,
    table: &str,
    headers: &[String],
    rows: &[Vec<String>],
    truncate: bool,
) -> Result<usize, AppError> {
    if headers.is_empty() {
        return Err(AppError::BadRequest("aucune colonne cible".into()));
    }
    let insert_sql = build_insert_sql(table, headers)?;
    let path = db_path(merged)?;
    let table = table.to_string();
    let headers = headers.to_vec();
    let rows = rows.to_vec();
    tokio::task::spawn_blocking(move || {
        let conn = open_conn(&path)?;
        if truncate {
            let ident = quote_ident(&table)?;
            conn.execute(&format!("DELETE FROM {ident}"), [])
                .map_err(|e| AppError::BadRequest(format!("DELETE (truncate) : {e}")))?;
        }
        let mut written = 0usize;
        for row in &rows {
            let vals: Vec<String> = (0..headers.len())
                .map(|i| row.get(i).cloned().unwrap_or_default())
                .collect();
            conn.execute(&insert_sql, params_from_iter(vals.iter()))
                .map_err(|e| AppError::BadRequest(format!("INSERT DuckDB : {e}")))?;
            written += 1;
        }
        Ok(written)
    })
    .await
    .map_err(|_| AppError::Internal)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_and_gate() {
        assert_eq!(quote_ident("clients").unwrap(), "\"clients\"");
        assert!(assert_read_query("SELECT 1").is_ok());
        assert!(assert_read_query("DROP TABLE t").is_err());
    }

    #[test]
    fn build_sql() {
        let sql = build_read_sql(Some("t"), None, Some(3)).unwrap();
        assert_eq!(sql, "SELECT * FROM \"t\" LIMIT 3");
        let ins = build_insert_sql("t", &["a".into()]).unwrap();
        assert_eq!(ins, "INSERT INTO \"t\" (\"a\") VALUES (?)");
    }

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_DUCKDB_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let path = std::env::temp_dir()
            .join("borderflow_duckdb_smoke.duckdb")
            .to_string_lossy()
            .to_string();
        let merged = serde_json::json!({ "path": path });
        let msg = test(&merged).await.expect("duckdb test");
        assert!(msg.contains("OK"), "{msg}");
    }
}
