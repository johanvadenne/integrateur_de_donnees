//! Connexions d'environnement (FT-03) — FTP/SFTP/fichier local, secrets chiffrés.

use actix_web::{web, HttpResponse};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::access::{require_read, require_write, resource_access};
use crate::auth::AuthUser;
use crate::boot_secrets;
use crate::connectors;
use crate::crypto;
use crate::error::AppError;
use crate::orgs::{is_admin, require_member};
use crate::state::{AppState, ResourceKind};

#[derive(Serialize, sqlx::FromRow)]
pub struct ConnectionDto {
    pub id: Uuid,
    pub environment_id: Uuid,
    pub name: String,
    pub connector_type: String,
    pub config: Value,
    pub has_credentials: bool,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub last_tested_at: Option<DateTime<Utc>>,
    pub last_test_ok: Option<bool>,
}

#[derive(Deserialize)]
pub struct CreateConnection {
    pub name: String,
    pub connector_type: String,
    #[serde(default)]
    pub config: Value,
    #[serde(default)]
    pub credentials: Value,
}

#[derive(Deserialize)]
pub struct UpdateConnection {
    pub name: Option<String>,
    pub config: Option<Value>,
    pub credentials: Option<Value>,
}

#[derive(Deserialize)]
pub struct ReadRequest {
    /// Fichier (file/ftp/sftp) — optionnel si lecture SQL.
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default)]
    pub sheet: Option<String>,
    #[serde(default)]
    pub xml_row_tag: Option<String>,
    #[serde(default)]
    pub fixed_widths: Option<Value>,
    #[serde(default)]
    pub html_table_index: Option<u64>,
    /// PostgreSQL : table ou query.
    #[serde(default)]
    pub table: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub limit: Option<u64>,
    /// MongoDB
    #[serde(default)]
    pub database: Option<String>,
    #[serde(default)]
    pub collection: Option<String>,
    #[serde(default)]
    pub filter: Option<String>,
    /// Redis
    #[serde(default)]
    pub operation: Option<String>,
    #[serde(default)]
    pub redis_operation: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub pattern: Option<String>,
    /// Elasticsearch
    #[serde(default)]
    pub index: Option<String>,
    /// HTTP / GraphQL
    #[serde(default)]
    pub items_path: Option<String>,
    pub pagination: Option<Value>,
    #[serde(default)]
    pub variables: Option<String>,
    /// Kafka / RabbitMQ
    #[serde(default)]
    pub topic: Option<String>,
    #[serde(default)]
    pub queue: Option<String>,
    #[serde(default)]
    pub max_messages: Option<u64>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    /// GraphQL source : `subscription` active le client WebSocket (FT-55).
    #[serde(default)]
    pub mode: Option<String>,
}

#[derive(Deserialize)]
pub struct SheetsRequest {
    pub path: String,
}

fn default_format() -> String {
    "csv".into()
}

fn non_empty(value: &str, label: &str) -> Result<String, AppError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest(format!("{label} requis")));
    }
    Ok(trimmed.to_string())
}

fn validate_type(value: &str) -> Result<&str, AppError> {
    match value {
        "ftp" | "sftp" | "file" | "s3" | "gcs" | "postgresql" | "mysql" | "sqlite"
        | "sqlserver" | "duckdb" | "oracle" | "snowflake" | "bigquery" | "mongodb" | "redis"
        | "elasticsearch" | "opensearch" | "http" | "graphql" | "kafka" | "rabbitmq"
        | "cassandra" | "neo4j" | "dynamodb" | "gremlin" | "redshift" | "databricks"
        | "athena" | "salesforce" | "hubspot" | "slack" | "azure_blob" | "azure_sql"
        | "imap" | "smtp" => Ok(value),
        _ => Err(AppError::BadRequest(
            "type de connecteur invalide".into(),
        )),
    }
}

