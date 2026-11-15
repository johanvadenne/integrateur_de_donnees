//! Connecteur SQL Server (FT-31 v0) — tiberius, test, lecture, INSERT.

use serde_json::Value;
use tiberius::{AuthMethod, Client, Config, EncryptionLevel, Query, Row};
use tokio::net::TcpStream;
use tokio_util::compat::TokioAsyncWriteCompatExt;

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
        .unwrap_or(1433)
        .clamp(1, 65535) as u16
}

/// Quote T-SQL : [schema].[table]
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
        out.push('[');
        out.push_str(&part.replace(']', "]]"));
        out.push(']');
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
            "lecture SQL Server : seules les requêtes SELECT/WITH sont autorisées".into(),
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
        Some(n) => format!("SELECT TOP {n} * FROM {ident}"),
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
    let placeholders = (1..=cols.len())
        .map(|i| format!("@P{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    Ok(format!(
        "INSERT INTO {ident} ({}) VALUES ({placeholders})",
        cols.join(", ")
    ))
}

async fn connect(
    merged: &Value,
) -> Result<Client<tokio_util::compat::Compat<TcpStream>>, AppError> {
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
        .unwrap_or("");

    let mut cfg = Config::new();
    cfg.host(&host);
    cfg.port(port);
    cfg.database(database);
    cfg.authentication(AuthMethod::sql_server(user, password));

    let ssl = cfg_str(merged, "ssl")
        .unwrap_or_else(|| "prefer".into())
        .to_ascii_lowercase();
    match ssl.as_str() {
        "disable" | "false" | "off" => {
            cfg.encryption(EncryptionLevel::NotSupported);
        }
        "require" | "required" => {
            cfg.encryption(EncryptionLevel::Required);
            // Pas de trust_cert : validation certificat stricte.
        }
        _ => {
            // prefer : chiffrement + trust pour self-host / cert auto-signé.
            cfg.encryption(EncryptionLevel::Required);
            cfg.trust_cert();
        }
    }

    let tcp = TcpStream::connect(cfg.get_addr())
        .await
        .map_err(|e| AppError::BadRequest(format!("connexion SQL Server : {e}")))?;
    tcp.set_nodelay(true).ok();
    Client::connect(cfg, tcp.compat_write())
        .await
        .map_err(|e| AppError::BadRequest(format!("session SQL Server : {e}")))
}

fn cell_to_string(row: &Row, idx: usize) -> String {
    if let Ok(Some(v)) = row.try_get::<&str, _>(idx) {
        return v.to_string();
    }
    if let Ok(None) = row.try_get::<&str, _>(idx) {
        return String::new();
    }
    if let Ok(Some(v)) = row.try_get::<i64, _>(idx) {
        return v.to_string();
    }
    if let Ok(Some(v)) = row.try_get::<i32, _>(idx) {
        return v.to_string();
    }
    if let Ok(Some(v)) = row.try_get::<f64, _>(idx) {
        return v.to_string();
    }
    if let Ok(Some(v)) = row.try_get::<bool, _>(idx) {
        return v.to_string();
    }
    String::new()
}

fn rows_to_tabular(db_rows: &[Row]) -> Vec<Vec<String>> {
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
    let mut client = connect(merged).await?;
    let stream = client
        .query("SELECT 1 AS n", &[])
        .await
        .map_err(|e| AppError::BadRequest(format!("test SQL Server : {e}")))?;
    let rows = stream
        .into_first_result()
        .await
        .map_err(|e| AppError::BadRequest(format!("test SQL Server : {e}")))?;
    let n = rows
        .first()
        .and_then(|r| r.try_get::<i32, _>(0).ok().flatten())
        .unwrap_or(0);
    Ok(format!("SQL Server OK (SELECT 1 = {n})"))
}

pub async fn read_tabular(
    merged: &Value,
    table: Option<&str>,
    query: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let sql = build_read_sql(table, query, limit)?;
    let mut client = connect(merged).await?;
    let stream = client
        .query(&sql, &[])
        .await
        .map_err(|e| AppError::BadRequest(format!("requête SQL Server : {e}")))?;
    let db_rows = stream
        .into_first_result()
        .await
        .map_err(|e| AppError::BadRequest(format!("lecture SQL Server : {e}")))?;
    Ok(rows_to_tabular(&db_rows))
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
    let mut client = connect(merged).await?;
    if truncate {
        let ident = quote_ident(table)?;
        client
            .execute(&format!("TRUNCATE TABLE {ident}"), &[])
            .await
            .map_err(|e| AppError::BadRequest(format!("TRUNCATE : {e}")))?;
    }
    let mut written = 0usize;
    for row in rows {
        let mut q = Query::new(&insert_sql);
        for i in 0..headers.len() {
            let val = row.get(i).map(|s| s.as_str()).unwrap_or("");
            q.bind(val.to_string());
        }
        q.execute(&mut client)
            .await
            .map_err(|e| AppError::BadRequest(format!("INSERT SQL Server : {e}")))?;
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_and_gate() {
        assert_eq!(quote_ident("clients").unwrap(), "[clients]");
        assert_eq!(quote_ident("dbo.t").unwrap(), "[dbo].[t]");
        assert!(quote_ident("bad;x").is_err());
        assert!(assert_read_query("SELECT 1").is_ok());
        assert!(assert_read_query("DELETE FROM t").is_err());
    }

    #[test]
    fn build_sql() {
        let sql = build_read_sql(Some("t"), None, Some(5)).unwrap();
        assert_eq!(sql, "SELECT TOP 5 * FROM [t]");
        let ins = build_insert_sql("t", &["a".into(), "b".into()]).unwrap();
        assert_eq!(ins, "INSERT INTO [t] ([a], [b]) VALUES (@P1, @P2)");
    }

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_SQLSERVER_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        std::env::set_var("ALLOW_PRIVATE_EGRESS", "true");
        let merged = serde_json::json!({
            "host": std::env::var("MSSQL_HOST").unwrap_or_else(|_| "127.0.0.1".into()),
            "port": 1433u64,
            "database": std::env::var("MSSQL_DATABASE").unwrap_or_else(|_| "master".into()),
            "user": std::env::var("MSSQL_USER").unwrap_or_else(|_| "sa".into()),
            "password": std::env::var("MSSQL_PASSWORD").unwrap_or_default(),
            "ssl": "prefer",
        });
        let msg = test(&merged).await.expect("sqlserver test");
        assert!(msg.contains("OK"), "{msg}");
    }
}
