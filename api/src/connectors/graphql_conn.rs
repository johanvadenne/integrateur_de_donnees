//! Connecteur GraphQL (FT-47 v0, FT-55 introspection + subscriptions) — query/mutation/subscription → tabular.

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use super::tabular_json::{cfg_str, docs_to_tabular};
use crate::egress;
use crate::error::AppError;

const INTROSPECTION_QUERY: &str = r#"query BorderFlowIntrospection {
  __schema {
    types {
      kind
      name
      fields {
        name
        type {
          kind
          name
          ofType {
            kind
            name
            ofType {
              kind
              name
              ofType {
                kind
                name
              }
            }
          }
        }
      }
    }
  }
}"#;

fn http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| AppError::Internal)
}

fn endpoint(merged: &Value) -> Result<String, AppError> {
    let ep = cfg_str(merged, "endpoint")
        .or_else(|| cfg_str(merged, "base_url"))
        .ok_or_else(|| AppError::BadRequest("endpoint GraphQL requis".into()))?;
    egress::validate_outbound_url(&ep)?;
    Ok(ep)
}

fn http_endpoint_to_ws(ep: &str) -> Result<String, AppError> {
    let ws = if ep.starts_with("https://") {
        ep.replacen("https", "wss", 1)
    } else if ep.starts_with("http://") {
        ep.replacen("http", "ws", 1)
    } else {
        return Err(AppError::BadRequest(
            "endpoint GraphQL doit être http(s) pour dériver le WebSocket".into(),
        ));
    };
    validate_ws_url(&ws)?;
    Ok(ws)
}

/// SSRF — valide ws/wss comme l’équivalent http(s).
fn validate_ws_url(raw: &str) -> Result<(), AppError> {
    let http_equiv = raw
        .replacen("wss://", "https://", 1)
        .replacen("ws://", "http://", 1);
    egress::validate_outbound_url(&http_equiv)
}

fn apply_auth(req: reqwest::RequestBuilder, merged: &Value) -> reqwest::RequestBuilder {
    if let Some(tok) = cfg_str(merged, "token").or_else(|| cfg_str(merged, "access_token")) {
        return req.bearer_auth(tok);
    }
    let user = cfg_str(merged, "user");
    let password = merged.get("password").and_then(Value::as_str).unwrap_or("");
    if let Some(u) = user {
        return req.basic_auth(u, Some(password));
    }
    req
}

fn connection_init_payload(merged: &Value) -> Value {
    if let Some(tok) = cfg_str(merged, "token").or_else(|| cfg_str(merged, "access_token")) {
        return json!({
            "Authorization": format!("Bearer {tok}")
        });
    }
    let user = cfg_str(merged, "user");
    let password = merged.get("password").and_then(Value::as_str).unwrap_or("");
    if let Some(u) = user {
        use base64::Engine;
        let basic = base64::engine::general_purpose::STANDARD.encode(format!("{u}:{password}"));
        return json!({
            "Authorization": format!("Basic {basic}")
        });
    }
    json!({})
}

fn field_type_label(ty: &Value) -> String {
    let mut cur = ty;
    let mut parts: Vec<String> = Vec::new();
    let mut nullable = true;
    loop {
        match cur.get("kind").and_then(Value::as_str) {
            Some("NON_NULL") => {
                nullable = false;
                cur = cur.get("ofType").unwrap_or(&Value::Null);
            }
            Some(kind) => {
                if let Some(name) = cur.get("name").and_then(Value::as_str) {
                    parts.push(name.to_string());
                } else {
                    parts.push(kind.to_string());
                }
                cur = cur.get("ofType").unwrap_or(&Value::Null);
                if cur.is_null() {
                    break;
                }
            }
            _ => break,
        }
    }
    let mut label = parts.join(".");
    if !nullable {
        label.push('!');
    }
    if label.is_empty() {
        "Unknown".into()
    } else {
        label
    }
}