fn sanitize_config(connector_type: &str, config: &Value) -> Result<Value, AppError> {
    let obj = config.as_object().cloned().unwrap_or_default();

    if connector_type == "file" {
        let root_path = obj
            .get("root_path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("chemin racine requis".into()))?;
        return Ok(json!({ "root_path": root_path }));
    }

    if connector_type == "sqlite" || connector_type == "duckdb" {
        let label = if connector_type == "duckdb" {
            "DuckDB"
        } else {
            "SQLite"
        };
        let path = obj
            .get("path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest(format!("chemin {label} requis")))?;
        if !std::path::Path::new(path).is_absolute() {
            return Err(AppError::BadRequest(format!(
                "chemin {label} : chemin absolu requis"
            )));
        }
        return Ok(json!({ "path": path }));
    }

    if connector_type == "s3" {
        let bucket = obj
            .get("bucket")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("bucket requis".into()))?;
        let region = obj
            .get("region")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("us-east-1");
        let mut out = json!({
            "bucket": bucket,
            "region": region,
        });
        if let Some(map) = out.as_object_mut() {
            if let Some(ep) = obj
                .get("endpoint")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                crate::egress::validate_outbound_url(ep)?;
                map.insert("endpoint".into(), json!(ep));
            }
            if obj
                .get("force_path_style")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                map.insert("force_path_style".into(), json!(true));
            }
        }
        return Ok(out);
    }

    if connector_type == "azure_blob" {
        let account = obj
            .get("account")
            .or_else(|| obj.get("account_name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("account Azure Blob requis".into()))?;
        let container = obj
            .get("container")
            .or_else(|| obj.get("bucket"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("container Azure Blob requis".into()))?;
        let mut out = json!({ "account": account, "container": container });
        if let Some(map) = out.as_object_mut() {
            if let Some(ep) = obj
                .get("endpoint")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                crate::egress::validate_outbound_url(ep)?;
                map.insert("endpoint".into(), json!(ep));
            }
        }
        return Ok(out);
    }

    if connector_type == "gcs" {
        let bucket = obj
            .get("bucket")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("bucket GCS requis".into()))?;
        let mut out = json!({ "bucket": bucket });
        if let Some(map) = out.as_object_mut() {
            if let Some(p) = obj
                .get("project_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                map.insert("project_id".into(), json!(p));
            }
            if let Some(ep) = obj
                .get("endpoint")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                crate::egress::validate_outbound_url(ep)?;
                map.insert("endpoint".into(), json!(ep));
            }
        }
        return Ok(out);
    }

    if connector_type == "snowflake" {
        let mut out = json!({});
        if let Some(map) = out.as_object_mut() {
            if let Some(a) = obj.get("account").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                map.insert("account".into(), json!(a));
            }
            if let Some(h) = obj.get("host").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                map.insert("host".into(), json!(h));
            }
            for k in ["warehouse", "database", "schema"] {
                if let Some(v) = obj.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                    map.insert(k.into(), json!(v));
                }
            }
        }
        if out.get("account").is_none() && out.get("host").is_none() {
            return Err(AppError::BadRequest("account ou host Snowflake requis".into()));
        }
        return Ok(out);
    }

    if connector_type == "bigquery" {
        let project_id = obj
            .get("project_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("project_id BigQuery requis".into()))?;
        let mut out = json!({ "project_id": project_id });
        if let Some(map) = out.as_object_mut() {
            if let Some(d) = obj
                .get("dataset")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                map.insert("dataset".into(), json!(d));
            }
        }
        return Ok(out);
    }

    if connector_type == "http" {
        let base_url = obj
            .get("base_url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("base_url requise".into()))?;
        crate::egress::validate_outbound_url(base_url)?;
        let auth_raw = obj
            .get("auth")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("none");
        let auth = match auth_raw.to_ascii_lowercase().as_str() {
            "none" | "bearer" | "basic" | "api_key" | "oauth2_client_credentials"
            | "oauth2_authorization_code" => auth_raw.to_ascii_lowercase(),
            _ => {
                return Err(AppError::BadRequest(
                    "auth invalide (none, bearer, basic, api_key, oauth2_*)".into(),
                ));
            }
        };
        let test_path = obj
            .get("test_path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("/");
        let mut out = json!({
            "base_url": base_url.trim_end_matches('/'),
            "auth": auth,
            "test_path": test_path,
        });
        if let Some(map) = out.as_object_mut() {
            if auth == "api_key" {
                let header = obj
                    .get("api_key_header")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("X-Api-Key");
                map.insert("api_key_header".into(), json!(header));
            }
            if auth == "oauth2_client_credentials" || auth == "oauth2_authorization_code" {
                let token_url = obj
                    .get("token_url")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AppError::BadRequest("token_url OAuth2 requis".into()))?;
                crate::egress::validate_outbound_url(token_url)?;
                map.insert("token_url".into(), json!(token_url));
                let client_id = obj
                    .get("client_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AppError::BadRequest("client_id OAuth2 requis".into()))?;
                map.insert("client_id".into(), json!(client_id));
                if let Some(scope) = obj
                    .get("scope")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    map.insert("scope".into(), json!(scope));
                }
            }
            if auth == "oauth2_authorization_code" {
                let authorize_url = obj
                    .get("authorize_url")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AppError::BadRequest("authorize_url OAuth2 requis".into()))?;
                crate::egress::validate_outbound_url(authorize_url)?;
                map.insert("authorize_url".into(), json!(authorize_url));
                let redirect_uri = obj
                    .get("redirect_uri")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AppError::BadRequest("redirect_uri OAuth2 requis".into()))?;
                map.insert("redirect_uri".into(), json!(redirect_uri));
            }
        }
        return Ok(out);
    }

    if connector_type == "graphql" {
        let endpoint = obj
            .get("endpoint")
            .or_else(|| obj.get("base_url"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("endpoint GraphQL requis".into()))?;
        crate::egress::validate_outbound_url(endpoint)?;
        return Ok(json!({ "endpoint": endpoint.trim_end_matches('/') }));
    }

    if connector_type == "gremlin" {
        let endpoint = obj
            .get("endpoint")
            .or_else(|| obj.get("base_url"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("endpoint Gremlin requis".into()))?;
        crate::egress::validate_outbound_url(endpoint)?;
        return Ok(json!({ "endpoint": endpoint.trim_end_matches('/') }));
    }

    if connector_type == "databricks" {
        let host = obj
            .get("host")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("host Databricks requis".into()))?;
        let mut out = json!({ "host": host });
        if let Some(map) = out.as_object_mut() {
            if let Some(w) = obj
                .get("warehouse_id")
                .or_else(|| obj.get("http_path"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                map.insert("warehouse_id".into(), json!(w));
            }
        }
        return Ok(out);
    }

    if matches!(
        connector_type,
        "salesforce" | "hubspot" | "slack" | "athena" | "dynamodb"
    ) {
        let mut out = json!({});
        if let Some(map) = out.as_object_mut() {
            for key in [
                "instance_url",
                "base_url",
                "region",
                "table",
                "object",
                "channel",
                "database",
                "output_location",
                "s3_output",
                "endpoint",
            ] {
                if let Some(v) = obj
                    .get(key)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if key == "instance_url" || key == "base_url" || key == "endpoint" {
                        crate::egress::validate_outbound_url(v)?;
                    }
                    map.insert(key.into(), json!(v));
                }
            }
        }
        if connector_type == "salesforce"
            && out.get("instance_url").is_none()
            && out.get("base_url").is_none()
        {
            return Err(AppError::BadRequest(
                "instance_url Salesforce requis".into(),
            ));
        }
        return Ok(out);
    }

    if connector_type == "kafka" {
        let brokers = obj
            .get("brokers")
            .or_else(|| obj.get("bootstrap_servers"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let host = obj
            .get("host")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let mut out = if let Some(b) = brokers {
            json!({ "brokers": b })
        } else if let Some(h) = host {
            let port = obj.get("port").and_then(Value::as_u64).unwrap_or(9092);
            json!({ "brokers": format!("{h}:{port}"), "host": h, "port": port })
        } else {
            return Err(AppError::BadRequest("brokers Kafka requis".into()));
        };
        if let Some(map) = out.as_object_mut() {
            if let Some(t) = obj
                .get("topic")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                map.insert("topic".into(), json!(t));
            }
        }
        return Ok(out);
    }

    if connector_type == "rabbitmq" {
        if let Some(url) = obj
            .get("url")
            .or_else(|| obj.get("amqp_url"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            crate::egress::validate_outbound_url(url)?;
            let mut out = json!({ "url": url });
            if let Some(map) = out.as_object_mut() {
                if let Some(q) = obj
                    .get("queue")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    map.insert("queue".into(), json!(q));
                }
            }
            return Ok(out);
        }
        // fall through to host-based sanitize
    }

    let host = obj
        .get("host")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("host requis".into()))?;

    let default_port = match connector_type {
        "ftp" => 21,
        "postgresql" => 5432,
        "mysql" => 3306,
        "sqlserver" | "azure_sql" => 1433,
        "imap" => 993,
        "smtp" => 587,
        "oracle" => 1521,
        "mongodb" => 27017,
        "redis" => 6379,
        "elasticsearch" | "opensearch" => 9200,
        "kafka" => 9092,
        "rabbitmq" => 5672,
        "cassandra" => 9042,
        "neo4j" => 7687,
        "redshift" => 5439,
        _ => 22,
    };
    let port = obj
        .get("port")
        .and_then(Value::as_u64)
        .unwrap_or(default_port);

    let mut out = json!({
        "host": host,
        "port": port,
    });

    if let Some(map) = out.as_object_mut() {
        if connector_type == "postgresql"
            || connector_type == "mysql"
            || connector_type == "sqlserver"
            || connector_type == "azure_sql"
            || connector_type == "mongodb"
            || connector_type == "imap"
            || connector_type == "smtp"
        {
            let database = obj
                .get("database")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if connector_type == "postgresql"
                || connector_type == "mysql"
                || connector_type == "sqlserver"
            || connector_type == "azure_sql"
            {
                let database = database
                    .ok_or_else(|| AppError::BadRequest("database requise".into()))?;
                map.insert("database".into(), json!(database));
            } else if let Some(database) = database {
                map.insert("database".into(), json!(database));
            }
        }
        if connector_type == "oracle" {
            let service = obj
                .get("service_name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let sid = obj
                .get("sid")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            match (service, sid) {
                (Some(s), _) => {
                    map.insert("service_name".into(), json!(s));
                }
                (None, Some(s)) => {
                    map.insert("sid".into(), json!(s));
                }
                _ => {
                    return Err(AppError::BadRequest(
                        "service_name ou sid Oracle requis".into(),
                    ));
                }
            }
            let ssl_raw = obj
                .get("ssl")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("prefer");
            let ssl = match ssl_raw.to_ascii_lowercase().as_str() {
                "prefer" | "require" | "disable" => ssl_raw.to_ascii_lowercase(),
                _ => {
                    return Err(AppError::BadRequest(
                        "ssl invalide (prefer, require ou disable)".into(),
                    ));
                }
            };
            map.insert("ssl".into(), json!(ssl));
        }
        if connector_type == "redis" {
            let db = obj.get("db").and_then(Value::as_u64).unwrap_or(0);
            map.insert("db".into(), json!(db));
        }
        if connector_type == "rabbitmq" {
            let vhost = obj
                .get("vhost")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("/");
            map.insert("vhost".into(), json!(vhost));
            if let Some(q) = obj
                .get("queue")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                map.insert("queue".into(), json!(q));
            }
        }
        if connector_type == "cassandra" {
            if let Some(ks) = obj
                .get("keyspace")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                map.insert("keyspace".into(), json!(ks));
            }
            if let Some(t) = obj
                .get("table")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                map.insert("table".into(), json!(t));
            }
        }
        if connector_type == "postgresql"
            || connector_type == "mysql"
            || connector_type == "sqlserver"
            || connector_type == "azure_sql"
            || connector_type == "elasticsearch"
            || connector_type == "opensearch"
        {
            let ssl_raw = obj
                .get("ssl")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("prefer");
            let ssl = match ssl_raw.to_ascii_lowercase().as_str() {
                "prefer" | "require" | "disable" => ssl_raw.to_ascii_lowercase(),
                _ => {
                    return Err(AppError::BadRequest(
                        "ssl invalide (prefer, require ou disable)".into(),
                    ));
                }
            };
            map.insert("ssl".into(), json!(ssl));
        }
        if connector_type == "sftp" {
            if let Some(fp) = obj.get("host_fingerprint").and_then(Value::as_str) {
                if !fp.trim().is_empty() {
                    map.insert("host_fingerprint".into(), json!(fp.trim()));
                }
            }
            if obj
                .get("allow_insecure_host_key")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                map.insert("allow_insecure_host_key".into(), json!(true));
            }
        }
        if connector_type == "ftp"
            && obj
                .get("allow_plaintext")
                .and_then(Value::as_bool)
                .unwrap_or(false)
        {
            map.insert("allow_plaintext".into(), json!(true));
        }
    }
    Ok(out)
}

