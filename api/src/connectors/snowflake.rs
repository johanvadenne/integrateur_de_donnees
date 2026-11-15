//! Connecteur Snowflake (FT-42 v0) — SQL API REST.

use serde_json::{json, Value};

use super::tabular_json::cfg_str;
use crate::egress;
use crate::error::AppError;

fn http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| AppError::Internal)
}

fn account_host(merged: &Value) -> Result<String, AppError> {
    if let Some(host) = cfg_str(merged, "host") {
        return Ok(host);
    }
    let account = cfg_str(merged, "account")
        .ok_or_else(|| AppError::BadRequest("account ou host Snowflake requis".into()))?;
    Ok(format!("{account}.snowflakecomputing.com"))
}

fn base_url(merged: &Value) -> Result<String, AppError> {
    let host = account_host(merged)?;
    let url = format!("https://{host}");
    egress::validate_outbound_url(&url)?;
    Ok(url)
}

pub fn assert_read_query(sql: &str) -> Result<(), AppError> {
    let lower = sql.trim().to_ascii_lowercase();
    if !(lower.starts_with("select") || lower.starts_with("with")) {
        return Err(AppError::BadRequest(
            "lecture Snowflake : SELECT/WITH uniquement".into(),
        ));
    }
    Ok(())
}

pub fn quote_ident(raw: &str) -> Result<String, AppError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(AppError::BadRequest("identifiant SQL vide".into()));
    }
    Ok(format!("\"{}\"", raw.replace('"', "\"\"")))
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

async fn run_statement(merged: &Value, sql: &str) -> Result<Value, AppError> {
    let base = base_url(merged)?;
    let user = cfg_str(merged, "user").ok_or_else(|| AppError::BadRequest("user requis".into()))?;
    let password = merged
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("");
    let url = format!("{base}/api/v2/statements");
    egress::validate_outbound_url(&url)?;
    let mut body = json!({ "statement": sql, "timeout": 60 });
    if let Some(map) = body.as_object_mut() {
        if let Some(wh) = cfg_str(merged, "warehouse") {
            map.insert("warehouse".into(), json!(wh));
        }
        if let Some(db) = cfg_str(merged, "database") {
            map.insert("database".into(), json!(db));
        }
        if let Some(schema) = cfg_str(merged, "schema") {
            map.insert("schema".into(), json!(schema));
        }
    }
    let client = http_client()?;
    let resp = client
        .post(&url)
        .basic_auth(user, Some(password))
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .header("X-Snowflake-Authorization-Token-Type", "BASIC")
        .json(&body)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Snowflake : {e}")))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("Snowflake JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "Snowflake HTTP {status} : {val}"
        )));
    }
    Ok(val)
}

fn result_to_tabular(body: &Value) -> Result<Vec<Vec<String>>, AppError> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let meta = body
        .get("resultSetMetaData")
        .or_else(|| body.pointer("/data/resultSetMetaData"));
    let headers: Vec<String> = meta
        .and_then(|m| m.get("rowType"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|c| c.get("name").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if !headers.is_empty() {
        rows.push(headers);
    }
    let data = body
        .get("data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for row in data {
        if let Some(arr) = row.as_array() {
            rows.push(
                arr.iter()
                    .map(|c| match c {
                        Value::Null => String::new(),
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    })
                    .collect(),
            );
        }
    }
    Ok(rows)
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let _ = run_statement(merged, "SELECT 1 AS ok").await?;
    Ok("Snowflake OK".into())
}

pub async fn read_tabular(
    merged: &Value,
    table: Option<&str>,
    query: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let sql = build_read_sql(table, query, limit)?;
    let body = run_statement(merged, &sql).await?;
    result_to_tabular(&body)
}

pub async fn write_rows(
    merged: &Value,
    table: &str,
    headers: &[String],
    rows: &[Vec<String>],
    truncate: bool,
) -> Result<usize, AppError> {
    let ident = quote_ident(table)?;
    if truncate {
        let _ = run_statement(merged, &format!("TRUNCATE TABLE {ident}")).await?;
    }
    if headers.is_empty() || rows.is_empty() {
        return Ok(0);
    }
    let cols: Result<Vec<_>, _> = headers.iter().map(|h| quote_ident(h)).collect();
    let cols = cols?.join(", ");
    let mut written = 0usize;
    for row in rows {
        let vals: Vec<String> = row
            .iter()
            .map(|v| format!("'{}'", v.replace('\'', "''")))
            .collect();
        let sql = format!(
            "INSERT INTO {ident} ({cols}) VALUES ({})",
            vals.join(", ")
        );
        let _ = run_statement(merged, &sql).await?;
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_and_gate() {
        assert!(quote_ident("T").is_ok());
        assert!(assert_read_query("SELECT 1").is_ok());
        assert!(assert_read_query("DELETE FROM t").is_err());
    }

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_SNOWFLAKE_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let merged: Value = serde_json::from_str(
            &std::env::var("BORDERFLOW_SNOWFLAKE_JSON").expect("BORDERFLOW_SNOWFLAKE_JSON"),
        )
        .expect("json");
        test(&merged).await.expect("snowflake test");
    }
}
