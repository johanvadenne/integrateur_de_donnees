//! Connecteur Cassandra / Scylla (FT-49 v0) — CQL SELECT/INSERT via scylla.

use serde_json::{json, Value};

use super::tabular_json::{cfg_port, cfg_str, docs_to_tabular};
use crate::egress;
use crate::error::AppError;

async fn connect(merged: &Value) -> Result<scylla::Session, AppError> {
    let host =
        cfg_str(merged, "host").ok_or_else(|| AppError::BadRequest("host Cassandra requis".into()))?;
    let port = cfg_port(merged, 9042);
    egress::validate_outbound_host(&host, port)?;
    let mut builder = scylla::SessionBuilder::new().known_node(format!("{host}:{port}"));
    if let Some(user) = cfg_str(merged, "user") {
        let password = merged
            .get("password")
            .and_then(Value::as_str)
            .unwrap_or("");
        builder = builder.user(user, password);
    }
    builder
        .build()
        .await
        .map_err(|e| AppError::BadRequest(format!("Cassandra : {e}")))
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let session = connect(merged).await?;
    session
        .query_unpaged("SELECT now() FROM system.local", &[])
        .await
        .map_err(|e| AppError::BadRequest(format!("Cassandra query : {e}")))?;
    Ok("Cassandra OK".into())
}

fn gate_read_cql(query: &str) -> Result<(), AppError> {
    let q = query.trim_start().to_ascii_lowercase();
    if !q.starts_with("select") {
        return Err(AppError::BadRequest(
            "Cassandra Source : seul SELECT autorisé".into(),
        ));
    }
    Ok(())
}

pub async fn read_tabular(
    merged: &Value,
    query: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let q = query
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            let ks = cfg_str(merged, "keyspace")?;
            let table = cfg_str(merged, "table")?;
            let lim = limit.unwrap_or(1000).min(10_000);
            Some(format!("SELECT * FROM {ks}.{table} LIMIT {lim}"))
        })
        .ok_or_else(|| AppError::BadRequest("query ou keyspace+table Cassandra requis".into()))?;
    gate_read_cql(&q)?;

    let session = connect(merged).await?;
    if let Some(ks) = cfg_str(merged, "keyspace") {
        session
            .use_keyspace(ks, false)
            .await
            .map_err(|e| AppError::BadRequest(format!("Cassandra keyspace : {e}")))?;
    }
    let result = session
        .query_unpaged(q, &[])
        .await
        .map_err(|e| AppError::BadRequest(format!("Cassandra SELECT : {e}")))?;

    #[allow(deprecated)]
    let legacy = result
        .into_legacy_result()
        .map_err(|e| AppError::BadRequest(format!("Cassandra rows : {e}")))?;

    let colnames: Vec<String> = legacy
        .col_specs()
        .iter()
        .map(|c| c.name().to_string())
        .collect();

    let mut docs = Vec::new();
    #[allow(deprecated)]
    for row in legacy.rows.unwrap_or_default() {
        let mut obj = serde_json::Map::new();
        for (i, name) in colnames.iter().enumerate() {
            let cell = row
                .columns
                .get(i)
                .and_then(|c| c.as_ref())
                .map(|c| format!("{c:?}"))
                .unwrap_or_default();
            obj.insert(name.clone(), Value::String(cell));
        }
        docs.push(Value::Object(obj));
    }
    if let Some(n) = limit {
        docs.truncate(n as usize);
    }
    Ok(docs_to_tabular(&docs))
}

pub async fn write_rows(
    merged: &Value,
    table: Option<&str>,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    let table = table
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            let ks = cfg_str(merged, "keyspace")?;
            let t = cfg_str(merged, "table")?;
            Some(format!("{ks}.{t}"))
        })
        .ok_or_else(|| AppError::BadRequest("table Cassandra requise".into()))?;
    if headers.is_empty() {
        return Err(AppError::BadRequest("colonnes Cassandra requises".into()));
    }
    let cols = headers.join(", ");
    let placeholders = (0..headers.len())
        .map(|_| "?")
        .collect::<Vec<_>>()
        .join(", ");
    let cql = format!("INSERT INTO {table} ({cols}) VALUES ({placeholders})");

    let session = connect(merged).await?;
    if let Some(ks) = cfg_str(merged, "keyspace") {
        let _ = session.use_keyspace(ks, false).await;
    }
    let mut n = 0usize;
    for row in rows {
        let vals: Vec<String> = (0..headers.len())
            .map(|i| row.get(i).cloned().unwrap_or_default())
            .collect();
        session
            .query_unpaged(cql.as_str(), vals)
            .await
            .map_err(|e| AppError::BadRequest(format!("Cassandra INSERT : {e}")))?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_CASSANDRA_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let host =
            std::env::var("BORDERFLOW_CASSANDRA_HOST").unwrap_or_else(|_| "127.0.0.1".into());
        let merged = json!({ "host": host, "port": 9042 });
        test(&merged).await.expect("cassandra smoke");
    }
}
