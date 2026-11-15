//! Schema Registry Confluent-compatible (FT-52 + FT-73 Ops proxy).

use actix_web::{web, HttpResponse};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::connectors;
use crate::egress;
use crate::error::AppError;
use crate::orgs::require_member;
use crate::state::AppState;

fn client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| AppError::Internal)
}

fn auth(req: reqwest::RequestBuilder, merged: &Value) -> reqwest::RequestBuilder {
    if let Some(tok) = merged
        .get("registry_token")
        .or_else(|| merged.get("token"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return req.bearer_auth(tok);
    }
    let user = merged
        .get("registry_user")
        .or_else(|| merged.get("user"))
        .and_then(Value::as_str);
    let password = merged
        .get("registry_password")
        .or_else(|| merged.get("password"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if let Some(u) = user {
        return req.basic_auth(u, Some(password));
    }
    req
}

fn base_url(merged: &Value) -> Result<String, AppError> {
    let url = merged
        .get("schema_registry_url")
        .or_else(|| merged.get("registry_url"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("schema_registry_url requis".into()))?;
    egress::validate_outbound_url(url)?;
    Ok(url.trim_end_matches('/').to_string())
}

pub async fn fetch_schema_by_id(merged: &Value, schema_id: i32) -> Result<String, AppError> {
    let base = base_url(merged)?;
    let client = client()?;
    let resp = auth(client.get(format!("{base}/schemas/ids/{schema_id}")), merged)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Schema Registry : {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "Schema Registry HTTP {}",
            resp.status()
        )));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("Schema Registry JSON : {e}")))?;
    body.get("schema")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| AppError::BadRequest("Schema Registry : champ schema manquant".into()))
}

pub async fn fetch_schema_by_subject(
    merged: &Value,
    subject: &str,
    version: Option<&str>,
) -> Result<(i32, String), AppError> {
    let base = base_url(merged)?;
    let ver = version.unwrap_or("latest");
    let client = client()?;
    let resp = auth(
        client.get(format!("{base}/subjects/{subject}/versions/{ver}")),
        merged,
    )
    .send()
    .await
    .map_err(|e| AppError::BadRequest(format!("Schema Registry : {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "Schema Registry HTTP {}",
            resp.status()
        )));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("Schema Registry JSON : {e}")))?;
    let id = body
        .get("id")
        .and_then(Value::as_i64)
        .ok_or_else(|| AppError::BadRequest("Schema Registry : id manquant".into()))?
        as i32;
    let schema = body
        .get("schema")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest("Schema Registry : schema manquant".into()))?
        .to_string();
    Ok((id, schema))
}

/// FT-73 — liste les subjects (read-only Ops).
pub async fn list_subjects(merged: &Value) -> Result<Vec<String>, AppError> {
    let base = base_url(merged)?;
    let client = client()?;
    let resp = auth(client.get(format!("{base}/subjects")), merged)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Schema Registry : {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "Schema Registry HTTP {}",
            resp.status()
        )));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("Schema Registry JSON : {e}")))?;
    Ok(body
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

/// FT-73 — versions d’un subject.
pub async fn list_versions(merged: &Value, subject: &str) -> Result<Vec<i64>, AppError> {
    let base = base_url(merged)?;
    let client = client()?;
    let resp = auth(
        client.get(format!("{base}/subjects/{subject}/versions")),
        merged,
    )
    .send()
    .await
    .map_err(|e| AppError::BadRequest(format!("Schema Registry : {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "Schema Registry HTTP {}",
            resp.status()
        )));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("Schema Registry JSON : {e}")))?;
    Ok(body
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_i64()).collect())
        .unwrap_or_default())
}

