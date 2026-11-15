//! Connecteur Redis (FT-28 v0) — PING, keys/hgetall/lrange/get, set/rpush.

use redis::AsyncCommands;
use serde_json::{json, Value};

use super::tabular_json::{cfg_port, cfg_str, docs_to_tabular};
use crate::egress;
use crate::error::AppError;

pub fn assert_read_op(op: &str) -> Result<(), AppError> {
    match op {
        "keys" | "hgetall" | "lrange" | "get" => Ok(()),
        _ => Err(AppError::BadRequest(format!(
            "lecture Redis : opération « {op} » invalide (keys, hgetall, lrange, get)"
        ))),
    }
}

pub fn assert_write_op(op: &str) -> Result<(), AppError> {
    match op {
        "set" | "rpush" => Ok(()),
        _ => Err(AppError::BadRequest(format!(
            "écriture Redis : opération « {op} » invalide (set, rpush)"
        ))),
    }
}

pub fn build_url(merged: &Value) -> Result<String, AppError> {
    if let Some(url) = cfg_str(merged, "url").or_else(|| cfg_str(merged, "uri")) {
        return Ok(url);
    }
    let host = cfg_str(merged, "host").ok_or_else(|| AppError::BadRequest("host requis".into()))?;
    let port = cfg_port(merged, 6379);
    egress::validate_outbound_host(&host, port)?;
    let db = merged.get("db").and_then(Value::as_u64).unwrap_or(0);
    let password = merged
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("");
    let user = cfg_str(merged, "user");
    Ok(if !password.is_empty() {
        match user {
            Some(u) => format!("redis://{u}:{password}@{host}:{port}/{db}"),
            None => format!("redis://:{password}@{host}:{port}/{db}"),
        }
    } else {
        format!("redis://{host}:{port}/{db}")
    })
}

async fn connection(merged: &Value) -> Result<redis::aio::MultiplexedConnection, AppError> {
    let url = build_url(merged)?;
    if let Some(host) = cfg_str(merged, "host") {
        egress::validate_outbound_host(&host, cfg_port(merged, 6379))?;
    }
    let client =
        redis::Client::open(url).map_err(|e| AppError::BadRequest(format!("client Redis : {e}")))?;
    client
        .get_multiplexed_async_connection()
        .await
        .map_err(|e| AppError::BadRequest(format!("connexion Redis : {e}")))
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let mut con = connection(merged).await?;
    let pong: String = redis::cmd("PING")
        .query_async(&mut con)
        .await
        .map_err(|e| AppError::BadRequest(format!("PING Redis : {e}")))?;
    Ok(format!("Redis OK ({pong})"))
}

pub async fn read_tabular(
    merged: &Value,
    operation: Option<&str>,
    key: Option<&str>,
    pattern: Option<&str>,
) -> Result<Vec<Vec<String>>, AppError> {
    let op = operation
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("keys");
    assert_read_op(op)?;
    let mut con = connection(merged).await?;
    let docs: Vec<Value> = match op {
        "keys" => {
            let pattern = pattern
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("*");
            let found: Vec<String> = con
                .keys(pattern)
                .await
                .map_err(|e| AppError::BadRequest(format!("KEYS : {e}")))?;
            found.into_iter().map(|k| json!({ "key": k })).collect()
        }
        "get" => {
            let k = key
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::BadRequest("key requise pour get".into()))?;
            let value: Option<String> = con
                .get(k)
                .await
                .map_err(|e| AppError::BadRequest(format!("GET : {e}")))?;
            vec![json!({ "key": k, "value": value.unwrap_or_default() })]
        }
        "hgetall" => {
            let k = key
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::BadRequest("key requise pour hgetall".into()))?;
            let map: std::collections::HashMap<String, String> = con
                .hgetall(k)
                .await
                .map_err(|e| AppError::BadRequest(format!("HGETALL : {e}")))?;
            let mut obj = serde_json::Map::new();
            obj.insert("key".into(), json!(k));
            for (f, v) in map {
                obj.insert(f, json!(v));
            }
            vec![Value::Object(obj)]
        }
        "lrange" => {
            let k = key
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::BadRequest("key requise pour lrange".into()))?;
            let items: Vec<String> = con
                .lrange(k, 0, -1)
                .await
                .map_err(|e| AppError::BadRequest(format!("LRANGE : {e}")))?;
            items
                .into_iter()
                .map(|v| json!({ "key": k, "value": v }))
                .collect()
        }
        _ => unreachable!(),
    };
    Ok(docs_to_tabular(&docs))
}

pub async fn write_rows(
    merged: &Value,
    operation: &str,
    key: &str,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    assert_write_op(operation)?;
    let key = key.trim();
    if key.is_empty() {
        return Err(AppError::BadRequest("key requise pour l’écriture Redis".into()));
    }
    let mut con = connection(merged).await?;
    let value_idx = headers.iter().position(|h| h == "value");
    let mut written = 0usize;
    match operation {
        "set" => {
            let row = rows.first().ok_or_else(|| {
                AppError::BadRequest("au moins une ligne requise pour SET".into())
            })?;
            let val = value_idx
                .and_then(|i| row.get(i))
                .map(|s| s.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| row.first().map(|s| s.as_str()))
                .unwrap_or("");
            let _: () = con
                .set(key, val)
                .await
                .map_err(|e| AppError::BadRequest(format!("SET : {e}")))?;
            written = 1;
        }
        "rpush" => {
            for row in rows {
                let val = value_idx
                    .and_then(|i| row.get(i))
                    .map(|s| s.as_str())
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        // première colonne non vide
                        row.iter().map(|s| s.as_str()).find(|s| !s.is_empty())
                    })
                    .unwrap_or("");
                let _: i64 = con
                    .rpush(key, val)
                    .await
                    .map_err(|e| AppError::BadRequest(format!("RPUSH : {e}")))?;
                written += 1;
            }
        }
        _ => unreachable!(),
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn op_gates() {
        assert!(assert_read_op("keys").is_ok());
        assert!(assert_read_op("del").is_err());
        assert!(assert_write_op("set").is_ok());
        assert!(assert_write_op("get").is_err());
    }

    #[test]
    fn url_builder() {
        std::env::set_var("ALLOW_PRIVATE_EGRESS", "true");
        let url = build_url(&json!({"host":"127.0.0.1","port":6379,"db":1})).unwrap();
        assert_eq!(url, "redis://127.0.0.1:6379/1");
    }

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_REDIS_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        std::env::set_var("ALLOW_PRIVATE_EGRESS", "true");
        let merged = json!({
            "host": std::env::var("REDIS_HOST").unwrap_or_else(|_| "127.0.0.1".into()),
            "port": 6379u64,
            "db": 0,
        });
        let msg = test(&merged).await.expect("redis ping");
        assert!(msg.contains("OK"), "{msg}");
    }
}
