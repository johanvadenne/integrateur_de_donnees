//! Connecteur DynamoDB (FT-57 v0) — Scan / Query / PutItem batch.

use aws_config::BehaviorVersion;
use aws_sdk_dynamodb::types::AttributeValue;
use aws_sdk_dynamodb::Client;
use serde_json::{json, Value};
use std::collections::HashMap;

use super::tabular_json::{cfg_str, docs_to_tabular};
use crate::error::AppError;

async fn client(merged: &Value) -> Result<Client, AppError> {
    let region = cfg_str(merged, "region").unwrap_or_else(|| "us-east-1".into());
    let mut loader = aws_config::defaults(BehaviorVersion::latest()).region(
        aws_config::Region::new(region),
    );
    if let (Some(ak), Some(sk)) = (
        cfg_str(merged, "access_key").or_else(|| cfg_str(merged, "access_key_id")),
        cfg_str(merged, "secret_key").or_else(|| cfg_str(merged, "secret_access_key")),
    ) {
        let creds = aws_credential_types::Credentials::new(ak, sk, None, None, "borderflow");
        loader = loader.credentials_provider(creds);
    }
    if let Some(ep) = cfg_str(merged, "endpoint") {
        crate::egress::validate_outbound_url(&ep)?;
        let conf = loader.load().await;
        let dyn_conf = aws_sdk_dynamodb::config::Builder::from(&conf)
            .endpoint_url(ep)
            .build();
        return Ok(Client::from_conf(dyn_conf));
    }
    Ok(Client::new(&loader.load().await))
}

fn attr_to_string(v: &AttributeValue) -> String {
    match v {
        AttributeValue::S(s) => s.clone(),
        AttributeValue::N(n) => n.clone(),
        AttributeValue::Bool(b) => b.to_string(),
        AttributeValue::Null(_) => String::new(),
        other => format!("{other:?}"),
    }
}

fn item_to_doc(item: HashMap<String, AttributeValue>) -> Value {
    let mut obj = serde_json::Map::new();
    for (k, v) in item {
        obj.insert(k, Value::String(attr_to_string(&v)));
    }
    Value::Object(obj)
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let client = client(merged).await?;
    client
        .list_tables()
        .limit(1)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("DynamoDB : {e}")))?;
    Ok("DynamoDB OK".into())
}

pub async fn read_tabular(
    merged: &Value,
    table: Option<&str>,
    key_condition: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let table = table
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| cfg_str(merged, "table"))
        .ok_or_else(|| AppError::BadRequest("table DynamoDB requise".into()))?;
    let client = client(merged).await?;
    let lim = limit.unwrap_or(100).min(1000) as i32;

    let items = if let Some(kc) = key_condition.map(str::trim).filter(|s| !s.is_empty()) {
        // Simple equality: pk=value
        let (pk, val) = kc
            .split_once('=')
            .ok_or_else(|| AppError::BadRequest("key_condition attendu pk=value".into()))?;
        client
            .query()
            .table_name(&table)
            .key_condition_expression("#pk = :v")
            .expression_attribute_names("#pk", pk.trim())
            .expression_attribute_values(":v", AttributeValue::S(val.trim().into()))
            .limit(lim)
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("DynamoDB Query : {e}")))?
            .items
            .unwrap_or_default()
    } else {
        client
            .scan()
            .table_name(&table)
            .limit(lim)
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("DynamoDB Scan : {e}")))?
            .items
            .unwrap_or_default()
    };

    let docs: Vec<Value> = items.into_iter().map(item_to_doc).collect();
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
        .or_else(|| cfg_str(merged, "table"))
        .ok_or_else(|| AppError::BadRequest("table DynamoDB requise".into()))?;
    let client = client(merged).await?;
    let mut n = 0usize;
    for row in rows {
        let mut item = HashMap::new();
        for (i, h) in headers.iter().enumerate() {
            item.insert(
                h.clone(),
                AttributeValue::S(row.get(i).cloned().unwrap_or_default()),
            );
        }
        client
            .put_item()
            .table_name(&table)
            .set_item(Some(item))
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("DynamoDB PutItem : {e}")))?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_DYNAMODB_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let merged = json!({
            "region": std::env::var("AWS_REGION").unwrap_or_else(|_| "us-east-1".into()),
            "table": std::env::var("BORDERFLOW_DYNAMODB_TABLE").unwrap_or_else(|_| "borderflow".into()),
        });
        test(&merged).await.expect("dynamodb smoke");
    }
}