fn sanitize_credentials(connector_type: &str, credentials: &Value) -> Result<Option<Value>, AppError> {
    if connector_type == "file" || connector_type == "sqlite" || connector_type == "duckdb" {
        return Ok(None);
    }
    let obj = credentials.as_object().cloned().unwrap_or_default();
    let password = obj
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if connector_type == "gcs" || connector_type == "bigquery" {
        let mut out = serde_json::Map::new();
        if let Some(sa) = obj
            .get("service_account_json")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.insert("service_account_json".into(), json!(sa));
        }
        if let Some(tok) = obj
            .get("access_token")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.insert("access_token".into(), json!(tok));
        }
        if out.is_empty() {
            return Err(AppError::BadRequest(
                "service_account_json (ou access_token) requis".into(),
            ));
        }
        return Ok(Some(Value::Object(out)));
    }
    if connector_type == "azure_blob" {
        let account_key = obj
            .get("account_key")
            .or_else(|| obj.get("secret_key"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("account_key Azure Blob requis".into()))?;
        return Ok(Some(json!({ "account_key": account_key })));
    }
    if connector_type == "s3" {
        let access_key = obj
            .get("access_key")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("access_key requis".into()))?;
        let secret_key = obj
            .get("secret_key")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if secret_key.is_empty() {
            return Err(AppError::BadRequest("secret_key requis".into()));
        }
        return Ok(Some(json!({
            "access_key": access_key,
            "secret_key": secret_key,
        })));
    }
    if connector_type == "kafka" || connector_type == "rabbitmq" {
        // SASL / guest optionnel — pas d’utilisateur obligatoire.
        let mut out = serde_json::Map::new();
        if let Some(u) = obj
            .get("user")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.insert("user".into(), json!(u));
        }
        if !password.is_empty() {
            out.insert("password".into(), json!(password));
        }
        if out.is_empty() {
            return Ok(None);
        }
        return Ok(Some(Value::Object(out)));
    }
    if matches!(
        connector_type,
        "http"
            | "graphql"
            | "databricks"
            | "salesforce"
            | "hubspot"
            | "slack"
            | "athena"
            | "dynamodb"
    ) {
        // Auth mode is in config; credentials depend on it — accept flexible payload.
        let mut out = serde_json::Map::new();
        if let Some(token) = obj
            .get("token")
            .or_else(|| obj.get("access_token"))
            .or_else(|| obj.get("bot_token"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.insert("token".into(), json!(token));
            out.insert("access_token".into(), json!(token));
            out.insert("bot_token".into(), json!(token));
        }
        if let Some(ak) = obj
            .get("access_key")
            .or_else(|| obj.get("access_key_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.insert("access_key".into(), json!(ak));
        }
        if let Some(sk) = obj
            .get("secret_key")
            .or_else(|| obj.get("secret_access_key"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.insert("secret_key".into(), json!(sk));
        }
        if let Some(user) = obj
            .get("user")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.insert("user".into(), json!(user));
        }
        if !password.is_empty() {
            out.insert("password".into(), json!(password));
        }
        if let Some(key) = obj
            .get("api_key")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.insert("api_key".into(), json!(key));
        }
        if let Some(secret) = obj
            .get("client_secret")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.insert("client_secret".into(), json!(secret));
        }
        if let Some(rt) = obj
            .get("refresh_token")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.insert("refresh_token".into(), json!(rt));
        }
        if out.is_empty() {
            return Ok(None);
        }
        return Ok(Some(Value::Object(out)));
    }
    if connector_type == "redis" {
        let mut out = json!({ "password": password });
        if let Some(map) = out.as_object_mut() {
            if let Some(user) = obj
                .get("user")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                map.insert("user".into(), json!(user));
            }
        }
        return Ok(Some(out));
    }
    if connector_type == "mongodb" {
        let mut out = serde_json::Map::new();
        if let Some(uri) = obj
            .get("uri")
            .or_else(|| obj.get("url"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.insert("uri".into(), json!(uri));
        }
        if let Some(u) = obj
            .get("user")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.insert("user".into(), json!(u));
        }
        out.insert("password".into(), json!(password));
        return Ok(Some(Value::Object(out)));
    }
    let user = obj
        .get("user")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("utilisateur requis".into()))?;
    Ok(Some(json!({ "user": user, "password": password })))
}

