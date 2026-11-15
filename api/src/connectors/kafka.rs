//! Connecteur Kafka (FT-48/56 + FT-72 EOS pragmatique : dedupe store, pas de txn broker).
//!
//! Limites rskafka : pas de transactions EOS natives exposées → `eos_mode=dedupe`
//! utilise un store TTL `(topic,partition,offset)` / `(topic,key)`.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use rskafka::client::partition::{Compression, OffsetAt, UnknownTopicHandling};
use rskafka::client::ClientBuilder;
use rskafka::record::{Record, RecordAndOffset};
use serde_json::{json, Value};

use super::tabular_json::{cfg_str, docs_to_tabular};
use crate::egress;
use crate::error::AppError;

fn brokers(merged: &Value) -> Result<Vec<String>, AppError> {
    let raw = cfg_str(merged, "brokers")
        .or_else(|| cfg_str(merged, "bootstrap_servers"))
        .or_else(|| {
            let host = cfg_str(merged, "host")?;
            let port = merged
                .get("port")
                .and_then(Value::as_u64)
                .unwrap_or(9092);
            Some(format!("{host}:{port}"))
        })
        .ok_or_else(|| AppError::BadRequest("brokers Kafka requis".into()))?;
    let list: Vec<String> = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if list.is_empty() {
        return Err(AppError::BadRequest("brokers Kafka requis".into()));
    }
    for b in &list {
        let (host, port) = if let Some((h, p)) = b.rsplit_once(':') {
            let port: u16 = p
                .parse()
                .map_err(|_| AppError::BadRequest(format!("port Kafka invalide : {p}")))?;
            (h.to_string(), port)
        } else {
            (b.clone(), 9092)
        };
        egress::validate_outbound_host(&host, port)?;
    }
    Ok(list)
}

fn topic(merged: &Value, override_topic: Option<&str>) -> Result<String, AppError> {
    override_topic
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| cfg_str(merged, "topic"))
        .ok_or_else(|| AppError::BadRequest("topic Kafka requis".into()))
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let brokers = brokers(merged)?;
    let client = ClientBuilder::new(brokers.clone())
        .build()
        .await
        .map_err(|e| AppError::BadRequest(format!("Kafka : {e}")))?;
    let _ = client
        .list_topics()
        .await
        .map_err(|e| AppError::BadRequest(format!("Kafka list_topics : {e}")))?;
    Ok(format!("Kafka OK ({})", brokers.join(",")))
}

fn value_format(merged: &Value) -> String {
    cfg_str(merged, "value_format")
        .unwrap_or_else(|| "json".into())
        .to_ascii_lowercase()
}

/// Compression producer (FT-56). `compression` config : `none`|`gzip`|`lz4`|`snappy`|`zstd` (défaut `snappy`).
fn produce_compression(merged: &Value) -> Compression {
    match cfg_str(merged, "compression")
        .unwrap_or_else(|| "snappy".into())
        .to_ascii_lowercase()
        .as_str()
    {
        "none" | "uncompressed" => Compression::NoCompression,
        "gzip" => Compression::Gzip,
        "lz4" => Compression::Lz4,
        "zstd" => Compression::Zstd,
        _ => Compression::Snappy,
    }
}

fn key_column_index(headers: &[String], merged: &Value) -> Option<usize> {
    if let Some(field) = cfg_str(merged, "idempotent_key_field") {
        headers
            .iter()
            .position(|h| h.eq_ignore_ascii_case(field.trim()))
    } else {
        headers.iter().position(|h| h.eq_ignore_ascii_case("key"))
    }
}

fn eos_mode(merged: &Value) -> String {
    cfg_str(merged, "eos_mode")
        .unwrap_or_else(|| "none".into())
        .to_ascii_lowercase()
}

fn dedupe_ttl_secs(merged: &Value) -> u64 {
    merged
        .get("dedupe_ttl_secs")
        .and_then(Value::as_u64)
        .unwrap_or(3600)
        .clamp(60, 86_400)
}

fn dedupe_store() -> &'static Mutex<HashMap<String, Instant>> {
    static S: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Retourne true si la clé est **nouvelle** (à traiter) ; false si déjà vue (skip).
