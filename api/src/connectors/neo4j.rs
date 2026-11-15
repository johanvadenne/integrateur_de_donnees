//! Connecteur Neo4j (FT-49 v0) — Bolt via neo4rs ; Cypher read-only gate + UNWIND write.

use neo4rs::{query, ConfigBuilder, Graph};
use serde_json::{json, Value};
use std::collections::HashMap;

use super::tabular_json::{cfg_port, cfg_str, docs_to_tabular};
use crate::egress;
use crate::error::AppError;

async fn connect(merged: &Value) -> Result<Graph, AppError> {
    let host =
        cfg_str(merged, "host").ok_or_else(|| AppError::BadRequest("host Neo4j requis".into()))?;
    let port = cfg_port(merged, 7687);
    egress::validate_outbound_host(&host, port)?;
    let user = cfg_str(merged, "user").unwrap_or_else(|| "neo4j".into());
    let password = merged
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("");
    let uri = format!("bolt://{host}:{port}");
    let config = ConfigBuilder::default()
        .uri(uri)
        .user(user)
        .password(password)
        .build()
        .map_err(|e| AppError::BadRequest(format!("Neo4j config : {e}")))?;
    Graph::connect(config)
        .await
        .map_err(|e| AppError::BadRequest(format!("Neo4j : {e}")))
}

fn gate_read_cypher(q: &str) -> Result<(), AppError> {
    let lower = q.trim_start().to_ascii_lowercase();
    let forbidden = [
        "create ", "merge ", "delete ", "detach ", "set ", "remove ", "drop ", "load ",
    ];
    for f in forbidden {
        if lower.contains(f) {
            return Err(AppError::BadRequest(format!(
                "Neo4j Source : Cypher écriture interdit (« {} »)",
                f.trim()
            )));
        }
    }
    if !(lower.starts_with("match")
        || lower.starts_with("optional match")
        || lower.starts_with("with")
        || lower.starts_with("unwind")
        || lower.starts_with("call")
        || lower.starts_with("return"))
    {
        return Err(AppError::BadRequest(
            "Neo4j Source : Cypher lecture (MATCH/RETURN) requis".into(),
        ));
    }
    Ok(())
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let graph = connect(merged).await?;
    let mut result = graph
        .execute(query("RETURN 1 AS n"))
        .await
        .map_err(|e| AppError::BadRequest(format!("Neo4j : {e}")))?;
    let _ = result
        .next()
        .await
        .map_err(|e| AppError::BadRequest(format!("Neo4j row : {e}")))?;
    Ok("Neo4j OK".into())
}

pub async fn read_tabular(
    merged: &Value,
    cypher: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let q = cypher
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("query Cypher requise".into()))?;
    gate_read_cypher(q)?;
    let lim = limit.unwrap_or(1000).min(10_000);
    let q_lim = if q.to_ascii_lowercase().contains(" limit ") {
        q.to_string()
    } else {
        format!("{q} LIMIT {lim}")
    };

    let graph = connect(merged).await?;
    let mut result = graph
        .execute(query(&q_lim))
        .await
        .map_err(|e| AppError::BadRequest(format!("Neo4j : {e}")))?;

    let mut docs = Vec::new();
    while let Ok(Some(row)) = result.next().await {
        // Serialize whole row via Debug of known string columns when possible.
        let mut obj = serde_json::Map::new();
        // Try common alias patterns; also dump via to::<HashMap>
        if let Ok(map) = row.to::<HashMap<String, String>>() {
            for (k, v) in map {
                obj.insert(k, Value::String(v));
            }
        } else if let Ok(n) = row.get::<i64>("n") {
            obj.insert("n".into(), Value::String(n.to_string()));
        } else {
            obj.insert("_row".into(), Value::String(format!("{row:?}")));
        }
        docs.push(Value::Object(obj));
        if docs.len() as u64 >= lim {
            break;
        }
    }
    Ok(docs_to_tabular(&docs))
}

pub async fn write_rows(
    merged: &Value,
    cypher: Option<&str>,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    let q = cypher
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("UNWIND $rows AS row CREATE (n:BorderFlowRow) SET n += row RETURN count(n)");
    let mutation = if q.to_ascii_lowercase().contains("$rows") {
        q.to_string()
    } else {
        "UNWIND $rows AS row CREATE (n:BorderFlowRow) SET n += row RETURN count(n)".into()
    };

    let graph = connect(merged).await?;
    let row_maps: Vec<HashMap<String, String>> = rows
        .iter()
        .map(|row| {
            let mut obj = HashMap::new();
            for (i, h) in headers.iter().enumerate() {
                obj.insert(h.clone(), row.get(i).cloned().unwrap_or_default());
            }
            obj
        })
        .collect();

    graph
        .run(query(&mutation).param("rows", row_maps))
        .await
        .map_err(|e| AppError::BadRequest(format!("Neo4j write : {e}")))?;
    Ok(rows.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_NEO4J_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let host = std::env::var("BORDERFLOW_NEO4J_HOST").unwrap_or_else(|_| "127.0.0.1".into());
        let password = std::env::var("BORDERFLOW_NEO4J_PASSWORD").unwrap_or_default();
        let merged = json!({ "host": host, "port": 7687, "user": "neo4j", "password": password });
        test(&merged).await.expect("neo4j smoke");
    }
}