fn encrypt_credentials(state: &AppState, credentials: &Value) -> Result<Vec<u8>, AppError> {
    let cipher = crypto::cipher(&state.encryption_key)?;
    let bytes = serde_json::to_vec(credentials).map_err(|_| AppError::Internal)?;
    crypto::encrypt(&cipher, &bytes)
}

pub(crate) fn decrypt_credentials(state: &AppState, encrypted: &[u8]) -> Result<Value, AppError> {
    let cipher = crypto::cipher(&state.encryption_key)?;
    let plain = crypto::decrypt(&cipher, encrypted)?;
    serde_json::from_slice(&plain).map_err(|_| AppError::Internal)
}

pub(crate) async fn load_row(
    state: &AppState,
    environment_id: Uuid,
    connection_id: Uuid,
) -> Result<(String, Value, Option<Vec<u8>>), AppError> {
    sqlx::query_as::<_, (String, Value, Option<Vec<u8>>)>(
        r#"
        SELECT connector_type, config, credentials_encrypted
        FROM connections
        WHERE id = $1 AND environment_id = $2
        "#,
    )
    .bind(connection_id)
    .bind(environment_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("connexion introuvable".into()))
}

async fn fetch_dto(
    state: &AppState,
    environment_id: Uuid,
    connection_id: Uuid,
) -> Result<ConnectionDto, AppError> {
    sqlx::query_as::<_, ConnectionDto>(
        r#"
        SELECT id, environment_id, name, connector_type, config,
               credentials_encrypted IS NOT NULL AS has_credentials,
               created_by, created_at, updated_at, last_tested_at, last_test_ok
        FROM connections
        WHERE id = $1 AND environment_id = $2
        "#,
    )
    .bind(connection_id)
    .bind(environment_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("connexion introuvable".into()))
}

