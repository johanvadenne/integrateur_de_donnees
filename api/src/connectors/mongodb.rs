//! Connecteur MongoDB (FT-28 v0) — ping, find, insert_many.

use futures_util::TryStreamExt;
use mongodb::bson::{doc, Document};
use mongodb::options::FindOptions;
use mongodb::Client;
use serde_json::Value;

use super::tabular_json::{cfg_port, cfg_str, docs_to_tabular, tabular_to_docs};
use crate::egress;
use crate::error::AppError;

pub fn build_uri(merged: &Value) -> Result<String, AppError> {
    if let Some(uri) = cfg_str(merged, "uri").or_else(|| cfg_str(merged, "url")) {
        return Ok(uri);
    }
    let host = cfg_str(merged, "host").ok_or_else(|| AppError::BadRequest("host requis".into()))?;
    let port = cfg_port(merged, 27017);
    egress::validate_outbound_host(&host, port)?;
    let user = cfg_str(merged, "user");
    let password = merged
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("");
    Ok(match user {
        Some(u) if !password.is_empty() => {
            let uenc = urlencoding_simple(&u);
            let penc = urlencoding_simple(password);
            format!("mongodb://{uenc}:{penc}@{host}:{port}")
        }
        Some(u) => {
            let uenc = urlencoding_simple(&u);
            format!("mongodb://{uenc}@{host}:{port}")
        }
        None => format!("mongodb://{host}:{port}"),
    })
}

fn urlencoding_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

async fn client(merged: &Value) -> Result<Client, AppError> {
    let uri = build_uri(merged)?;
    if let Some(host) = cfg_str(merged, "host") {
        let port = cfg_port(merged, 27017);
        egress::validate_outbound_host(&host, port)?;
    }
    Client::with_uri_str(&uri)
        .await
        .map_err(|e| AppError::BadRequest(format!("connexion MongoDB : {e}")))
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let client = client(merged).await?;
    client
        .database("admin")
        .run_command(doc! { "ping": 1 }, None)
        .await
        .map_err(|e| AppError::BadRequest(format!("ping MongoDB : {e}")))?;
    Ok("MongoDB OK (ping)".into())
}

fn parse_filter(raw: Option<&str>) -> Result<Document, AppError> {
    let raw = raw.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("{}");
    let v: Value = serde_json::from_str(raw)
        .map_err(|e| AppError::BadRequest(format!("filtre MongoDB JSON invalide : {e}")))?;
    mongodb::bson::to_document(&v)
        .map_err(|e| AppError::BadRequest(format!("filtre MongoDB : {e}")))
}

pub async fn read_tabular(
    merged: &Value,
    database: Option<&str>,
    collection: Option<&str>,
    filter: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let database = database
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| cfg_str(merged, "database"))
        .ok_or_else(|| AppError::BadRequest("database requise".into()))?;
    let collection = collection
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| AppError::BadRequest("collection requise".into()))?;

    let client = client(merged).await?;
    let coll = client
        .database(&database)
        .collection::<Document>(&collection);
    let filter_doc = parse_filter(filter)?;
    let mut opts = FindOptions::default();
    if let Some(n) = limit {
        opts.limit = Some(n as i64);
    }
    let cursor = coll
        .find(filter_doc, opts)
        .await
        .map_err(|e| AppError::BadRequest(format!("find MongoDB : {e}")))?;
    let docs: Vec<Document> = cursor
        .try_collect()
        .await
        .map_err(|e| AppError::BadRequest(format!("lecture MongoDB : {e}")))?;
    let values: Vec<Value> = docs
        .into_iter()
        .map(|d| mongodb::bson::from_document::<Value>(d).unwrap_or(Value::Null))
        .collect();
    Ok(docs_to_tabular(&values))
}

pub async fn write_rows(
    merged: &Value,
    database: &str,
    collection: &str,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    let database = database.trim();
    let collection = collection.trim();
    if database.is_empty() || collection.is_empty() {
        return Err(AppError::BadRequest("database et collection requis".into()));
    }
    let docs = tabular_to_docs(headers, rows)?;
    if docs.is_empty() {
        return Ok(0);
    }
    let client = client(merged).await?;
    let coll = client.database(database).collection::<Document>(collection);
    let bson_docs: Vec<Document> = docs
        .iter()
        .map(mongodb::bson::to_document)
        .collect::<Result<_, _>>()
        .map_err(|e| AppError::BadRequest(format!("document MongoDB : {e}")))?;
    let n = bson_docs.len();
    coll.insert_many(bson_docs, None)
        .await
        .map_err(|e| AppError::BadRequest(format!("insert MongoDB : {e}")))?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn uri_from_parts() {
        let merged = json!({
            "host": "127.0.0.1",
            "port": 27017,
            "user": "u",
            "password": "p@ss"
        });
        std::env::set_var("ALLOW_PRIVATE_EGRESS", "true");
        let uri = build_uri(&merged).unwrap();
        assert!(uri.starts_with("mongodb://u:p%40ss@127.0.0.1:27017"));
    }

    #[test]
    fn uri_direct() {
        let merged = json!({ "uri": "mongodb://example.com:27017" });
        assert_eq!(build_uri(&merged).unwrap(), "mongodb://example.com:27017");
    }

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_MONGO_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        std::env::set_var("ALLOW_PRIVATE_EGRESS", "true");
        let merged = json!({
            "host": std::env::var("MONGO_HOST").unwrap_or_else(|_| "127.0.0.1".into()),
            "port": 27017u64,
            "database": "borderflow_smoke",
        });
        let msg = test(&merged).await.expect("mongo ping");
        assert!(msg.contains("OK"), "{msg}");
    }
}