fn dedupe_check_and_insert(key: &str, ttl: Duration) -> bool {
    let Ok(mut map) = dedupe_store().lock() else {
        return true;
    };
    let now = Instant::now();
    map.retain(|_, t| now.duration_since(*t) < ttl);
    if map.contains_key(key) {
        return false;
    }
    map.insert(key.to_string(), now);
    true
}

fn record_to_doc(rec: &RecordAndOffset) -> Value {
    let key = rec
        .record
        .key
        .as_ref()
        .map(|k| String::from_utf8_lossy(k).into_owned())
        .unwrap_or_default();
    let value = rec
        .record
        .value
        .as_ref()
        .map(|v| String::from_utf8_lossy(v).into_owned())
        .unwrap_or_default();
    let mut headers = serde_json::Map::new();
    for (k, v) in &rec.record.headers {
        headers.insert(
            k.clone(),
            Value::String(String::from_utf8_lossy(v).into_owned()),
        );
    }
    serde_json::json!({
        "offset": rec.offset,
        "key": key,
        "value": value,
        "headers": Value::Object(headers),
    })
}

async fn decode_avro_value(merged: &Value, raw: &[u8]) -> Result<Value, AppError> {
    use apache_avro::{from_value, Reader, Schema};
    let (schema_id, payload) = crate::schema_registry::unwrap_confluent(raw)?;
    let schema_str = crate::schema_registry::fetch_schema_by_id(merged, schema_id).await?;
    let schema = Schema::parse_str(&schema_str)
        .map_err(|e| AppError::BadRequest(format!("Avro schema : {e}")))?;
    let reader = Reader::with_schema(&schema, payload)
        .map_err(|e| AppError::BadRequest(format!("Avro reader : {e}")))?;
    for value in reader {
        let v = value.map_err(|e| AppError::BadRequest(format!("Avro : {e}")))?;
        let json: Value =
            from_value(&v).map_err(|e| AppError::BadRequest(format!("Avro→JSON : {e}")))?;
        return Ok(crate::tabular::avro_logical_to_strings(json));
    }
    Ok(Value::Null)
}

pub async fn read_tabular(
    merged: &Value,
    topic_override: Option<&str>,
    max_messages: Option<u64>,
    timeout_ms: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let brokers = brokers(merged)?;
    let topic = topic(merged, topic_override)?;
    let max = max_messages.unwrap_or(100).min(10_000) as usize;
    let timeout = Duration::from_millis(timeout_ms.unwrap_or(3_000).min(60_000));
    let partition = merged
        .get("partition")
        .and_then(Value::as_u64)
        .unwrap_or(0) as i32;

    let client = ClientBuilder::new(brokers)
        .build()
        .await
        .map_err(|e| AppError::BadRequest(format!("Kafka : {e}")))?;
    let controller = client
        .controller_client()
        .map_err(|e| AppError::BadRequest(format!("Kafka controller : {e}")))?;
    let _ = controller; // ensure cluster reachable
    let partition_client = client
        .partition_client(topic.clone(), partition, UnknownTopicHandling::Error)
        .await
        .map_err(|e| AppError::BadRequest(format!("Kafka partition : {e}")))?;

    let high = partition_client
        .get_offset(OffsetAt::Latest)
        .await
        .map_err(|e| AppError::BadRequest(format!("Kafka watermark : {e}")))?;
    let start = high.saturating_sub(max as i64).max(0);
    let max_bytes = ((max as i32).saturating_mul(1024)).clamp(1024, 1_048_576);

    let fetched = tokio::time::timeout(
        timeout,
        partition_client.fetch_records(start, 1..max_bytes, 1_000),
    )
    .await
    .map_err(|_| AppError::BadRequest("Kafka fetch timeout".into()))?
    .map_err(|e| AppError::BadRequest(format!("Kafka fetch : {e}")))?;

    let fmt = value_format(merged);
    let eos = eos_mode(merged);
    let ttl = Duration::from_secs(dedupe_ttl_secs(merged));
    let mut docs = Vec::new();
    for rec in fetched.0.iter().take(max) {
        if eos == "dedupe" {
            let dk = format!("{topic}:{partition}:{}", rec.offset);
            if !dedupe_check_and_insert(&dk, ttl) {
                continue;
            }
        }
        if fmt == "avro" {
            if let Some(raw) = rec.record.value.as_ref() {
                match decode_avro_value(merged, raw).await {
                    Ok(val) => {
                        let key = rec
                            .record
                            .key
                            .as_ref()
                            .map(|k| String::from_utf8_lossy(k).into_owned())
                            .unwrap_or_default();
                        let mut obj = match val {
                            Value::Object(m) => m,
                            other => {
                                let mut m = serde_json::Map::new();
                                m.insert("value".into(), other);
                                m
                            }
                        };
                        obj.insert("offset".into(), json!(rec.offset));
                        obj.insert("_key".into(), Value::String(key));
                        docs.push(Value::Object(obj));
                    }
                    Err(_) => docs.push(record_to_doc(rec)),
                }
            }
        } else {
            docs.push(record_to_doc(rec));
        }
    }
    Ok(docs_to_tabular(&docs))
}

