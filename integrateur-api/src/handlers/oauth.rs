//! Endpoints OAuth2 (lot 3E) : démarrage de l'autorisation, callback (échange
//! du code → connexion), configuration des fournisseurs (admin d'instance).

use actix_web::{http::header, web, HttpResponse};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::extractor::AuthUser;
use crate::errors::AppError;
use crate::handlers::orgs::non_empty;
use crate::rbac::{self, WsRole};
use crate::{oauth, AppState};

#[derive(Deserialize)]
pub struct StartRequest {
    pub name: String,
    pub scopes: Option<String>,
}

/// POST /api/workspaces/{id}/oauth/{provider}/start — editor+. Renvoie l'URL
/// d'autorisation vers laquelle rediriger l'utilisateur.
pub async fn start(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, String)>,
    body: web::Json<StartRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (ws_id, provider_name) = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Editor).await?;

    let provider = oauth::provider(&provider_name).ok_or_else(|| {
        AppError::NotFound(format!("fournisseur OAuth inconnu : {provider_name}"))
    })?;
    let key = state.config.encryption_key.as_deref();
    let (client_id, _secret) = oauth::provider_config(pool, key, &provider_name).await?;
    let name = non_empty(&body.name, "nom")?;
    let scopes = body
        .scopes
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| provider.default_scopes.to_string());

    let state_token = oauth::random_token();
    let verifier = provider.uses_pkce.then(oauth::pkce_verifier);
    let challenge = verifier.as_deref().map(oauth::pkce_challenge);
    let redirect = oauth::redirect_uri(&state.config.api_public_url, &provider_name);

    sqlx::query(
        "INSERT INTO oauth_states
            (state, provider, workspace_id, user_id, connection_name, scopes, pkce_verifier)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(&state_token)
    .bind(&provider_name)
    .bind(ws_id)
    .bind(user.0.sub)
    .bind(&name)
    .bind(&scopes)
    .bind(&verifier)
    .execute(pool)
    .await?;

    let url = oauth::authorization_url(
        provider,
        &client_id,
        &redirect,
        &scopes,
        &state_token,
        challenge.as_deref(),
    )?;
    Ok(HttpResponse::Ok().json(json!({ "authorization_url": url })))
}

#[derive(Deserialize)]
pub struct CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

/// GET /api/oauth/{provider}/callback — public. Échange le code contre des
/// jetons, crée/maj la connexion, puis redirige vers le frontend.
pub async fn callback(
    state: web::Data<AppState>,
    path: web::Path<String>,
    query: web::Query<CallbackQuery>,
) -> Result<HttpResponse, AppError> {
    let provider_name = path.into_inner();
    let front = state.config.frontend_url.clone();
    match handle_callback(&state, &provider_name, &query).await {
        Ok(name) => Ok(front_redirect(
            &front,
            &[("oauth", "connected"), ("name", &name)],
        )),
        Err(e) => Ok(front_redirect(
            &front,
            &[("oauth", "error"), ("message", &e.to_string())],
        )),
    }
}

async fn handle_callback(
    state: &AppState,
    provider_name: &str,
    query: &CallbackQuery,
) -> Result<String, AppError> {
    if let Some(error) = &query.error {
        return Err(AppError::BadRequest(format!(
            "autorisation refusée : {error}"
        )));
    }
    let pool = state.pool()?;
    let provider = oauth::provider(provider_name)
        .ok_or_else(|| AppError::NotFound(format!("fournisseur inconnu : {provider_name}")))?;
    let state_token = query
        .state
        .as_deref()
        .ok_or_else(|| AppError::BadRequest("state manquant".into()))?;
    let code = query
        .code
        .as_deref()
        .ok_or_else(|| AppError::BadRequest("code manquant".into()))?;

    // Consomme le state (anti-rejeu). (ws_id, user_id, name, scopes, verifier)
    type PendingState = (Uuid, Option<Uuid>, String, String, Option<String>);
    let row: Option<PendingState> = sqlx::query_as(
        "DELETE FROM oauth_states WHERE state = $1 AND provider = $2
         RETURNING workspace_id, user_id, connection_name, scopes, pkce_verifier",
    )
    .bind(state_token)
    .bind(provider_name)
    .fetch_optional(pool)
    .await?;
    let (ws_id, user_id, name, scopes, verifier) =
        row.ok_or_else(|| AppError::BadRequest("state invalide ou expiré".into()))?;

    let key = state.config.encryption_key.as_deref();
    let (client_id, client_secret) = oauth::provider_config(pool, key, provider_name).await?;
    let redirect = oauth::redirect_uri(&state.config.api_public_url, provider_name);
    let credentials = oauth::exchange_code(
        provider,
        &client_id,
        &client_secret,
        &redirect,
        code,
        verifier.as_deref(),
    )
    .await?;

    let cipher = crate::crypto::cipher(key)?;
    let encrypted = crate::crypto::encrypt(&cipher, credentials.to_string().as_bytes())?;
    let config = json!({ "provider": provider_name, "scopes": scopes });

    sqlx::query(
        "INSERT INTO connections
            (workspace_id, name, connector_type, config, credentials_encrypted, capabilities, created_by)
         VALUES ($1, $2, $3, $4, $5, 'both', $6)
         ON CONFLICT (workspace_id, name) DO UPDATE SET
            connector_type = EXCLUDED.connector_type,
            config = EXCLUDED.config,
            credentials_encrypted = EXCLUDED.credentials_encrypted,
            updated_at = now()",
    )
    .bind(ws_id)
    .bind(&name)
    .bind(provider_name)
    .bind(&config)
    .bind(&encrypted)
    .bind(user_id)
    .execute(pool)
    .await?;

    crate::audit::record(
        pool,
        Some(ws_id),
        user_id,
        "oauth_connect",
        "connection",
        Some(name.clone()),
        json!({ "provider": provider_name }),
    )
    .await;
    Ok(name)
}

