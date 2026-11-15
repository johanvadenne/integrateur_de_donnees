//! Azure SQL (FT-79) — alias wire SQL Server (tiberius).

use serde_json::Value;

use super::sqlserver;
use super::tabular_json::cfg_str;
use crate::error::AppError;

fn with_defaults(merged: &Value) -> Value {
    let mut m = merged.clone();
    if let Some(obj) = m.as_object_mut() {
        if !obj.contains_key("port") {
            obj.insert("port".into(), Value::from(1433));
        }
        // Azure SQL exige TLS
        obj.entry("encrypt".to_string())
            .or_insert_with(|| Value::Bool(true));
        obj.entry("trust_cert".to_string())
            .or_insert_with(|| Value::Bool(false));
        if let Some(server) = cfg_str(merged, "server").or_else(|| cfg_str(merged, "host")) {
            obj.insert("host".into(), Value::String(server));
        }
    }
    m
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let msg = sqlserver::test(&with_defaults(merged)).await?;
    Ok(msg.replace("SQL Server", "Azure SQL"))
}

pub async fn read_tabular(
    merged: &Value,
    table: Option<&str>,
    query: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    sqlserver::read_tabular(&with_defaults(merged), table, query, limit).await
}

pub async fn write_rows(
    merged: &Value,
    table: &str,
    headers: &[String],
    rows: &[Vec<String>],
    truncate: bool,
) -> Result<usize, AppError> {
    sqlserver::write_rows(&with_defaults(merged), table, headers, rows, truncate).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_AZURE_SQL_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let merged = json!({
            "host": std::env::var("BORDERFLOW_AZURE_SQL_HOST").unwrap_or_default(),
            "database": std::env::var("BORDERFLOW_AZURE_SQL_DB").unwrap_or_default(),
            "user": std::env::var("BORDERFLOW_AZURE_SQL_USER").unwrap_or_default(),
            "password": std::env::var("BORDERFLOW_AZURE_SQL_PASSWORD").unwrap_or_default(),
        });
        test(&merged).await.expect("azure sql smoke");
    }
}
