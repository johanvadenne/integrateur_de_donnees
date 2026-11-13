//! API connexions (T-025) : secrets chiffrés AES-256-GCM, jamais restitués.

use actix_web::{web, HttpResponse};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::auth::extractor::AuthUser;
use crate::crypto;
use crate::errors::AppError;
use crate::handlers::orgs::non_empty;
use crate::models::ConnectionInfo;
use crate::rbac::{self, WsRole};
use crate::AppState;

const SELECT_INFO: &str = "SELECT id, workspace_id, name, connector_type, config, capabilities,
    credentials_encrypted IS NOT NULL AS has_credentials, created_by, created_at, updated_at
    FROM connections";

#[derive(Deserialize)]
pub struct CreateConnectionRequest {
    pub name: String,
    pub connector_type: String,
    pub config: Option<Value>,
    /// Secrets (mot de passe, clés API…) — chiffrés avant stockage
    pub credentials: Option<Value>,
    pub capabilities: Option<String>,
}

/// POST /api/workspaces/{id}/connections — ws admin.
pub async fn create(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreateConnectionRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Admin).await?;
    let name = non_empty(&body.name, "nom")?;
    let connector_type = non_empty(&body.connector_type, "type de connecteur")?;
    let capabilities = validate_capabilities(body.capabilities.as_deref())?;
    let encrypted = encrypt_credentials(&state, body.credentials.as_ref())?;

    let created: ConnectionInfo = sqlx::query_as(&format!(
        "WITH inserted AS (
            INSERT INTO connections (workspace_id, name, connector_type, config, credentials_encrypted, capabilities, created_by)
            VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING *
        ) {}",
        SELECT_INFO.replace("FROM connections", "FROM inserted")
    ))
    .bind(ws_id)
    .bind(&name)
    .bind(&connector_type)
    .bind(body.config.clone().unwrap_or_else(|| serde_json::json!({})))
    .bind(&encrypted)
    .bind(capabilities)
    .bind(user.0.sub)
    .fetch_one(pool)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            AppError::Conflict("une connexion porte déjà ce nom dans ce workspace".into())
        }
        _ => AppError::from(e),
    })?;

    crate::audit::record(
        pool,
        Some(ws_id),
        Some(user.0.sub),
        "create",
        "connection",
        Some(created.id.to_string()),
        serde_json::json!({ "name": created.name, "connector_type": created.connector_type }),
    )
    .await;
    Ok(HttpResponse::Created().json(created))
}

/// GET /api/workspaces/{id}/connections — editor+ (sans secrets).
pub async fn list(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Editor).await?;
    // Enrichit chaque connexion avec le nb de pipelines qui la référencent
    // (recherche de l'UUID dans le contenu de la dernière version publiée).
    let connections: Vec<ConnectionInfo> = sqlx::query_as(
        "SELECT c.id, c.workspace_id, c.name, c.connector_type, c.config, c.capabilities,
                c.credentials_encrypted IS NOT NULL AS has_credentials, c.created_by,
                c.created_at, c.updated_at, c.last_tested_at, c.last_test_ok,
                COALESCE((
                    SELECT count(DISTINCT t.id)::bigint
                    FROM templates t
                    JOIN projects p ON p.id = t.project_id
                    JOIN template_versions tv
                      ON tv.template_id = t.id AND tv.version_number = t.current_version
                    WHERE p.workspace_id = c.workspace_id
                      AND t.deleted_at IS NULL
                      AND tv.content::text LIKE '%' || c.id::text || '%'
                ), 0) AS used_by_pipelines
         FROM connections c
         WHERE c.workspace_id = $1
         ORDER BY c.name",
    )
    .bind(ws_id)
    .fetch_all(pool)
    .await?;
    Ok(HttpResponse::Ok().json(connections))
}

