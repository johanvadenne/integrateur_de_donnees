//! Connecteur MongoDB (T-065) : find (avec filtre) et insert / upsert.
//! Config (fusionnée avec la connexion) : `{ "uri"|"host"/"port"/"user"/"password",
//! "database", "collection", "operation": "read|write", "filter": {…},
//! "mode": "insert|upsert", "conflict_key": "email" }`.

use std::collections::HashMap;

use futures_util::TryStreamExt;
use mongodb::bson::Document;
use mongodb::Client;
use serde_json::Value;

use super::{resolve_connection, single};
use crate::nodes::{Batch, Outputs};

pub async fn mongodb(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let params = resolve_connection(config, connections)?;
    let uri = mongo_uri(&params);
    let database = params
        .get("database")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("connector/mongodb : config.database requis"))?;
    let collection = params
        .get("collection")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("connector/mongodb : config.collection requis"))?;

    let client = Client::with_uri_str(&uri)
        .await
        .map_err(|e| anyhow::anyhow!("connexion MongoDB : {e}"))?;
    let coll = client.database(database).collection::<Document>(collection);

    let operation = params
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("read");
    match operation {
        "read" => {
            let filter = params
                .get("filter")
                .and_then(Value::as_object)
                .map(mongodb::bson::to_document)
                .transpose()
                .map_err(|e| anyhow::anyhow!("filtre MongoDB invalide : {e}"))?
                .unwrap_or_default();
            let cursor = coll
                .find(filter)
                .await
                .map_err(|e| anyhow::anyhow!("requête MongoDB : {e}"))?;
            let docs: Vec<Document> = cursor
                .try_collect()
                .await
                .map_err(|e| anyhow::anyhow!("lecture MongoDB : {e}"))?;
            let out: Batch = docs
                .into_iter()
                .map(|d| mongodb::bson::from_document::<Value>(d).unwrap_or(Value::Null))
                .collect();
            Ok(single(out))
        }
        "write" => {
            if rows.is_empty() {
                return Ok(single(rows));
            }
            let upsert = params.get("mode").and_then(Value::as_str) == Some("upsert");
            if upsert {
                let key = params
                    .get("conflict_key")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow::anyhow!("mode upsert : config.conflict_key requis"))?;
                let keys: Vec<&str> = key.split(',').map(str::trim).collect();
                for row in &rows {
                    let document = mongodb::bson::to_document(row)
                        .map_err(|e| anyhow::anyhow!("document MongoDB invalide : {e}"))?;
                    let mut filter = Document::new();
                    for k in &keys {
                        if let Some(v) = document.get(*k) {
                            filter.insert((*k).to_string(), v.clone());
                        }
                    }
                    coll.replace_one(filter, document)
                        .upsert(true)
                        .await
                        .map_err(|e| anyhow::anyhow!("upsert MongoDB : {e}"))?;
                }
            } else {
                let docs: Vec<Document> = rows
                    .iter()
                    .map(mongodb::bson::to_document)
                    .collect::<Result<_, _>>()
                    .map_err(|e| anyhow::anyhow!("document MongoDB invalide : {e}"))?;
                coll.insert_many(docs)
                    .await
                    .map_err(|e| anyhow::anyhow!("insertion MongoDB : {e}"))?;
            }
            Ok(single(rows))
        }
        other => anyhow::bail!("connector/mongodb : operation « {other} » (read ou write)"),
    }
}

pub(crate) fn mongo_uri(params: &Value) -> String {
    if let Some(uri) = params
        .get("uri")
        .or_else(|| params.get("url"))
        .and_then(Value::as_str)
    {
        return uri.to_string();
    }
    let host = params
        .get("host")
        .and_then(Value::as_str)
        .unwrap_or("localhost");
    let port = params.get("port").and_then(Value::as_u64).unwrap_or(27017);
    match (
        params.get("user").and_then(Value::as_str),
        params.get("password").and_then(Value::as_str),
    ) {
        (Some(user), Some(password)) => format!("mongodb://{user}:{password}@{host}:{port}"),
        _ => format!("mongodb://{host}:{port}"),
    }
}