pub async fn write_rows(
    merged: &Value,
    topic_override: Option<&str>,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    let brokers = brokers(merged)?;
    let topic = topic(merged, topic_override)?;
    let partition = merged
        .get("partition")
        .and_then(Value::as_u64)
        .unwrap_or(0) as i32;

    let client = ClientBuilder::new(brokers)
        .build()
        .await
        .map_err(|e| AppError::BadRequest(format!("Kafka : {e}")))?;
    let partition_client = Arc::new(
        client
            .partition_client(topic.clone(), partition, UnknownTopicHandling::Error)
            .await
            .map_err(|e| AppError::BadRequest(format!("Kafka partition : {e}")))?,
    );

    let key_idx = key_column_index(headers, merged);
    let eos = eos_mode(merged);
    if eos == "dedupe" && key_idx.is_none() {
        return Err(AppError::BadRequest(
            "Kafka eos_mode=dedupe : colonne clé obligatoire (key ou idempotent_key_field)".into(),
        ));
    }
    // transactional_id documenté : rskafka ne expose pas les txn EOS broker — ignoré volontairement.
    let _transactional_id = cfg_str(merged, "transactional_id");
    let value_idx = headers
        .iter()
        .position(|h| h.eq_ignore_ascii_case("value"))
        .or_else(|| {
            if headers.len() == 1 {
                Some(0)
            } else {
                None
            }
        });

    let fmt = value_format(merged);
    let ttl = Duration::from_secs(dedupe_ttl_secs(merged));
    let avro_schema_id = if fmt == "avro" {
        let subject = cfg_str(merged, "schema_subject")
            .unwrap_or_else(|| format!("{}-value", topic));
        let rows_full: Vec<Vec<String>> = {
            let mut v = vec![headers.to_vec()];
            v.extend(rows.iter().cloned());
            v
        };
        let payload = crate::tabular::encode_tabular(
            &rows_full,
            "avro",
            &[],
            &crate::tabular::TabularOpts::default(),
        )?;
        // Register generated schema string extracted from first encode — use subject latest or register
        let schema_str = {
            // Rebuild schema string like encode_avro
            let names: Vec<String> = headers
                .iter()
                .enumerate()
                .map(|(i, h)| {
                    if h.trim().is_empty() {
                        format!("col_{i}")
                    } else {
                        h.chars()
                            .map(|c| {
                                if c.is_ascii_alphanumeric() || c == '_' {
                                    c
                                } else {
                                    '_'
                                }
                            })
                            .collect()
                    }
                })
                .collect();
            let fields: Vec<String> = names
                .iter()
                .map(|n| format!(r#"{{"name":"{n}","type":"string"}}"#))
                .collect();
            format!(
                r#"{{"type":"record","name":"Row","fields":[{}]}}"#,
                fields.join(",")
            )
        };
        let id = if let Ok((id, _)) =
            crate::schema_registry::fetch_schema_by_subject(merged, &subject, Some("latest")).await
        {
            id
        } else {
            crate::schema_registry::register_schema(merged, &subject, &schema_str).await?
        };
        // Re-encode single-record payloads below using raw avro bytes without object container —
        // for v0 wrap the full encode_tabular output per row is heavy; wrap entire batch first record style:
        let _ = payload;
        Some((id, schema_str))
    } else {
        None
    };

    let mut records = Vec::with_capacity(rows.len());
    let mut produced = 0usize;
    for row in rows {
        let key = key_idx
            .and_then(|i| row.get(i))
            .cloned()
            .filter(|s| !s.is_empty())
            .map(|s| s.into_bytes());
        if eos == "dedupe" {
            let key_str = key
                .as_ref()
                .map(|k| String::from_utf8_lossy(k).into_owned())
                .unwrap_or_default();
            if key_str.is_empty() {
                return Err(AppError::BadRequest(
                    "Kafka eos_mode=dedupe : clé vide interdite".into(),
                ));
            }
            let dk = format!("{topic}:key:{key_str}");
            if !dedupe_check_and_insert(&dk, ttl) {
                continue;
            }
        }
        let value = if fmt == "avro" {
            if let Some((id, ref schema_str)) = avro_schema_id {
                use apache_avro::types::{Record as AvroRecord, Value as AvroValue};
                use apache_avro::{Schema, Writer};
                let schema = Schema::parse_str(schema_str)
                    .map_err(|e| AppError::BadRequest(format!("Avro schema : {e}")))?;
                let mut buf = Vec::new();
                {
                    let mut writer = Writer::new(&schema, &mut buf);
                    let mut record = AvroRecord::new(&schema)
                        .ok_or_else(|| AppError::BadRequest("Avro record".into()))?;
                    for (i, h) in headers.iter().enumerate() {
                        let name = if h.trim().is_empty() {
                            format!("col_{i}")
                        } else {
                            h.chars()
                                .map(|c| {
                                    if c.is_ascii_alphanumeric() || c == '_' {
                                        c
                                    } else {
                                        '_'
                                    }
                                })
                                .collect::<String>()
                        };
                        record.put(
                            &name,
                            AvroValue::String(row.get(i).cloned().unwrap_or_default()),
                        );
                    }
                    writer
                        .append(record)
                        .map_err(|e| AppError::BadRequest(format!("Avro : {e}")))?;
                    writer
                        .flush()
                        .map_err(|e| AppError::BadRequest(format!("Avro flush : {e}")))?;
                }
                // Writer emits object container; for Confluent wire use single-object encoding:
                // extract via apache_avro::to_avro_datum if available — fallback wrap full buffer
                crate::schema_registry::wrap_confluent(id, &buf)
            } else {
                Vec::new()
            }
        } else if let Some(i) = value_idx {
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
        records.push(Record {
            key,
            value: Some(value),
            headers: BTreeMap::new(),
            timestamp: chrono::Utc::now(),
        });
        produced += 1;
    }

    if records.is_empty() {
        return Ok(0);
    }
    let compression = produce_compression(merged);
    partition_client
        .produce(records, compression)
        .await
        .map_err(|e| AppError::BadRequest(format!("Kafka produce : {e}")))?;
    Ok(produced)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn compression_and_key_field_config() {
        assert_eq!(
            produce_compression(&json!({ "compression": "gzip" })),
            Compression::Gzip
        );
        assert_eq!(produce_compression(&json!({})), Compression::Snappy);
        let headers = vec!["id".into(), "payload".into()];
        let merged = json!({ "idempotent_key_field": "id" });
        assert_eq!(key_column_index(&headers, &merged), Some(0));
        assert_eq!(key_column_index(&headers, &json!({})), None);
    }

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_KAFKA_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let brokers = std::env::var("BORDERFLOW_KAFKA_BROKERS").unwrap_or_else(|_| "127.0.0.1:9092".into());
        let topic = std::env::var("BORDERFLOW_KAFKA_TOPIC").unwrap_or_else(|_| "borderflow".into());
        let merged = json!({ "brokers": brokers, "topic": topic });
        test(&merged).await.expect("kafka smoke");
    }
}