// --- Configuration des fournisseurs (admin d'instance) --------------------

/// GET /api/settings/oauth-providers — admin d'instance. Sans les secrets.
pub async fn list_providers(
    state: web::Data<AppState>,
    user: AuthUser,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    require_instance_admin(pool, user.0.sub).await?;
    let rows: Vec<(String, String, bool, Option<String>, bool)> = sqlx::query_as(
        "SELECT provider, client_id, client_secret_encrypted IS NOT NULL, scopes, enabled
         FROM oauth_providers ORDER BY provider",
    )
    .fetch_all(pool)
    .await?;
    let providers: Vec<Value> = rows
        .into_iter()
        .map(|(provider, client_id, has_secret, scopes, enabled)| {
            json!({ "provider": provider, "client_id": client_id,
                    "has_secret": has_secret, "scopes": scopes, "enabled": enabled })
        })
        .collect();
    // Fournisseurs disponibles (registre) pour l'UI.
    Ok(HttpResponse::Ok().json(json!({ "providers": providers, "available": oauth::AVAILABLE })))
}

#[derive(Deserialize)]
pub struct PutProviderRequest {
    pub provider: String,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub scopes: Option<String>,
    pub enabled: Option<bool>,
}

/// PUT /api/settings/oauth-providers — admin d'instance. Le secret n'est
/// réécrit que s'il est fourni (sinon on conserve l'existant).
pub async fn put_provider(
    state: web::Data<AppState>,
    user: AuthUser,
    body: web::Json<PutProviderRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    require_instance_admin(pool, user.0.sub).await?;
    if oauth::provider(&body.provider).is_none() {
        return Err(AppError::BadRequest(format!(
            "fournisseur non supporté : {}",
            body.provider
        )));
    }
    let client_id = non_empty(&body.client_id, "client_id")?;
    let secret_enc: Option<Vec<u8>> = match body.client_secret.as_deref().filter(|s| !s.is_empty())
    {
        Some(secret) => {
            let cipher = crate::crypto::cipher(state.config.encryption_key.as_deref())?;
            Some(crate::crypto::encrypt(&cipher, secret.as_bytes())?)
        }
        None => None,
    };
    let enabled = body.enabled.unwrap_or(true);

    sqlx::query(
        "INSERT INTO oauth_providers (provider, client_id, client_secret_encrypted, scopes, enabled)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (provider) DO UPDATE SET
            client_id = EXCLUDED.client_id,
            client_secret_encrypted = COALESCE(EXCLUDED.client_secret_encrypted, oauth_providers.client_secret_encrypted),
            scopes = EXCLUDED.scopes,
            enabled = EXCLUDED.enabled,
            updated_at = now()",
    )
    .bind(&body.provider)
    .bind(&client_id)
    .bind(&secret_enc)
    .bind(body.scopes.as_deref())
    .bind(enabled)
    .execute(pool)
    .await?;
    Ok(HttpResponse::NoContent().finish())
}

async fn require_instance_admin(pool: &sqlx::PgPool, user_id: Uuid) -> Result<(), AppError> {
    let row: Option<(bool,)> = sqlx::query_as("SELECT is_admin FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
    match row {
        Some((true,)) => Ok(()),
        _ => Err(AppError::Forbidden),
    }
}

fn front_redirect(front: &str, params: &[(&str, &str)]) -> HttpResponse {
    let base = format!("{}/admin/connections", front.trim_end_matches('/'));
    let url = reqwest::Url::parse_with_params(&base, params)
        .map(|u| u.to_string())
        .unwrap_or(base);
    HttpResponse::Found()
        .insert_header((header::LOCATION, url))
        .finish()
}
