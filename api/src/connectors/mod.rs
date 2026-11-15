//! Connecteurs FTP / SFTP / fichier / SQL / NoSQL — tranche moteur minimale dans l’API.

pub mod athena;
pub mod azure_blob;
pub mod azure_sql;
pub mod bigquery;
pub mod cassandra;
pub mod databricks;
pub mod dynamodb;
pub mod duckdb_conn;
pub mod elasticsearch;
pub mod file;
pub mod gcs;
pub mod gremlin;
pub mod graphql_conn;
pub mod hubspot;
pub mod imap_mail;
pub mod lakehouse;
pub mod http;
pub mod kafka;
pub mod mongodb;
pub mod mysql;
pub mod neo4j;
pub mod opensearch;
pub mod oracle_conn;
pub mod postgres;
pub mod rabbitmq;
pub mod redis_conn;
pub mod redshift;
pub mod s3;
pub mod salesforce;
pub mod slack;
pub mod smtp_mail;
pub mod snowflake;
pub mod sqlserver;
pub mod sqlite;
pub mod tabular_json;
mod ftp;
mod sftp;

use serde_json::{json, Value};

use crate::error::AppError;

#[derive(Debug)]
pub struct TestResult {
    pub ok: bool,
    pub message: String,
    pub duration_ms: u64,
}

#[derive(Debug)]
pub struct ReadResult {
    pub ok: bool,
    pub message: String,
    pub bytes: Vec<u8>,
    pub preview: Value,
}

pub async fn test_connection(connector_type: &str, merged: &Value) -> TestResult {
    let started = std::time::Instant::now();
    let result = match connector_type {
        "sftp" => sftp::test(merged).await,
        "ftp" => ftp::test(merged).await,
        "file" => file::test(merged).await,
        "s3" => s3::test(merged).await,
        "gcs" => gcs::test(merged).await,
        "azure_blob" => azure_blob::test(merged).await,
        "postgresql" => postgres::test(merged).await,
        "mysql" => mysql::test(merged).await,
        "sqlite" => sqlite::test(merged).await,
        "sqlserver" | "azure_sql" => {
            if connector_type == "azure_sql" {
                azure_sql::test(merged).await
            } else {
                sqlserver::test(merged).await
            }
        }
        "duckdb" => duckdb_conn::test(merged).await,
        "mongodb" => mongodb::test(merged).await,
        "redis" => redis_conn::test(merged).await,
        "elasticsearch" => elasticsearch::test(merged).await,
        "opensearch" => opensearch::test(merged).await,
        "http" => http::test(merged).await,
        "graphql" => graphql_conn::test(merged).await,
        "oracle" => oracle_conn::test(merged).await,
        "snowflake" => snowflake::test(merged).await,
        "bigquery" => bigquery::test(merged).await,
        "kafka" => kafka::test(merged).await,
        "rabbitmq" => rabbitmq::test(merged).await,
        "cassandra" => cassandra::test(merged).await,
        "neo4j" => neo4j::test(merged).await,
        "dynamodb" => dynamodb::test(merged).await,
        "gremlin" => gremlin::test(merged).await,
        "redshift" => redshift::test(merged).await,
        "databricks" => databricks::test(merged).await,
        "athena" => athena::test(merged).await,
        "salesforce" => salesforce::test(merged).await,
        "hubspot" => hubspot::test(merged).await,
        "slack" => slack::test(merged).await,
        "imap" => imap_mail::test(merged).await,
        "smtp" => smtp_mail::test(merged).await,
        other => Err(AppError::BadRequest(format!(
            "type de connecteur non supporté : {other}"
        ))),
    };
    let duration_ms = started.elapsed().as_millis() as u64;
    match result {
        Ok(message) => TestResult {
            ok: true,
            message,
            duration_ms,
        },
        Err(e) => TestResult {
            ok: false,
            message: e.to_string(),
            duration_ms,
        },
    }
}

pub async fn list_dir(
    connector_type: &str,
    merged: &Value,
    path: &str,
) -> Result<Vec<file::DirEntry>, AppError> {
    match connector_type {
        "sftp" => sftp::list(merged, path).await,
        "ftp" => ftp::list(merged, path).await,
        "file" => file::list(merged, path).await,
        "s3" => s3::list(merged, path).await,
        "gcs" => gcs::list(merged, path).await,
        "azure_blob" => azure_blob::list(merged, path).await,
        other => Err(AppError::BadRequest(format!(
            "type de connecteur non supporté : {other}"
        ))),
    }
}

pub async fn read_bytes(
    connector_type: &str,
    merged: &Value,
    path: &str,
) -> Result<Vec<u8>, AppError> {
    match connector_type {
        "sftp" => sftp::read(merged, path).await,
        "ftp" => ftp::read(merged, path).await,
        "file" => file::read(merged, path).await,
        "s3" => s3::read(merged, path).await,
        "gcs" => gcs::read(merged, path).await,
        "azure_blob" => azure_blob::read(merged, path).await,
        other => Err(AppError::BadRequest(format!(
            "type de connecteur non supporté : {other}"
        ))),
    }
}

pub async fn read_file(
    connector_type: &str,
    merged: &Value,
    path: &str,
    format: &str,
    opts: &crate::tabular::TabularOpts,
) -> Result<ReadResult, AppError> {
    let bytes = read_bytes(connector_type, merged, path).await?;
    let preview = crate::tabular::preview_tabular(&bytes, format, opts);
    Ok(ReadResult {
        ok: true,
        message: format!("{} octet(s) lus", bytes.len()),
        bytes,
        preview,
    })
}

pub async fn write_file(
    connector_type: &str,
    merged: &Value,
    path: &str,
    bytes: &[u8],
) -> Result<(), AppError> {
    match connector_type {
        "sftp" => sftp::write(merged, path, bytes).await,
        "ftp" => ftp::write(merged, path, bytes).await,
        "file" => file::write(merged, path, bytes).await,
        "s3" => s3::write(merged, path, bytes).await,
        "gcs" => gcs::write(merged, path, bytes).await,
        "azure_blob" => azure_blob::write(merged, path, bytes).await,
        other => Err(AppError::BadRequest(format!(
            "type de connecteur non supporté : {other}"
        ))),
    }
}

pub fn merge_config_credentials(config: &Value, credentials: &Value) -> Value {
    let mut merged = config.clone();
    if let Some(obj) = merged.as_object_mut() {
        if let Some(creds) = credentials.as_object() {
            for (k, v) in creds {
                obj.insert(k.clone(), v.clone());
            }
        }
    } else {
        merged = json!({}).as_object().cloned().map(Value::Object).unwrap_or(merged);
        if let Some(obj) = merged.as_object_mut() {
            if let Some(cfg) = config.as_object() {
                for (k, v) in cfg {
                    obj.insert(k.clone(), v.clone());
                }
            }
            if let Some(creds) = credentials.as_object() {
                for (k, v) in creds {
                    obj.insert(k.clone(), v.clone());
                }
            }
        }
    }
    merged
}
