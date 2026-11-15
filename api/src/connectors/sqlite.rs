//! Connecteur SQLite (FT-29 v0) — test, lecture table/SELECT, INSERT.

use std::path::Path;

use serde_json::Value;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions, SqliteRow};
use sqlx::{Column, Executor, Row, ValueRef};

use crate::error::AppError;

fn cfg_str(merged: &Value, key: &str) -> Option<String> {
    merged
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Quote SQLite : "schema"."table" (souvent une seule partie).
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
            "lecture SQLite : seules les requêtes SELECT/WITH sont autorisées".into(),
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
    let path = cfg_str(merged, "path").ok_or_else(|| AppError::BadRequest("chemin SQLite requis".into()))?;
    let p = Path::new(&path);
    if !p.is_absolute() {
        return Err(AppError::BadRequest(
            "chemin SQLite : chemin absolu requis".into(),
        ));
    }
    Ok(path)
}

async fn connect(merged: &Value) -> Result<sqlx::SqlitePool, AppError> {
    let path = db_path(merged)?;
    let opts = SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true);
    SqlitePoolOptions::new()
        .max_connections(2)
        .acquire_timeout(std::time::Duration::from_secs(10))
        .connect_with(opts)
        .await
        .map_err(|e| AppError::BadRequest(format!("connexion SQLite : {e}")))
}

fn cell_to_string(row: &SqliteRow, idx: usize) -> String {
    if row
        .try_get_raw(idx)
        .map(|r| r.is_null())
        .unwrap_or(true)
    {
        return String::new();
    }
    if let Ok(v) = row.try_get::<String, _>(idx) {
        return v;
    }
    if let Ok(v) = row.try_get::<i64, _>(idx) {
        return v.to_string();
    }
    if let Ok(v) = row.try_get::<f64, _>(idx) {
        return v.to_string();
    }
    if let Ok(v) = row.try_get::<bool, _>(idx) {
        return v.to_string();
    }
    if let Ok(v) = row.try_get::<Vec<u8>, _>(idx) {
        return String::from_utf8_lossy(&v).into_owned();
    }
    String::new()
}

fn rows_to_tabular(db_rows: &[SqliteRow]) -> Vec<Vec<String>> {
    if db_rows.is_empty() {
        return Vec::new();
    }
    let headers: Vec<String> = db_rows[0]
        .columns()
        .iter()
        .map(|c| c.name().to_string())
        .collect();
    let mut out = Vec::with_capacity(db_rows.len() + 1);
    out.push(headers.clone());
    for row in db_rows {
        let cells: Vec<String> = (0..headers.len())
            .map(|i| cell_to_string(row, i))
            .collect();
        out.push(cells);
    }
    out
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let pool = connect(merged).await?;
    let result = sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&pool)
        .await
        .map_err(|e| AppError::BadRequest(format!("test SQLite : {e}")))?;
    pool.close().await;
    Ok(format!("SQLite OK (SELECT 1 = {result})"))
}

pub async fn read_tabular(
    merged: &Value,
    table: Option<&str>,
    query: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let sql = build_read_sql(table, query, limit)?;
    let pool = connect(merged).await?;
    let result = async {
        let db_rows = sqlx::query(&sql)
            .fetch_all(&pool)
            .await
            .map_err(|e| AppError::BadRequest(format!("requête SQLite : {e}")))?;
        if !db_rows.is_empty() {
            return Ok(rows_to_tabular(&db_rows));
        }
        let mut conn = pool
            .acquire()
            .await
            .map_err(|e| AppError::BadRequest(format!("pool SQLite : {e}")))?;
        let desc = conn
            .describe(&*sql)
            .await
            .map_err(|e| AppError::BadRequest(format!("schéma SQLite : {e}")))?;
        let headers: Vec<String> = desc
            .columns()
            .iter()
            .map(|c| c.name().to_string())
            .collect();
        if headers.is_empty() {
            return Ok(Vec::new());
        }
        Ok(vec![headers])
    }
    .await;
    pool.close().await;
    result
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
    let pool = connect(merged).await?;
    let result = async {
        if truncate {
            let ident = quote_ident(table)?;
            sqlx::query(&format!("DELETE FROM {ident}"))
                .execute(&pool)
                .await
                .map_err(|e| AppError::BadRequest(format!("DELETE (truncate) : {e}")))?;
        }
        let mut written = 0usize;
        for row in rows {
            let mut q = sqlx::query(&insert_sql);
            for i in 0..headers.len() {
                let val = row.get(i).map(|s| s.as_str()).unwrap_or("");
                q = q.bind(val.to_string());
            }
            q.execute(&pool)
                .await
                .map_err(|e| AppError::BadRequest(format!("INSERT SQLite : {e}")))?;
            written += 1;
        }
        Ok(written)
    }
    .await;
    pool.close().await;
    result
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
        if std::env::var("BORDERFLOW_SQLITE_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let dir = std::env::temp_dir().join("borderflow_sqlite_smoke.db");
        let path = dir.to_string_lossy().to_string();
        let merged = serde_json::json!({ "path": path });
        let msg = test(&merged).await.expect("sqlite test");
        assert!(msg.contains("OK"), "{msg}");
    }
}
