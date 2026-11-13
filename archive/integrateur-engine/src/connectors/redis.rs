//! Connecteur Redis (T-066). Redis n'est pas tabulaire : on expose un jeu
//! d'opérations utiles mappées vers des lignes. Config (fusionnée avec la
//! connexion) : `{ "url"|"host"/"port"/"password"/"db", "operation": "get|set|
//! del|keys|hgetall|lrange|rpush|publish", "key", "pattern", "value",
//! "channel", "message", "start", "stop" }`.

use std::collections::HashMap;

use redis::AsyncCommands;
use serde_json::{json, Value};

use super::{resolve_connection, single};
use crate::nodes::{Batch, Outputs};

pub async fn redis(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let params = resolve_connection(config, connections)?;
    let url = redis_url(&params);
    let client = redis::Client::open(url).map_err(|e| anyhow::anyhow!("client Redis : {e}"))?;
    let mut con = client
        .get_multiplexed_async_connection()
        .await
        .map_err(|e| anyhow::anyhow!("connexion Redis : {e}"))?;

    let operation = params
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("get");
    let key = || params.get("key").and_then(Value::as_str);

    match operation {
        "get" => {
            let k = key().ok_or_else(|| anyhow::anyhow!("get : config.key requis"))?;
            let value: Option<String> = con.get(k).await.map_err(redis_err)?;
            Ok(single(vec![json!({ "key": k, "value": value.map(parse_maybe_json) })]))
        }
        "keys" => {
            let pattern = params.get("pattern").and_then(Value::as_str).unwrap_or("*");
            let found: Vec<String> = con.keys(pattern).await.map_err(redis_err)?;
            Ok(single(found.into_iter().map(|k| json!({ "key": k })).collect()))
        }
        "hgetall" => {
            let k = key().ok_or_else(|| anyhow::anyhow!("hgetall : config.key requis"))?;
            let map: HashMap<String, String> = con.hgetall(k).await.map_err(redis_err)?;
            let obj: serde_json::Map<String, Value> = map
                .into_iter()
                .map(|(f, v)| (f, parse_maybe_json(v)))
                .collect();
            Ok(single(vec![Value::Object(obj)]))
        }
        "lrange" => {
            let k = key().ok_or_else(|| anyhow::anyhow!("lrange : config.key requis"))?;
            let start = params.get("start").and_then(Value::as_i64).unwrap_or(0) as isize;
            let stop = params.get("stop").and_then(Value::as_i64).unwrap_or(-1) as isize;
            let items: Vec<String> = con.lrange(k, start, stop).await.map_err(redis_err)?;
            Ok(single(
                items.into_iter().map(|v| json!({ "value": parse_maybe_json(v) })).collect(),
            ))
        }
        "set" => {
            let k = key().ok_or_else(|| anyhow::anyhow!("set : config.key requis"))?;
            let value = string_value(&params, &rows)?;
            let _: () = con.set(k, value).await.map_err(redis_err)?;
            Ok(single(rows))
        }
        "del" => {
            let k = key().ok_or_else(|| anyhow::anyhow!("del : config.key requis"))?;
            let _: i64 = con.del(k).await.map_err(redis_err)?;
            Ok(single(rows))
        }
        "rpush" => {
            let k = key().ok_or_else(|| anyhow::anyhow!("rpush : config.key requis"))?;
            for row in &rows {
                let v = row.get("value").cloned().unwrap_or_else(|| row.clone());
                let s = if let Value::String(s) = &v { s.clone() } else { v.to_string() };
                let _: i64 = con.rpush(k, s).await.map_err(redis_err)?;
            }
            Ok(single(rows))
        }
        "publish" => {
            let channel = params
                .get("channel")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("publish : config.channel requis"))?;
            let message = params
                .get("message")
                .and_then(Value::as_str)
                .map(String::from)
                .unwrap_or_else(|| string_value(&params, &rows).unwrap_or_default());
            let _: i64 = con.publish(channel, message).await.map_err(redis_err)?;
            Ok(single(rows))
        }
        other => anyhow::bail!(
            "connector/redis : operation « {other} » (get, set, del, keys, hgetall, lrange, rpush, publish)"
        ),
    }
}

fn redis_err(e: redis::RedisError) -> anyhow::Error {
    anyhow::anyhow!("Redis : {e}")
}

/// Valeur à écrire : `config.value`, sinon champ `value` de la 1re ligne.
fn string_value(params: &Value, rows: &Batch) -> anyhow::Result<String> {
    if let Some(v) = params.get("value") {
        return Ok(match v {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        });
    }
    if let Some(v) = rows.first().and_then(|r| r.get("value")) {
        return Ok(match v {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        });
    }
    anyhow::bail!("config.value requis (ou champ `value` dans l'entrée)")
}

/// Tente de parser une valeur stockée comme JSON, sinon la garde en chaîne.
fn parse_maybe_json(raw: String) -> Value {
    serde_json::from_str(&raw).unwrap_or(Value::String(raw))
}

pub(crate) fn redis_url(params: &Value) -> String {
    if let Some(url) = params.get("url").and_then(Value::as_str) {
        return url.to_string();
    }
    let host = params
        .get("host")
        .and_then(Value::as_str)
        .unwrap_or("localhost");
    let port = params.get("port").and_then(Value::as_u64).unwrap_or(6379);
    let db = params.get("db").and_then(Value::as_u64).unwrap_or(0);
    match params.get("password").and_then(Value::as_str) {
        Some(pw) if !pw.is_empty() => format!("redis://:{pw}@{host}:{port}/{db}"),
        _ => format!("redis://{host}:{port}/{db}"),
    }
}