/// GET /api/workspaces/{ws_id}/connections/{id} — editor+.
pub async fn get(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (ws_id, conn_id) = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Editor).await?;
    let connection: Option<ConnectionInfo> = sqlx::query_as(&format!(
        "{SELECT_INFO} WHERE id = $1 AND workspace_id = $2"
    ))
    .bind(conn_id)
    .bind(ws_id)
    .fetch_optional(pool)
    .await?;
    let connection =
        connection.ok_or_else(|| AppError::NotFound("connexion introuvable".into()))?;
    Ok(HttpResponse::Ok().json(connection))
}

#[derive(Deserialize)]
pub struct UpdateConnectionRequest {
    pub name: Option<String>,
    pub config: Option<Value>,
    /// Si présent, remplace intégralement les secrets existants
    pub credentials: Option<Value>,
    pub capabilities: Option<String>,
}

/// PUT /api/workspaces/{ws_id}/connections/{id} — ws admin.
pub async fn update(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
    body: web::Json<UpdateConnectionRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (ws_id, conn_id) = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Admin).await?;

    if let Some(name) = &body.name {
        non_empty(name, "nom")?;
    }
    let capabilities = body
        .capabilities
        .as_deref()
        .map(|c| validate_capabilities(Some(c)))
        .transpose()?;
    let encrypted = encrypt_credentials(&state, body.credentials.as_ref())?;

    let updated: Option<ConnectionInfo> = sqlx::query_as(&format!(
        "WITH updated AS (
            UPDATE connections SET
                name                  = COALESCE($3, name),
                config                = COALESCE($4, config),
                credentials_encrypted = COALESCE($5, credentials_encrypted),
                capabilities          = COALESCE($6, capabilities),
                updated_at            = now()
            WHERE id = $1 AND workspace_id = $2 RETURNING *
        ) {}",
        SELECT_INFO.replace("FROM connections", "FROM updated")
    ))
    .bind(conn_id)
    .bind(ws_id)
    .bind(body.name.as_deref().map(str::trim))
    .bind(body.config.clone())
    .bind(&encrypted)
    .bind(capabilities)
    .fetch_optional(pool)
    .await?;

    let updated = updated.ok_or_else(|| AppError::NotFound("connexion introuvable".into()))?;
    Ok(HttpResponse::Ok().json(updated))
}

/// DELETE /api/workspaces/{ws_id}/connections/{id} — ws admin.
pub async fn delete(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (ws_id, conn_id) = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Admin).await?;
    let deleted = sqlx::query("DELETE FROM connections WHERE id = $1 AND workspace_id = $2")
        .bind(conn_id)
        .bind(ws_id)
        .execute(pool)
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("connexion introuvable".into()));
    }
    crate::audit::record(
        pool,
        Some(ws_id),
        Some(user.0.sub),
        "delete",
        "connection",
        Some(conn_id.to_string()),
        serde_json::json!({}),
    )
    .await;
    Ok(HttpResponse::NoContent().finish())
}

/// POST /api/workspaces/{ws_id}/connections/{id}/test — editor+. Vérification
/// légère via le moteur (joignabilité + authentification, aucune donnée lue).
/// Répond 200 avec `{ ok, message, duration_ms }` — un échec de la cible est
/// un résultat, pas une erreur HTTP.
pub async fn test(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (ws_id, conn_id) = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Editor).await?;

    let row: Option<(String, Value, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT connector_type, config, credentials_encrypted
         FROM connections WHERE id = $1 AND workspace_id = $2",
    )
    .bind(conn_id)
    .bind(ws_id)
    .fetch_optional(pool)
    .await?;
    let (connector_type, config, encrypted) =
        row.ok_or_else(|| AppError::NotFound("connexion introuvable".into()))?;

    let credentials: Value = match encrypted {
        Some(bytes) => {
            let cipher = crypto::cipher(state.config.encryption_key.as_deref())?;
            let plain = crypto::decrypt(&cipher, &bytes)?;
            serde_json::from_slice(&plain).map_err(|e| {
                AppError::Internal(anyhow::anyhow!("credentials illisibles ({conn_id}) : {e}"))
            })?
        }
        None => serde_json::json!({}),
    };
    // Connexions OAuth : access_token rafraîchi si expiré (persisté en base).
    let credentials = if crate::oauth::provider(&connector_type).is_some() {
        crate::oauth::ensure_fresh(
            pool,
            state.config.encryption_key.as_deref(),
            conn_id,
            &connector_type,
            credentials,
        )
        .await?
    } else {
        credentials
    };

    let connection_json =
        serde_json::json!({ "config": config, "credentials": credentials }).to_string();
    // Callers: POST .../connections/{id}/test. Instruction: « ok tu peux maintenant continuer ».
    let result = crate::grpc::test_connection(
        &state.config.engine_grpc_url,
        state.config.engine_grpc_token.as_deref(),
        &connector_type,
        connection_json,
    )
    .await?;

    let _ = sqlx::query(
        "UPDATE connections SET last_tested_at = now(), last_test_ok = $1
         WHERE id = $2 AND workspace_id = $3",
    )
    .bind(result.ok)
    .bind(conn_id)
    .bind(ws_id)
    .execute(pool)
    .await;

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "ok": result.ok,
        "message": result.message,
        "duration_ms": result.duration_ms,
    })))
}