/// Schéma introspecté condensé (types métier + champs).
pub fn summarize_introspection(data: &Value) -> Value {
    let types = data
        .pointer("/__schema/types")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for t in types {
        let Some(name) = t.get("name").and_then(Value::as_str) else {
            continue;
        };
        if name.starts_with("__") {
            continue;
        }
        let kind = t
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("UNKNOWN")
            .to_string();
        if kind != "OBJECT" && kind != "INTERFACE" && kind != "INPUT_OBJECT" {
            continue;
        }
        let fields: Vec<Value> = t
            .get("fields")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|f| {
                        let fname = f.get("name")?.as_str()?;
                        Some(json!({
                            "name": fname,
                            "type": field_type_label(f.get("type").unwrap_or(&Value::Null)),
                        }))
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push(json!({
            "name": name,
            "kind": kind,
            "fields": fields,
        }));
    }
    json!({ "types": out })
}

pub fn introspect_to_tabular(summary: &Value) -> Vec<Vec<String>> {
    let mut rows = vec![vec![
        "type".into(),
        "kind".into(),
        "field".into(),
        "field_type".into(),
    ]];
    if let Some(types) = summary.get("types").and_then(Value::as_array) {
        for t in types {
            let type_name = t.get("name").and_then(Value::as_str).unwrap_or("");
            let kind = t.get("kind").and_then(Value::as_str).unwrap_or("");
            if let Some(fields) = t.get("fields").and_then(Value::as_array) {
                for f in fields {
                    rows.push(vec![
                        type_name.to_string(),
                        kind.to_string(),
                        f.get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        f.get("type")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    ]);
                }
            }
        }
    }
    rows
}

async fn post_graphql(merged: &Value, query: &str, variables: &Value) -> Result<Value, AppError> {
    let ep = endpoint(merged)?;
    let body = json!({ "query": query, "variables": variables });
    let client = http_client()?;
    let resp = apply_auth(client.post(&ep).json(&body), merged)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("GraphQL : {e}")))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("GraphQL JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "GraphQL HTTP {status} : {val}"
        )));
    }
    if let Some(errs) = val.get("errors") {
        return Err(AppError::BadRequest(format!("GraphQL errors : {errs}")));
    }
    Ok(val.get("data").cloned().unwrap_or(Value::Null))
}

pub async fn introspect(merged: &Value) -> Result<Value, AppError> {
  let data = post_graphql(merged, INTROSPECTION_QUERY, &json!({})).await?;
  Ok(summarize_introspection(&data))
}

fn is_subscription_mode(merged: &Value, query: &str) -> bool {
    if cfg_str(merged, "mode").is_some_and(|m| m.eq_ignore_ascii_case("subscription")) {
        return true;
    }
    let trimmed = query.trim();
    trimmed.len() >= 12 && trimmed[..12].eq_ignore_ascii_case("subscription")
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let ep = endpoint(merged)?;
    let client = http_client()?;
    let body = json!({ "query": "{ __typename }" });
    let resp = apply_auth(client.post(&ep).json(&body), merged)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("GraphQL : {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "GraphQL HTTP {}",
            resp.status()
        )));
    }
    Ok(format!("GraphQL OK ({ep})"))
}

async fn read_subscription_tabular(
    merged: &Value,
    query: &str,
    variables: &Value,
    items_path: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let ep = endpoint(merged)?;
    let ws_url = http_endpoint_to_ws(&ep)?;
    let max_msgs = limit.unwrap_or(100).max(1).min(10_000) as usize;

    let (ws_stream, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .map_err(|e| AppError::BadRequest(format!("GraphQL WebSocket : {e}")))?;
    let (mut write, mut read) = ws_stream.split();

    let init = json!({
        "type": "connection_init",
        "payload": connection_init_payload(merged),
    });
    write
        .send(Message::Text(init.to_string()))
        .await
        .map_err(|e| AppError::BadRequest(format!("GraphQL WS init : {e}")))?;

    let sub_id = "borderflow-sub-1";
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut acked = false;

    while tokio::time::Instant::now() < deadline {
        let msg = tokio::time::timeout_at(deadline, read.next())
            .await
            .map_err(|_| AppError::BadRequest("GraphQL WS : délai dépassé (ack)".into()))?
            .ok_or_else(|| AppError::BadRequest("GraphQL WS fermé avant ack".into()))?;
        let msg = msg.map_err(|e| AppError::BadRequest(format!("GraphQL WS : {e}")))?;
        let Message::Text(text) = msg else {
            continue;
        };
        let parsed: Value = serde_json::from_str(&text)
            .map_err(|e| AppError::BadRequest(format!("GraphQL WS JSON : {e}")))?;
        match parsed.get("type").and_then(Value::as_str) {
            Some("connection_ack") => {
                acked = true;
                break;
            }
            Some("connection_error") => {
                return Err(AppError::BadRequest(format!(
                    "GraphQL WS connection_error : {}",
                    parsed.get("payload").unwrap_or(&Value::Null)
                )));
            }
            _ => {}
        }
    }
    if !acked {
        return Err(AppError::BadRequest(
            "GraphQL WS : pas de connection_ack".into(),
        ));
    }

    let sub = json!({
        "type": "subscribe",
        "id": sub_id,
        "payload": { "query": query, "variables": variables },
    });
    write
        .send(Message::Text(sub.to_string()))
        .await
        .map_err(|e| AppError::BadRequest(format!("GraphQL WS subscribe : {e}")))?;

    let mut docs: Vec<Value> = Vec::new();
    while docs.len() < max_msgs && tokio::time::Instant::now() < deadline {
        let msg = tokio::time::timeout_at(deadline, read.next())
            .await
            .map_err(|_| AppError::BadRequest("GraphQL WS : délai dépassé (messages)".into()))?;
        let Some(Ok(Message::Text(text))) = msg else {
            break;
        };
        let parsed: Value = serde_json::from_str(&text)
            .map_err(|e| AppError::BadRequest(format!("GraphQL WS JSON : {e}")))?;
        match parsed.get("type").and_then(Value::as_str) {
            Some("next") if parsed.get("id").and_then(Value::as_str) == Some(sub_id) => {
                if let Some(data) = parsed.pointer("/payload/data") {
                    docs.push(data.clone());
                }
            }
            Some("error") => {
                return Err(AppError::BadRequest(format!(
                    "GraphQL WS error : {}",
                    parsed.get("payload").unwrap_or(&Value::Null)
                )));
            }
            Some("complete") if parsed.get("id").and_then(Value::as_str) == Some(sub_id) => break,
            _ => {}
        }
    }

    let _ = write.send(Message::Close(None)).await;

    let docs = if let Some(path) = items_path.map(str::trim).filter(|s| !s.is_empty()) {
        let mut flat = Vec::new();
        for data in docs {
            let mut cur = &data;
            for seg in path.split('.') {
                cur = cur
                    .get(seg)
                    .ok_or_else(|| AppError::BadRequest(format!("items_path « {path} » introuvable")))?;
            }
            match cur {
                Value::Array(a) => flat.extend(a.clone()),
                Value::Object(o) => flat.push(Value::Object(o.clone())),
                other => flat.push(other.clone()),
            }
        }
        flat
    } else {
        docs
    };
    Ok(docs_to_tabular(&docs))
}

pub async fn read_tabular(
    merged: &Value,
    query: Option<&str>,
    variables: Option<&str>,
    items_path: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let q = query
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("query GraphQL requise".into()))?;
    let vars = if let Some(raw) = variables.map(str::trim).filter(|s| !s.is_empty()) {
        serde_json::from_str::<Value>(raw)
            .map_err(|e| AppError::BadRequest(format!("variables JSON : {e}")))?
    } else {
        json!({})
    };

    if is_subscription_mode(merged, q) {
        return read_subscription_tabular(merged, q, &vars, items_path, limit).await;
    }

    let data = post_graphql(merged, q, &vars).await?;
    let docs = if let Some(path) = items_path.map(str::trim).filter(|s| !s.is_empty()) {
        let mut cur = &data;
        for seg in path.split('.') {
            cur = cur
                .get(seg)
                .ok_or_else(|| AppError::BadRequest(format!("items_path « {path} » introuvable")))?;
        }
        match cur {
            Value::Array(a) => a.clone(),
            Value::Object(o) => vec![Value::Object(o.clone())],
            other => vec![other.clone()],
        }
    } else {
        match data {
            Value::Array(a) => a,
            Value::Object(o) => vec![Value::Object(o)],
            other => vec![other],
        }
    };
    let mut docs = docs;
    if let Some(n) = limit {
        docs.truncate(n as usize);
    }
    Ok(docs_to_tabular(&docs))
}