async fn grant_creator(
    state: &AppState,
    environment_id: Uuid,
    user_id: Uuid,
    connection_id: Uuid,
) -> Result<(), AppError> {
    sqlx::query(
        r#"
        INSERT INTO resource_grants (environment_id, user_id, kind, resource_id, can_read, can_write)
        VALUES ($1, $2, 'connection', $3, true, true)
        ON CONFLICT (environment_id, user_id, kind, resource_id)
        DO UPDATE SET can_read = true, can_write = true
        "#,
    )
    .bind(environment_id)
    .bind(user_id)
    .bind(connection_id)
    .execute(&state.pool)
    .await?;
    Ok(())
}

fn host_browse_allowed() -> bool {
    if !boot_secrets::is_production() {
        return true;
    }
    matches!(
        std::env::var("ALLOW_HOST_BROWSE")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "1" | "true" | "yes" | "on"
    )
}

pub async fn list(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    let role = require_member(&state, environment_id, user.id).await?;

    let rows = sqlx::query_as::<_, ConnectionDto>(
        r#"
        SELECT id, environment_id, name, connector_type, config,
               credentials_encrypted IS NOT NULL AS has_credentials,
               created_by, created_at, updated_at, last_tested_at, last_test_ok
        FROM connections
        WHERE environment_id = $1
        ORDER BY name
        "#,
    )
    .bind(environment_id)
    .fetch_all(&state.pool)
    .await?;

    if is_admin(&role) {
        return Ok(HttpResponse::Ok().json(rows));
    }

    let mut visible = Vec::with_capacity(rows.len());
    for row in rows {
        let access = resource_access(
            &state,
            environment_id,
            user.id,
            ResourceKind::Connection,
            row.id,
        )
        .await?;
        if access.can_read {
            visible.push(row);
        }
    }
    Ok(HttpResponse::Ok().json(visible))
}

pub async fn create(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreateConnection>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    let role = require_member(&state, environment_id, user.id).await?;
    if !is_admin(&role) && role != "member" {
        return Err(AppError::Forbidden("accès refusé".into()));
    }

    let name = non_empty(&body.name, "nom")?;
    let connector_type = validate_type(body.connector_type.trim())?.to_string();
    let config = sanitize_config(&connector_type, &body.config)?;
    let credentials = sanitize_credentials(&connector_type, &body.credentials)?;
    let encrypted = match &credentials {
        Some(creds) => Some(encrypt_credentials(&state, creds)?),
        None => None,
    };
    let id = Uuid::new_v4();
    let now = Utc::now();

    sqlx::query(
        r#"
        INSERT INTO connections (
            id, environment_id, name, connector_type, config,
            credentials_encrypted, created_by, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8)
        "#,
    )
    .bind(id)
    .bind(environment_id)
    .bind(&name)
    .bind(&connector_type)
    .bind(&config)
    .bind(&encrypted)
    .bind(user.id)
    .bind(now)
    .execute(&state.pool)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.constraint() == Some("connections_env_name_unique") => {
            AppError::Conflict("une connexion porte déjà ce nom".into())
        }
        _ => e.into(),
    })?;

    if !is_admin(&role) {
        grant_creator(&state, environment_id, user.id, id).await?;
    }

    Ok(HttpResponse::Created().json(fetch_dto(&state, environment_id, id).await?))
}

