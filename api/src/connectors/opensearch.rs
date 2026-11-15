//! Connecteur OpenSearch (FT-49 v0) — miroir Elasticsearch ; GET /, search, bulk.

use serde_json::{json, Value};

use super::tabular_json::{cfg_port, cfg_str, docs_to_tabular, tabular_to_docs};
use crate::egress;
use crate::error::AppError;

fn base_url(merged: &Value) -> Result<String, AppError> {
    let host = cfg_str(merged, "host").ok_or_else(|| AppError::BadRequest("host requis".into()))?;
    let port = cfg_port(merged, 9200);
    egress::validate_outbound_host(&host, port)?;
    let ssl = cfg_str(merged, "ssl")
        .unwrap_or_else(|| "prefer".into())
        .to_ascii_lowercase();
    // prefer/disable → http (OS local souvent en clair) ; require → https
    let scheme = if ssl == "require" { "https" } else { "http" };
    Ok(format!("{scheme}://{host}:{port}"))
}

fn http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .danger_accept_invalid_certs(false)
        .build()
        .map_err(|_| AppError::Internal)
}

fn auth(req: reqwest::RequestBuilder, merged: &Value) -> reqwest::RequestBuilder {
    let user = cfg_str(merged, "user");
    let password = merged
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("");
    match user {
        Some(u) => req.basic_auth(u, Some(password)),
        None if !password.is_empty() => req.basic_auth("elastic", Some(password)),
        None => req,
    }
}

pub fn build_search_body(query: Option<&str>, limit: Option<u64>) -> Result<Value, AppError> {
    let size = limit.unwrap_or(1000).min(10_000);
    let q = if let Some(raw) = query.map(str::trim).filter(|s| !s.is_empty()) {
        serde_json::from_str::<Value>(raw)
            .map_err(|e| AppError::BadRequest(format!("query OS JSON invalide : {e}")))?
    } else {
        json!({ "match_all": {} })
    };
    Ok(json!({ "size": size, "query": q }))
}

pub fn build_bulk_ndjson(index: &str, docs: &[Value]) -> Result<String, AppError> {
    let index = index.trim();
    if index.is_empty() {
        return Err(AppError::BadRequest("index requis".into()));
    }
    let mut buf = String::new();
    for doc in docs {
        buf.push_str(&json!({ "index": { "_index": index } }).to_string());
        buf.push('\n');
        buf.push_str(&doc.to_string());
        buf.push('\n');
    }
    Ok(buf)
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let base = base_url(merged)?;
    let client = http_client()?;
    let resp = auth(client.get(format!("{base}/")), merged)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("connexion OpenSearch : {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "OpenSearch HTTP {}",
            resp.status()
        )));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("réponse OS : {e}")))?;
    let name = body
        .get("cluster_name")
        .and_then(Value::as_str)
        .unwrap_or("?");
    Ok(format!("OpenSearch OK ({name})"))
}

pub async fn read_tabular(
    merged: &Value,
    index: Option<&str>,
    query: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let index = index
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("index requis".into()))?;
    let base = base_url(merged)?;
    let body = build_search_body(query, limit)?;
    let client = http_client()?;
    let resp = auth(
        client
            .post(format!("{base}/{index}/_search"))
            .header("Content-Type", "application/json")
            .json(&body),
        merged,
    )
    .send()
    .await
    .map_err(|e| AppError::BadRequest(format!("search OS : {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!(
            "search OS HTTP {status}: {text}"
        )));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("réponse search OS : {e}")))?;
    let hits = body
        .pointer("/hits/hits")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let docs: Vec<Value> = hits
        .into_iter()
        .map(|h| {
            h.get("_source")
                .cloned()
                .unwrap_or_else(|| json!({}))
        })
        .collect();
    Ok(docs_to_tabular(&docs))
}

pub async fn write_rows(
    merged: &Value,
    index: &str,
    headers: &[String],
    rows: &[Vec<String>],
    truncate: bool,
) -> Result<usize, AppError> {
    let index = index.trim();
    if index.is_empty() {
        return Err(AppError::BadRequest("index requis".into()));
    }
    let base = base_url(merged)?;
    let client = http_client()?;
    if truncate {
        let resp = auth(
            client
                .post(format!("{base}/{index}/_delete_by_query"))
                .header("Content-Type", "application/json")
                .json(&json!({ "query": { "match_all": {} } })),
            merged,
        )
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("delete_by_query : {e}")))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::BadRequest(format!(
                "truncate OS HTTP {status}: {text}"
            )));
        }
    }
    let docs = tabular_to_docs(headers, rows)?;
    if docs.is_empty() {
        return Ok(0);
    }
    let ndjson = build_bulk_ndjson(index, &docs)?;
    let resp = auth(
        client
            .post(format!("{base}/_bulk"))
            .header("Content-Type", "application/x-ndjson")
            .body(ndjson),
        merged,
    )
    .send()
    .await
    .map_err(|e| AppError::BadRequest(format!("bulk OS : {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!(
            "bulk OS HTTP {status}: {text}"
        )));
    }
    Ok(docs.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_body_default() {
        let b = build_search_body(None, Some(10)).unwrap();
        assert_eq!(b["size"], 10);
        assert!(b["query"].get("match_all").is_some());
    }

    #[test]
    fn bulk_ndjson_lines() {
        let docs = vec![json!({"a":1})];
        let s = build_bulk_ndjson("idx", &docs).unwrap();
        let lines: Vec<_> = s.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("\"_index\":\"idx\""));
    }

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_OPENSEARCH_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        std::env::set_var("ALLOW_PRIVATE_EGRESS", "true");
        let merged = json!({
            "host": std::env::var("ES_HOST").unwrap_or_else(|_| "127.0.0.1".into()),
            "port": 9200u64,
            "ssl": "disable",
        });
        let msg = test(&merged).await.expect("es ping");
        assert!(msg.contains("OK"), "{msg}");
    }
}