pub async fn write_rows(
    merged: &Value,
    mutation: &str,
    _headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    let mutation = mutation.trim();
    if mutation.is_empty() {
        return Err(AppError::BadRequest("mutation GraphQL requise".into()));
    }
    let ep = endpoint(merged)?;
    let client = http_client()?;
    let mut n = 0usize;
    for row in rows {
        let vars = json!({ "row": row });
        let body = json!({ "query": mutation, "variables": vars });
        let resp = apply_auth(client.post(&ep).json(&body), merged)
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("GraphQL mutation : {e}")))?;
        if !resp.status().is_success() {
            return Err(AppError::BadRequest(format!(
                "GraphQL mutation HTTP {}",
                resp.status()
            )));
        }
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_skips_introspection_types() {
        let data = json!({
            "__schema": {
                "types": [
                    {
                        "kind": "OBJECT",
                        "name": "Query",
                        "fields": [
                            {
                                "name": "user",
                                "type": {
                                    "kind": "NON_NULL",
                                    "ofType": {
                                        "kind": "OBJECT",
                                        "name": "User",
                                        "ofType": null
                                    }
                                }
                            }
                        ]
                    },
                    {
                        "kind": "OBJECT",
                        "name": "__Schema",
                        "fields": []
                    }
                ]
            }
        });
        let s = summarize_introspection(&data);
        let types = s.get("types").and_then(Value::as_array).unwrap();
        assert_eq!(types.len(), 1);
        assert_eq!(types[0].get("name").and_then(Value::as_str), Some("Query"));
    }

    #[test]
    fn introspect_tabular_has_header() {
        let summary = json!({
            "types": [{
                "name": "User",
                "kind": "OBJECT",
                "fields": [{ "name": "id", "type": "ID!" }]
            }]
        });
        let rows = introspect_to_tabular(&summary);
        assert_eq!(rows[0], vec!["type", "kind", "field", "field_type"]);
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn subscription_detection() {
        let merged = json!({ "mode": "subscription" });
        assert!(is_subscription_mode(&merged, "query { x }"));
        assert!(is_subscription_mode(&json!({}), "subscription { x }"));
        assert!(!is_subscription_mode(&json!({}), "query { x }"));
    }
}