pub async fn get(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, connection_id) = path.into_inner();
    let dto = fetch_dto(&state, environment_id, connection_id).await?;
    require_read(
        &state,
        environment_id,
        user.id,
        ResourceKind::Connection,
        connection_id,
    )
    .await?;
    Ok(HttpResponse::Ok().json(dto))
}

pub async fn update(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
    body: web::Json<UpdateConnection>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, connection_id) = path.into_inner();
    let current = fetch_dto(&state, environment_id, connection_id).await?;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Connection,
        connection_id,
    )
    .await?;
    let name = match &body.name {
        Some(n) => non_empty(n, "nom")?,
        None => current.name.clone(),
    };
    let config = match &body.config {
        Some(c) => sanitize_config(&current.connector_type, c)?,
        None => current.config.clone(),
    };

    let encrypted = if let Some(creds) = &body.credentials {
        match sanitize_credentials(&current.connector_type, creds)? {
            Some(clean) => Some(encrypt_credentials(&state, &clean)?),
            None => None,
        }
    } else {
        None
    };

    let now = Utc::now();
    if let Some(bytes) = encrypted {
        sqlx::query(
            r#"
            UPDATE connections
            SET name = $3, config = $4, credentials_encrypted = $5, updated_at = $6
            WHERE id = $1 AND environment_id = $2
            "#,
        )
        .bind(connection_id)
        .bind(environment_id)
        .bind(&name)
        .bind(&config)
        .bind(&bytes)
        .bind(now)
        .execute(&state.pool)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(db) if db.constraint() == Some("connections_env_name_unique") => {
                AppError::Conflict("une connexion porte déjà ce nom".into())
            }
            _ => e.into(),
        })?;
    } else {
        sqlx::query(
            r#"
            UPDATE connections
            SET name = $3, config = $4, updated_at = $5
            WHERE id = $1 AND environment_id = $2
            "#,
        )
        .bind(connection_id)
        .bind(environment_id)
        .bind(&name)
        .bind(&config)
        .bind(now)
        .execute(&state.pool)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(db) if db.constraint() == Some("connections_env_name_unique") => {
                AppError::Conflict("une connexion porte déjà ce nom".into())
            }
            _ => e.into(),
        })?;
    }

    Ok(HttpResponse::Ok().json(fetch_dto(&state, environment_id, connection_id).await?))
}

pub async fn delete(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, connection_id) = path.into_inner();
    let _ = fetch_dto(&state, environment_id, connection_id).await?;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Connection,
        connection_id,
    )
    .await?;

    let result = sqlx::query("DELETE FROM connections WHERE id = $1 AND environment_id = $2")
        .bind(connection_id)
        .bind(environment_id)
        .execute(&state.pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("connexion introuvable".into()));
    }
    sqlx::query(
        "DELETE FROM resource_grants WHERE kind = 'connection' AND resource_id = $1",
    )
    .bind(connection_id)
    .execute(&state.pool)
    .await?;
    Ok(HttpResponse::NoContent().finish())
}

pub async fn test(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, connection_id) = path.into_inner();
    let (connector_type, config, encrypted) =
        load_row(&state, environment_id, connection_id).await?;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Connection,
        connection_id,
    )
    .await?;
    let credentials = match encrypted {
        Some(bytes) => decrypt_credentials(&state, &bytes)?,
        None => json!({}),
    };
    let merged = connectors::merge_config_credentials(&config, &credentials);
    let result = connectors::test_connection(&connector_type, &merged).await;

    let _ = sqlx::query(
        r#"
        UPDATE connections
        SET last_tested_at = now(), last_test_ok = $3
        WHERE id = $1 AND environment_id = $2
        "#,
    )
    .bind(connection_id)
    .bind(environment_id)
    .bind(result.ok)
    .execute(&state.pool)
    .await;

    Ok(HttpResponse::Ok().json(json!({
        "ok": result.ok,
        "message": result.message,
        "duration_ms": result.duration_ms,
    })))
}

