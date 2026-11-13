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
    pub path: String,
    #[serde(default = "default_format")]
    pub format: String,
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
        "ftp" | "sftp" | "file" => Ok(value),
        _ => Err(AppError::BadRequest(
            "type de connecteur invalide (ftp, sftp ou file)".into(),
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

    let host = obj
        .get("host")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("host requis".into()))?;

    let default_port = if connector_type == "ftp" { 21 } else { 22 };
    let port = obj
        .get("port")
        .and_then(Value::as_u64)
        .unwrap_or(default_port);

    let mut out = json!({
        "host": host,
        "port": port,
    });

    if let Some(map) = out.as_object_mut() {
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
    if connector_type == "file" {
        return Ok(None);
    }
    let obj = credentials.as_object().cloned().unwrap_or_default();
    let user = obj
        .get("user")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("utilisateur requis".into()))?;
    let password = obj
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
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

/// Lecture d'un fichier distant (tranche moteur minimale).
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

    let remote_path = non_empty(&body.path, "chemin")?;
    let format = body.format.trim().to_lowercase();

    let (connector_type, config, encrypted) =
        load_row(&state, environment_id, connection_id).await?;
    let credentials = match encrypted {
        Some(bytes) => decrypt_credentials(&state, &bytes)?,
        None => json!({}),
    };
    let merged = connectors::merge_config_credentials(&config, &credentials);
    let result = connectors::read_file(&connector_type, &merged, &remote_path, &format).await?;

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