pub async fn register_schema(
    merged: &Value,
    subject: &str,
    schema_str: &str,
) -> Result<i32, AppError> {
    let base = base_url(merged)?;
    let client = client()?;
    let body = serde_json::json!({
        "schemaType": "AVRO",
        "schema": schema_str,
    });
    let resp = auth(
        client
            .post(format!("{base}/subjects/{subject}/versions"))
            .json(&body),
        merged,
    )
    .send()
    .await
    .map_err(|e| AppError::BadRequest(format!("Schema Registry register : {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "Schema Registry register HTTP {}",
            resp.status()
        )));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("Schema Registry JSON : {e}")))?;
    Ok(body.get("id").and_then(Value::as_i64).unwrap_or(0) as i32)
}

/// Wire Confluent : magic(0) + schema_id big-endian + avro payload.
pub fn wrap_confluent(schema_id: i32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + payload.len());
    out.push(0);
    out.extend_from_slice(&schema_id.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

pub fn unwrap_confluent(bytes: &[u8]) -> Result<(i32, &[u8]), AppError> {
    if bytes.len() < 5 || bytes[0] != 0 {
        return Err(AppError::BadRequest(
            "payload Confluent Avro invalide (magic)".into(),
        ));
    }
    let id = i32::from_be_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
    Ok((id, &bytes[5..]))
}

#[derive(Deserialize)]
pub struct RegistryQuery {
    pub connection_id: Option<Uuid>,
}

async fn merged_from_env(
    state: &AppState,
    environment_id: Uuid,
    connection_id: Option<Uuid>,
) -> Result<serde_json::Value, AppError> {
    if let Some(cid) = connection_id {
        let (_ctype, config, encrypted) =
            crate::connections::load_row(state, environment_id, cid).await?;
        let credentials = match encrypted {
            Some(bytes) => crate::connections::decrypt_credentials(state, &bytes)?,
            None => json!({}),
        };
        return Ok(connectors::merge_config_credentials(&config, &credentials));
    }
    let rows: Vec<(Value, Option<Vec<u8>>)> = sqlx::query_as(
        r#"
        SELECT config, credentials_encrypted FROM connections
        WHERE environment_id = $1
          AND (
            config ? 'schema_registry_url' OR config ? 'registry_url'
            OR connector_type IN ('kafka')
          )
        ORDER BY updated_at DESC
        LIMIT 5
        "#,
    )
    .bind(environment_id)
    .fetch_all(&state.pool)
    .await?;
    for (config, enc) in rows {
        let credentials = match enc {
            Some(bytes) => crate::connections::decrypt_credentials(state, &bytes)?,
            None => json!({}),
        };
        let merged = connectors::merge_config_credentials(&config, &credentials);
        if merged
            .get("schema_registry_url")
            .or_else(|| merged.get("registry_url"))
            .is_some()
        {
            return Ok(merged);
        }
    }
    Err(AppError::BadRequest(
        "aucune connexion Schema Registry (connection_id ou kafka avec schema_registry_url)"
            .into(),
    ))
}

/// GET /api/environments/{id}/schema-registry/subjects
pub async fn list_subjects_api(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<RegistryQuery>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    require_member(&state, environment_id, user.id).await?;
    let merged = merged_from_env(&state, environment_id, query.connection_id).await?;
    let subjects = list_subjects(&merged).await?;
    Ok(HttpResponse::Ok().json(json!({ "subjects": subjects })))
}

/// GET /api/environments/{id}/schema-registry/subjects/{subject}/versions
pub async fn list_versions_api(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, String)>,
    query: web::Query<RegistryQuery>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, subject) = path.into_inner();
    require_member(&state, environment_id, user.id).await?;
    let merged = merged_from_env(&state, environment_id, query.connection_id).await?;
    let versions = list_versions(&merged, &subject).await?;
    let latest = if versions.is_empty() {
        None
    } else {
        fetch_schema_by_subject(&merged, &subject, Some("latest"))
            .await
            .ok()
            .map(|(id, schema)| json!({ "id": id, "schema": schema }))
    };
    Ok(HttpResponse::Ok().json(json!({
        "subject": subject,
        "versions": versions,
        "latest": latest,
    })))
}