/// Lecture fichier distant ou PostgreSQL (table / query).
pub async fn read(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
    body: web::Json<ReadRequest>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, connection_id) = path.into_inner();
    require_read(
        &state,
        environment_id,
        user.id,
        ResourceKind::Connection,
        connection_id,
    )
    .await?;

    let (connector_type, config, encrypted) =
        load_row(&state, environment_id, connection_id).await?;
    let credentials = match encrypted {
        Some(bytes) => decrypt_credentials(&state, &bytes)?,
        None => json!({}),
    };
    let merged = connectors::merge_config_credentials(&config, &credentials);

    let rows = match connector_type.as_str() {
        "postgresql" | "mysql" | "sqlite" | "sqlserver" | "duckdb" | "oracle" | "snowflake"
        | "bigquery" => {
            let table = body
                .table
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let query = body
                .query
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            Some(match connector_type.as_str() {
                "mysql" => {
                    connectors::mysql::read_tabular(&merged, table, query, body.limit).await?
                }
                "sqlite" => {
                    connectors::sqlite::read_tabular(&merged, table, query, body.limit).await?
                }
                "sqlserver" => {
                    connectors::sqlserver::read_tabular(&merged, table, query, body.limit).await?
                }
                "azure_sql" => {
                    connectors::azure_sql::read_tabular(&merged, table, query, body.limit).await?
                }
                "imap" => connectors::imap_mail::read_tabular(&merged, body.limit).await?,
                "duckdb" => {
                    connectors::duckdb_conn::read_tabular(&merged, table, query, body.limit)
                        .await?
                }
                "oracle" => {
                    connectors::oracle_conn::read_tabular(&merged, table, query, body.limit)
                        .await?
                }
                "snowflake" => {
                    connectors::snowflake::read_tabular(&merged, table, query, body.limit).await?
                }
                "bigquery" => {
                    connectors::bigquery::read_tabular(&merged, table, query, body.limit).await?
                }
                _ => {
                    connectors::postgres::read_tabular(&merged, table, query, body.limit).await?
                }
            })
        }
        "mongodb" => Some(
            connectors::mongodb::read_tabular(
                &merged,
                body.database.as_deref(),
                body.collection.as_deref(),
                body.filter.as_deref(),
                body.limit,
            )
            .await?,
        ),
        "redis" => {
            let op = body
                .redis_operation
                .as_deref()
                .or(body.operation.as_deref());
            Some(
                connectors::redis_conn::read_tabular(
                    &merged,
                    op,
                    body.key.as_deref(),
                    body.pattern.as_deref(),
                )
                .await?,
            )
        }
        "elasticsearch" => Some(
            connectors::elasticsearch::read_tabular(
                &merged,
                body.index.as_deref(),
                body.query.as_deref(),
                body.limit,
            )
            .await?,
        ),
        "opensearch" => Some(
            connectors::opensearch::read_tabular(
                &merged,
                body.index.as_deref(),
                body.query.as_deref(),
                body.limit,
            )
            .await?,
        ),
        "http" => Some(
            connectors::http::read_tabular(
                &merged,
                body.path.as_deref(),
                body.items_path.as_deref(),
                body.limit,
                body.pagination.as_ref(),
            )
            .await?,
        ),
        "graphql" => {
            let introspect = body.operation.as_deref() == Some("introspect")
                || body
                    .query
                    .as_deref()
                    .is_some_and(|q| q.trim() == "__introspect__");
            if introspect {
                let summary = connectors::graphql_conn::introspect(&merged).await?;
                Some(connectors::graphql_conn::introspect_to_tabular(&summary))
            } else {
                let mut gql_merged = merged.clone();
                if let Some(mode) = body
                    .mode
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if let Some(obj) = gql_merged.as_object_mut() {
                        obj.insert("mode".into(), json!(mode));
                    }
                }
                Some(
                    connectors::graphql_conn::read_tabular(
                        &gql_merged,
                        body.query.as_deref(),
                        body.variables.as_deref(),
                        body.items_path.as_deref(),
                        body.limit,
                    )
                    .await?,
                )
            }
        }
        "kafka" => Some(
            connectors::kafka::read_tabular(
                &merged,
                body.topic.as_deref(),
                body.max_messages.or(body.limit),
                body.timeout_ms,
            )
            .await?,
        ),
        "rabbitmq" => Some(
            connectors::rabbitmq::read_tabular(
                &merged,
                body.queue.as_deref(),
                body.max_messages.or(body.limit),
            )
            .await?,
        ),
        "cassandra" => Some(
            connectors::cassandra::read_tabular(
                &merged,
                body.query.as_deref(),
                body.limit,
            )
            .await?,
        ),
        "neo4j" => Some(
            connectors::neo4j::read_tabular(&merged, body.query.as_deref(), body.limit).await?,
        ),
        "dynamodb" => Some(
            connectors::dynamodb::read_tabular(
                &merged,
                body.table.as_deref(),
                body.key.as_deref().or(body.filter.as_deref()),
                body.limit,
            )
            .await?,
        ),
        "gremlin" => Some(
            connectors::gremlin::read_tabular(&merged, body.query.as_deref(), body.limit).await?,
        ),
        "redshift" => Some(
            connectors::redshift::read_tabular(
                &merged,
                body.table.as_deref(),
                body.query.as_deref(),
                body.limit,
            )
            .await?,
        ),
        "databricks" => Some(
            connectors::databricks::read_tabular(&merged, body.query.as_deref(), body.limit)
                .await?,
        ),
        "athena" => Some(
            connectors::athena::read_tabular(&merged, body.query.as_deref(), body.limit).await?,
        ),
        "salesforce" => Some(
            connectors::salesforce::read_tabular(
                &merged,
                body.query.as_deref(),
                body.collection.as_deref().or(body.table.as_deref()),
                body.limit,
            )
            .await?,
        ),
        "hubspot" => Some(
            connectors::hubspot::read_tabular(
                &merged,
                body.collection.as_deref().or(body.table.as_deref()),
                body.limit,
            )
            .await?,
        ),
        "slack" => Some(
            connectors::slack::read_tabular(
                &merged,
                body.collection.as_deref().or(body.key.as_deref()),
                body.limit,
            )
            .await?,
        ),
        _ => None,
    };
    if let Some(rows) = rows {
        let n = rows.len().saturating_sub(1);
        let preview_rows: Vec<_> = rows.into_iter().take(21).collect();
        return Ok(HttpResponse::Ok().json(json!({
            "ok": true,
            "message": format!("{n} ligne(s) lue(s)"),
            "byte_length": 0,
            "preview": { "rows": preview_rows },
        })));
    }

    let remote_path = non_empty(body.path.as_deref().unwrap_or(""), "chemin")?;
    let format = body.format.trim().to_lowercase();
    let opts = crate::tabular::TabularOpts::from_config(&json!({
        "sheet": body.sheet,
        "xml_row_tag": body.xml_row_tag,
        "fixed_widths": body.fixed_widths,
        "html_table_index": body.html_table_index,
    }));
    let result =
        connectors::read_file(&connector_type, &merged, &remote_path, &format, &opts).await?;

    Ok(HttpResponse::Ok().json(json!({
        "ok": result.ok,
        "message": result.message,
        "byte_length": result.bytes.len(),
        "preview": result.preview,
    })))
}

