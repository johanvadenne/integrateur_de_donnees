//! Connecteur PostgreSQL (FT-27 v0) — test, lecture table/SELECT, INSERT.

use serde_json::Value;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgRow, PgSslMode};
use sqlx::{Column, Executor, Row, ValueRef};

use crate::egress;
use crate::error::AppError;

fn cfg_str(merged: &Value, key: &str) -> Option<String> {
    merged
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn cfg_port(merged: &Value) -> u16 {
    merged
        .get("port")
        .and_then(Value::as_u64)
        .unwrap_or(5432)
        .clamp(1, 65535) as u16
}

fn ssl_mode(merged: &Value) -> PgSslMode {
    match cfg_str(merged, "ssl")
        .unwrap_or_else(|| "prefer".into())
        .to_ascii_lowercase()
        .as_str()
    {
        "disable" | "false" | "off" => PgSslMode::Disable,
        "require" | "required" => PgSslMode::Require,
        _ => PgSslMode::Prefer,
    }
}

/// Quote un identifiant SQL (`schema.table` → `"schema"."table"`).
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

/// Refuse toute requête hors SELECT / WITH.
pub fn assert_read_query(sql: &str) -> Result<(), AppError> {
    let q = sql.trim().trim_end_matches(';');
    if q.is_empty() {
        return Err(AppError::BadRequest("requête vide".into()));
    }
    let lower = q.to_ascii_lowercase();
    if !(lower.starts_with("select") || lower.starts_with("with")) {
        return Err(AppError::BadRequest(
            "lecture PostgreSQL : seules les requêtes SELECT/WITH sont autorisées".into(),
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

/// Construit `INSERT INTO … (cols) VALUES ($1,…)` (sans exécuter).
pub fn build_insert_sql(table: &str, columns: &[String]) -> Result<String, AppError> {
    if columns.is_empty() {
        return Err(AppError::BadRequest("aucune colonne pour INSERT".into()));
    }
    let ident = quote_ident(table)?;
    let cols: Result<Vec<_>, _> = columns.iter().map(|c| quote_ident(c)).collect();
    let cols = cols?;
    let placeholders: Vec<_> = (1..=cols.len()).map(|i| format!("${i}")).collect();
    Ok(format!(
        "INSERT INTO {ident} ({}) VALUES ({})",
        cols.join(", "),
        placeholders.join(", ")
    ))
}

async fn connect(merged: &Value) -> Result<sqlx::PgPool, AppError> {
    let host = cfg_str(merged, "host").ok_or_else(|| AppError::BadRequest("host requis".into()))?;
    let port = cfg_port(merged);
    egress::validate_outbound_host(&host, port)?;
    let database = cfg_str(merged, "database")
        .ok_or_else(|| AppError::BadRequest("database requise".into()))?;
    let user = cfg_str(merged, "user")
        .ok_or_else(|| AppError::BadRequest("utilisateur requis".into()))?;
    let password = merged
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let opts = PgConnectOptions::new()
        .host(&host)
        .port(port)
        .database(&database)
        .username(&user)
        .password(&password)
        .ssl_mode(ssl_mode(merged));

    PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(std::time::Duration::from_secs(10))
        .connect_with(opts)
        .await
        .map_err(|e| AppError::BadRequest(format!("connexion PostgreSQL : {e}")))
}

fn cell_to_string(row: &PgRow, idx: usize) -> String {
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
    if let Ok(v) = row.try_get::<chrono::DateTime<chrono::Utc>, _>(idx) {
        return v.to_rfc3339();
    }
    if let Ok(v) = row.try_get::<chrono::NaiveDateTime, _>(idx) {
        return v.to_string();
    }
    if let Ok(v) = row.try_get::<chrono::NaiveDate, _>(idx) {
        return v.to_string();
    }
    if let Ok(v) = row.try_get::<serde_json::Value, _>(idx) {
        return v.to_string();
    }
    String::new()
}

fn rows_to_tabular(db_rows: &[PgRow]) -> Vec<Vec<String>> {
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
        .map_err(|e| AppError::BadRequest(format!("test PostgreSQL : {e}")))?;
    pool.close().await;
    Ok(format!("PostgreSQL OK (SELECT 1 = {result})"))
}

/// Lecture → lignes tabulaires (ligne 0 = headers). Table vide → headers seuls.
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
            .map_err(|e| AppError::BadRequest(format!("requête PostgreSQL : {e}")))?;
        if !db_rows.is_empty() {
            return Ok(rows_to_tabular(&db_rows));
        }
        // 0 lignes : récupère les noms de colonnes via describe.
        let mut conn = pool
            .acquire()
            .await
            .map_err(|e| AppError::BadRequest(format!("pool PostgreSQL : {e}")))?;
        let desc = conn
            .describe(&*sql)
            .await
            .map_err(|e| AppError::BadRequest(format!("schéma PostgreSQL : {e}")))?;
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

/// Exécute un SQL non-SELECT (UNLOAD/COPY Redshift, DDL…).
pub async fn execute_sql(merged: &Value, sql: &str) -> Result<(), AppError> {
    let pool = connect(merged).await?;
    let result = sqlx::query(sql)
        .execute(&pool)
        .await
        .map_err(|e| AppError::BadRequest(format!("SQL execute : {e}")));
    pool.close().await;
    result.map(|_| ())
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
            sqlx::query(&format!("TRUNCATE TABLE {ident}"))
                .execute(&pool)
                .await
                .map_err(|e| AppError::BadRequest(format!("TRUNCATE : {e}")))?;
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
                .map_err(|e| AppError::BadRequest(format!("INSERT PostgreSQL : {e}")))?;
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
    fn quote_simple_and_schema() {
        assert_eq!(quote_ident("clients").unwrap(), "\"clients\"");
        assert_eq!(quote_ident("public.clients").unwrap(), "\"public\".\"clients\"");
        assert!(quote_ident("bad;drop").is_err());
        assert!(quote_ident("").is_err());
    }

    #[test]
    fn read_query_gate() {
        assert!(assert_read_query("SELECT 1").is_ok());
        assert!(assert_read_query("  with x as (select 1) select * from x").is_ok());
        assert!(assert_read_query("DELETE FROM t").is_err());
        assert!(assert_read_query("INSERT INTO t VALUES (1)").is_err());
    }

    #[test]
    fn build_read_and_insert() {
        let sql = build_read_sql(Some("public.t"), None, Some(10)).unwrap();
        assert_eq!(sql, "SELECT * FROM \"public\".\"t\" LIMIT 10");
        let q = build_read_sql(None, Some("SELECT id FROM t"), None).unwrap();
        assert_eq!(q, "SELECT id FROM t");
        assert!(build_read_sql(None, Some("DROP TABLE t"), None).is_err());
        assert!(build_read_sql(None, None, None).is_err());
        let ins = build_insert_sql("t", &["a".into(), "b".into()]).unwrap();
        assert_eq!(ins, "INSERT INTO \"t\" (\"a\", \"b\") VALUES ($1, $2)");
        assert!(build_insert_sql("t", &[]).is_err());
    }

    /// Smoke optionnel : `BORDERFLOW_PG_SMOKE=1` + config via env
    /// (`PGHOST`/`PGPORT`/`PGDATABASE`/`PGUSER`/`PGPASSWORD`).
    #[tokio::test]
    async fn smoke_test_and_read_if_env() {
        if std::env::var("BORDERFLOW_PG_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let host = std::env::var("PGHOST").unwrap_or_else(|_| "127.0.0.1".into());
        let port: u64 = std::env::var("PGPORT")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(5432);
        let database = std::env::var("PGDATABASE").unwrap_or_else(|_| "postgres".into());
        let user = std::env::var("PGUSER").unwrap_or_else(|_| "postgres".into());
        let password = std::env::var("PGPASSWORD").unwrap_or_default();
        let merged = serde_json::json!({
            "host": host,
            "port": port,
            "database": database,
            "user": user,
            "password": password,
            "ssl": "disable",
        });
        // LAN self-host
        std::env::set_var("ALLOW_PRIVATE_EGRESS", "true");
        let msg = test(&merged).await.expect("test PG");
        assert!(msg.contains("OK"), "{msg}");
        let rows = read_tabular(&merged, None, Some("SELECT 1 AS n"), Some(1))
            .await
            .expect("read");
        assert!(!rows.is_empty());
        assert_eq!(rows[0], vec!["n".to_string()]);
    }
}
