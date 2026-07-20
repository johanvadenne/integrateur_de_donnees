//! Endpoints d'authentification (T-020, T-021 stub).

use actix_web::{web, HttpRequest, HttpResponse};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use crate::auth::{jwt, password, tokens};
use crate::errors::AppError;
use crate::models::{User, UserPublic};
use crate::AppState;

#[derive(Deserialize)]
pub struct RegisterRequest {
    pub email: String,
    pub password: String,
    pub display_name: Option<String>,
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Serialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub user: UserPublic,
}

/// POST /api/auth/register
pub async fn register(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: web::Json<RegisterRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let email = normalize_email(&body.email)?;
    password::validate_strength(&body.password)?;

    let existing: Option<(uuid::Uuid,)> = sqlx::query_as("SELECT id FROM users WHERE email = $1")
        .bind(&email)
        .fetch_optional(pool)
        .await?;
    if existing.is_some() {
        return Err(AppError::Conflict(
            "un compte existe déjà avec cet email".into(),
        ));
    }

    let display_name = body
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| email.split('@').next().unwrap_or("utilisateur").to_string());

    let hash = password::hash(&body.password)?;
    let user: User = sqlx::query_as(
        "INSERT INTO users (email, password_hash, display_name) VALUES ($1, $2, $3) RETURNING *",
    )
    .bind(&email)
    .bind(&hash)
    .bind(&display_name)
    .fetch_one(pool)
    .await?;

    log_attempt(pool, Some(user.id), &email, &req, "success", "password").await;
    let response = issue_tokens(pool, &state.config.jwt_secret, user, &req).await?;
    Ok(HttpResponse::Created().json(response))
}

/// POST /api/auth/login
pub async fn login(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: web::Json<LoginRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let email = normalize_email(&body.email)?;

    let user: Option<User> = sqlx::query_as("SELECT * FROM users WHERE email = $1")
        .bind(&email)
        .fetch_optional(pool)
        .await?;

    let valid = user
        .as_ref()
        .and_then(|u| u.password_hash.as_deref())
        .map(|h| password::verify(&body.password, h))
        .unwrap_or(false);

    if !valid {
        log_attempt(
            pool,
            user.as_ref().map(|u| u.id),
            &email,
            &req,
            "failure",
            "password",
        )
        .await;
        // Message identique que l'email existe ou non (pas d'énumération de comptes)
        return Err(AppError::Unauthorized);
    }

    let user = user.expect("valid implique user présent");
    log_attempt(pool, Some(user.id), &email, &req, "success", "password").await;
    let response = issue_tokens(pool, &state.config.jwt_secret, user, &req).await?;
    Ok(HttpResponse::Ok().json(response))
}

/// POST /api/auth/refresh — rotation : l'ancien refresh token est invalidé.
pub async fn refresh(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: web::Json<RefreshRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let token_hash = tokens::hash(&body.refresh_token);

    // Supprime la session en la lisant : le token ne peut servir qu'une fois
    let row: Option<(uuid::Uuid, chrono::DateTime<Utc>)> = sqlx::query_as(
        "DELETE FROM sessions WHERE refresh_token_hash = $1 RETURNING user_id, expires_at",
    )
    .bind(&token_hash)
    .fetch_optional(pool)
    .await?;

    let (user_id, expires_at) = row.ok_or(AppError::Unauthorized)?;
    if expires_at < Utc::now() {
        return Err(AppError::Unauthorized);
    }

    let user: User = sqlx::query_as("SELECT * FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(pool)
        .await?
        .ok_or(AppError::Unauthorized)?;

    let response = issue_tokens(pool, &state.config.jwt_secret, user, &req).await?;
    Ok(HttpResponse::Ok().json(response))
}

/// POST /api/auth/logout — révoque la session du refresh token fourni.
pub async fn logout(
    state: web::Data<AppState>,
    body: web::Json<RefreshRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    sqlx::query("DELETE FROM sessions WHERE refresh_token_hash = $1")
        .bind(tokens::hash(&body.refresh_token))
        .execute(pool)
        .await?;
    Ok(HttpResponse::NoContent().finish())
}

/// POST /api/auth/login/{provider} — OAuth2 (T-021).
/// Scaffolding : renvoie 501 tant que le flow n'est pas implémenté.
pub async fn oauth_login(path: web::Path<String>) -> Result<HttpResponse, AppError> {
    let provider = path.into_inner();
    match provider.as_str() {
        "google" | "github" | "microsoft" => Err(AppError::NotImplemented(format!(
            "OAuth2 {provider} : implémentation prévue en T-021 (configurer {}_CLIENT_ID / _CLIENT_SECRET)",
            provider.to_uppercase()
        ))),
        _ => Err(AppError::NotFound(format!("provider OAuth2 inconnu : {provider}"))),
    }
}

// ---------------------------------------------------------------------------

/// Crée une session (refresh token) et émet la paire de jetons.
async fn issue_tokens(
    pool: &PgPool,
    jwt_secret: &str,
    user: User,
    req: &HttpRequest,
) -> Result<TokenResponse, AppError> {
    let refresh_token = tokens::generate();
    let expires_at = Utc::now() + Duration::days(tokens::REFRESH_TOKEN_TTL_DAYS);

    sqlx::query(
        "INSERT INTO sessions (user_id, refresh_token_hash, expires_at, ip, user_agent)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(user.id)
    .bind(tokens::hash(&refresh_token))
    .bind(expires_at)
    .bind(client_ip(req))
    .bind(user_agent(req))
    .execute(pool)
    .await?;

    let access_token = jwt::issue(jwt_secret, user.id, &user.email)?;
    Ok(TokenResponse {
        access_token,
        refresh_token,
        token_type: "Bearer",
        expires_in: jwt::ACCESS_TOKEN_TTL_SECS,
        user: user.into(),
    })
}

/// Journalise une tentative de connexion (T-019/T-020) sans faire échouer la requête.
async fn log_attempt(
    pool: &PgPool,
    user_id: Option<uuid::Uuid>,
    email: &str,
    req: &HttpRequest,
    status: &str,
    provider: &str,
) {
    let result = sqlx::query(
        "INSERT INTO login_logs (user_id, email, ip, user_agent, status, provider)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(user_id)
    .bind(email)
    .bind(client_ip(req))
    .bind(user_agent(req))
    .bind(status)
    .bind(provider)
    .execute(pool)
    .await;
    if let Err(e) = result {
        tracing::warn!("échec d'écriture dans login_logs : {e}");
    }
}

fn normalize_email(raw: &str) -> Result<String, AppError> {
    let email = raw.trim().to_lowercase();
    let valid = email.len() >= 5
        && email.split('@').count() == 2
        && email.split('@').nth(1).is_some_and(|d| d.contains('.'));
    if valid {
        Ok(email)
    } else {
        Err(AppError::BadRequest("adresse email invalide".into()))
    }
}

pub(crate) fn client_ip(req: &HttpRequest) -> Option<String> {
    req.connection_info()
        .realip_remote_addr()
        .map(str::to_string)
}

pub(crate) fn user_agent(req: &HttpRequest) -> Option<String> {
    req.headers()
        .get(actix_web::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
}