#[derive(Deserialize)]
pub struct BrowseQuery {
    #[serde(default)]
    pub path: String,
}

/// Liste les feuilles d’un classeur xlsx via la connexion.
pub async fn list_sheets(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
    body: web::Json<SheetsRequest>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, connection_id) = path.into_inner();
    require_read(
        &state,
        environment_id,
        user.id,
        ResourceKind::Connection,
        connection_id,
    )
    .await?;

    let remote_path = non_empty(&body.path, "chemin")?;
    let (connector_type, config, encrypted) =
        load_row(&state, environment_id, connection_id).await?;
    let credentials = match encrypted {
        Some(bytes) => decrypt_credentials(&state, &bytes)?,
        None => json!({}),
    };
    let merged = connectors::merge_config_credentials(&config, &credentials);
    let bytes = connectors::read_bytes(&connector_type, &merged, &remote_path).await?;
    let sheets = crate::tabular::list_xlsx_sheets(&bytes)?;

    Ok(HttpResponse::Ok().json(json!({ "sheets": sheets })))
}

#[derive(Deserialize)]
pub struct UnityBrowseQuery {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: Option<String>,
}

/// FT-68 — browse Unity Catalog (Databricks).
pub async fn browse_unity(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
    query: web::Query<UnityBrowseQuery>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, connection_id) = path.into_inner();
    require_read(
        &state,
        environment_id,
        user.id,
        ResourceKind::Connection,
        connection_id,
    )
    .await?;
    let (connector_type, config, encrypted) =
        load_row(&state, environment_id, connection_id).await?;
    if connector_type != "databricks" {
        return Err(AppError::BadRequest(
            "Unity Catalog : connexion databricks requise".into(),
        ));
    }
    let credentials = match encrypted {
        Some(bytes) => decrypt_credentials(&state, &bytes)?,
        None => json!({}),
    };
    let merged = connectors::merge_config_credentials(&config, &credentials);
    if let Some(full) = query.table.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let val = connectors::databricks::describe_table(&merged, full).await?;
        return Ok(HttpResponse::Ok().json(val));
    }
    let val = connectors::databricks::list_unity(
        &merged,
        query.catalog.as_deref(),
        query.schema.as_deref(),
    )
    .await?;
    Ok(HttpResponse::Ok().json(val))
}

/// Liste le contenu d'un dossier via la connexion (file / ftp / sftp).
pub async fn browse(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
    query: web::Query<BrowseQuery>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, connection_id) = path.into_inner();
    require_read(
        &state,
        environment_id,
        user.id,
        ResourceKind::Connection,
        connection_id,
    )
    .await?;

    let (connector_type, config, encrypted) =
        load_row(&state, environment_id, connection_id).await?;
    let credentials = match encrypted {
        Some(bytes) => decrypt_credentials(&state, &bytes)?,
        None => json!({}),
    };
    let merged = connectors::merge_config_credentials(&config, &credentials);
    let entries = connectors::list_dir(&connector_type, &merged, &query.path).await?;

    Ok(HttpResponse::Ok().json(json!({
        "path": query.path,
        "entries": entries,
    })))
}

/// Parcourt le FS hôte (borné) pour choisir une racine de connecteur fichier.
pub async fn browse_host(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<BrowseQuery>,
) -> Result<HttpResponse, AppError> {
    if !host_browse_allowed() {
        return Err(AppError::Forbidden(
            "parcours FS hôte désactivé en production (ALLOW_HOST_BROWSE)".into(),
        ));
    }
    let environment_id = path.into_inner();
    require_member(&state, environment_id, user.id).await?;

    let (current_abs, current_rel, entries) =
        connectors::file::list_host(&query.path).await?;

    Ok(HttpResponse::Ok().json(json!({
        "path": current_rel,
        "absolute_path": current_abs,
        "entries": entries,
    })))
}

/// Ouvre l’explorateur de fichiers du système hôte (dossier).
pub async fn pick_host_dir(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    if !host_browse_allowed() {
        return Err(AppError::Forbidden(
            "parcours FS hôte désactivé en production (ALLOW_HOST_BROWSE)".into(),
        ));
    }
    let environment_id = path.into_inner();
    require_member(&state, environment_id, user.id).await?;

    let absolute_path = connectors::file::pick_host_directory().await?;
    Ok(HttpResponse::Ok().json(json!({ "path": absolute_path })))
}