/// POST /api/workspaces/{ws_id}/connections/{id}/introspect — editor+.
/// Détecte le schéma (tables/vues/procédures/colonnes) pour préconfigurer un
/// nœud. 200 avec `{ ok, message, schema }` — un type non pris en charge est
/// un résultat (ok=false), pas une erreur HTTP.
pub async fn introspect(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (ws_id, conn_id) = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Editor).await?;

    let (connector_type, config, credentials) = crate::executor::load_connection(
        pool,
        state.config.encryption_key.as_deref(),
        ws_id,
        conn_id,
    )
    .await?;
    let connection_json =
        serde_json::json!({ "config": config, "credentials": credentials }).to_string();

    let result = crate::grpc::introspect_connection(
        &state.config.engine_grpc_url,
        state.config.engine_grpc_token.as_deref(),
        &connector_type,
        connection_json,
    )
    .await?;
    let schema: Value = serde_json::from_str(&result.schema_json).unwrap_or(serde_json::json!({}));

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "ok": result.ok,
        "message": result.message,
        "schema": schema,
    })))
}

#[derive(Deserialize)]
pub struct TestDraftRequest {
    pub connector_type: String,
    #[serde(default)]
    pub config: Value,
    #[serde(default)]
    pub credentials: Value,
}

/// POST /api/workspaces/{ws_id}/connections/test — editor+. Teste une
/// connexion NON encore enregistrée (retour test : « tester avant de créer »).
/// Mêmes garanties que le test d'une connexion existante, sans rien persister.
pub async fn test_draft(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<TestDraftRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Editor).await?;

    let connector_type = non_empty(&body.connector_type, "type de connecteur")?;
    let connection_json = serde_json::json!({
        "config": body.config, "credentials": body.credentials
    })
    .to_string();
    let result = crate::grpc::test_connection(
        &state.config.engine_grpc_url,
        state.config.engine_grpc_token.as_deref(),
        &connector_type,
        connection_json,
    )
    .await?;

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "ok": result.ok,
        "message": result.message,
        "duration_ms": result.duration_ms,
    })))
}

// ---------------------------------------------------------------------------

fn validate_capabilities(raw: Option<&str>) -> Result<&'static str, AppError> {
    match raw {
        None | Some("both") => Ok("both"),
        Some("read") => Ok("read"),
        Some("write") => Ok("write"),
        Some(other) => Err(AppError::BadRequest(format!(
            "capabilities invalide : {other} (read, write ou both)"
        ))),
    }
}

fn encrypt_credentials(
    state: &AppState,
    credentials: Option<&Value>,
) -> Result<Option<Vec<u8>>, AppError> {
    credentials
        .map(|c| {
            let cipher = crypto::cipher(state.config.encryption_key.as_deref())?;
            crypto::encrypt(&cipher, c.to_string().as_bytes())
        })
        .transpose()
}
