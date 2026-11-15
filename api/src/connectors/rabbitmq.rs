//! Connecteur RabbitMQ (FT-48 v0, FT-56 confirms + persistance) — consume N / publish via lapin.

use lapin::options::{
    BasicAckOptions, BasicConsumeOptions, BasicPublishOptions, ConfirmSelectOptions,
    QueueDeclareOptions,
};
use lapin::types::FieldTable;
use lapin::{BasicProperties, Connection, ConnectionProperties};
use futures_util::StreamExt;
use serde_json::{json, Value};

use super::tabular_json::{cfg_port, cfg_str, docs_to_tabular};
use crate::egress;
use crate::error::AppError;

fn amqp_url(merged: &Value) -> Result<String, AppError> {
    if let Some(url) = cfg_str(merged, "url").or_else(|| cfg_str(merged, "amqp_url")) {
        egress::validate_outbound_url(&url)?;
        return Ok(url);
    }
    let host = cfg_str(merged, "host").ok_or_else(|| AppError::BadRequest("host RabbitMQ requis".into()))?;
    let port = cfg_port(merged, 5672);
    egress::validate_outbound_host(&host, port)?;
    let user = cfg_str(merged, "user").unwrap_or_else(|| "guest".into());
    let password = merged
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("guest");
    let vhost = cfg_str(merged, "vhost").unwrap_or_else(|| "/".into());
    let vhost_enc = urlencoding_simple(&vhost);
    Ok(format!(
        "amqp://{user}:{password}@{host}:{port}/{vhost_enc}"
    ))
}

fn urlencoding_simple(s: &str) -> String {
    if s == "/" {
        return "%2F".into();
    }
    s.replace('/', "%2F")
}

fn durable_flag(merged: &Value) -> bool {
    merged
        .get("durable")
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

fn persistent_properties() -> BasicProperties {
    BasicProperties::default().with_delivery_mode(2)
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let url = amqp_url(merged)?;
    let conn = Connection::connect(&url, ConnectionProperties::default())
        .await
        .map_err(|e| AppError::BadRequest(format!("RabbitMQ : {e}")))?;
    let _ = conn
        .create_channel()
        .await
        .map_err(|e| AppError::BadRequest(format!("RabbitMQ channel : {e}")))?;
    Ok("RabbitMQ OK".into())
}

pub async fn read_tabular(
    merged: &Value,
    queue_override: Option<&str>,
    max_messages: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let url = amqp_url(merged)?;
    let queue = queue_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| cfg_str(merged, "queue"))
        .ok_or_else(|| AppError::BadRequest("queue RabbitMQ requise".into()))?;
    let max = max_messages.unwrap_or(50).min(1_000) as usize;

    let conn = Connection::connect(&url, ConnectionProperties::default())
        .await
        .map_err(|e| AppError::BadRequest(format!("RabbitMQ : {e}")))?;
    let channel = conn
        .create_channel()
        .await
        .map_err(|e| AppError::BadRequest(format!("RabbitMQ channel : {e}")))?;
    let durable = durable_flag(merged);
    channel
        .queue_declare(
            &queue,
            QueueDeclareOptions {
                durable,
                ..QueueDeclareOptions::default()
            },
            FieldTable::default(),
        )
        .await
        .map_err(|e| AppError::BadRequest(format!("RabbitMQ declare : {e}")))?;

    let mut consumer = channel
        .basic_consume(
            &queue,
            "borderflow",
            BasicConsumeOptions {
                no_ack: false,
                ..BasicConsumeOptions::default()
            },
            FieldTable::default(),
        )
        .await
        .map_err(|e| AppError::BadRequest(format!("RabbitMQ consume : {e}")))?;

    let mut docs = Vec::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while docs.len() < max {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        match tokio::time::timeout(remaining, consumer.next()).await {
            Ok(Some(Ok(delivery))) => {
                let body = String::from_utf8_lossy(&delivery.data).into_owned();
                docs.push(json!({
                    "routing_key": delivery.routing_key.as_str(),
                    "body": body,
                }));
                delivery
                    .ack(BasicAckOptions::default())
                    .await
                    .map_err(|e| AppError::BadRequest(format!("RabbitMQ ack : {e}")))?;
            }
            Ok(Some(Err(e))) => {
                return Err(AppError::BadRequest(format!("RabbitMQ delivery : {e}")));
            }
            Ok(None) | Err(_) => break,
        }
    }
    Ok(docs_to_tabular(&docs))
}

pub async fn write_rows(
    merged: &Value,
    queue_or_rk: Option<&str>,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    let url = amqp_url(merged)?;
    let exchange = cfg_str(merged, "exchange").unwrap_or_default();
    let routing_key = queue_or_rk
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| cfg_str(merged, "routing_key"))
        .or_else(|| cfg_str(merged, "queue"))
        .unwrap_or_default();

    let conn = Connection::connect(&url, ConnectionProperties::default())
        .await
        .map_err(|e| AppError::BadRequest(format!("RabbitMQ : {e}")))?;
    let channel = conn
        .create_channel()
        .await
        .map_err(|e| AppError::BadRequest(format!("RabbitMQ channel : {e}")))?;
    channel
        .confirm_select(ConfirmSelectOptions::default())
        .await
        .map_err(|e| AppError::BadRequest(format!("RabbitMQ confirm_select : {e}")))?;

    let durable = durable_flag(merged);
    if exchange.is_empty() && !routing_key.is_empty() {
        channel
            .queue_declare(
                &routing_key,
                QueueDeclareOptions {
                    durable,
                    ..QueueDeclareOptions::default()
                },
                FieldTable::default(),
            )
            .await
            .map_err(|e| AppError::BadRequest(format!("RabbitMQ declare : {e}")))?;
    }

    let body_idx = headers
        .iter()
        .position(|h| h.eq_ignore_ascii_case("body") || h.eq_ignore_ascii_case("value"));

    let mut n = 0usize;
    for row in rows {
        let payload = if let Some(i) = body_idx {
            row.get(i).cloned().unwrap_or_default().into_bytes()
        } else {
            let mut obj = serde_json::Map::new();
            for (i, h) in headers.iter().enumerate() {
                obj.insert(
                    h.clone(),
                    Value::String(row.get(i).cloned().unwrap_or_default()),
                );
            }
            serde_json::to_vec(&Value::Object(obj)).unwrap_or_default()
        };
        channel
            .basic_publish(
                &exchange,
                &routing_key,
                BasicPublishOptions::default(),
                &payload,
                persistent_properties(),
            )
            .await
            .map_err(|e| AppError::BadRequest(format!("RabbitMQ publish : {e}")))?
            .await
            .map_err(|e| AppError::BadRequest(format!("RabbitMQ confirm : {e}")))?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_RABBITMQ_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let host = std::env::var("BORDERFLOW_RABBITMQ_HOST").unwrap_or_else(|_| "127.0.0.1".into());
        let merged = json!({ "host": host, "port": 5672 });
        test(&merged).await.expect("rabbitmq smoke");
    }
}
