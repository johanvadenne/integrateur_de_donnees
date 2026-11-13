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

#[derive(Deserialize)]
pub struct ForgotPasswordRequest {
    pub email: String,
}

#[derive(Deserialize)]
pub struct ResetPasswordRequest {
    pub token: String,
    pub password: String,
}

#[derive(Serialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub user: UserPublic,
}

fn check_auth_rate(state: &AppState, req: &HttpRequest) -> Result<(), AppError> {
    let ip = client_ip(req).unwrap_or_else(|| "unknown".into());
    if !state.rate_limiter.check(&format!("auth:{ip}")) {
        return Err(AppError::TooManyRequests);
    }
    Ok(())
}

/// POST /api/auth/register
pub async fn register(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: web::Json<RegisterRequest>,
) -> Result<HttpResponse, AppError> {
    check_auth_rate(&state, &req)?;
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
    check_auth_rate(&state, &req)?;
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

/// Durée de validité d'un lien de réinitialisation.
const RESET_TOKEN_TTL_MINUTES: i64 = 60;

/// POST /api/auth/forgot-password — demande de réinitialisation.
///
/// Répond toujours 204, que le compte existe ou non : sinon l'endpoint
/// permettrait d'énumérer les adresses inscrites. Le jeton n'est stocké que
/// haché (SHA-256), comme les refresh tokens.
pub async fn forgot_password(
    state: web::Data<AppState>,
    body: web::Json<ForgotPasswordRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let email = normalize_email(&body.email)?;

    let user: Option<(uuid::Uuid, Option<String>)> =
        sqlx::query_as("SELECT id, password_hash FROM users WHERE email = $1")
            .bind(&email)
            .fetch_optional(pool)
            .await?;

    // Comptes OAuth2 sans mot de passe : rien à réinitialiser (même réponse).
    if let Some((user_id, Some(_))) = user {
        // Un seul lien actif à la fois : les précédents sont neutralisés.
        sqlx::query(
            "UPDATE password_resets SET used_at = now()
             WHERE user_id = $1 AND used_at IS NULL AND expires_at > now()",
        )
        .bind(user_id)
        .execute(pool)
        .await?;

        let token = tokens::generate();
        sqlx::query(
            "INSERT INTO password_resets (user_id, token_hash, expires_at) VALUES ($1, $2, $3)",
        )
        .bind(user_id)
        .bind(tokens::hash(&token))
        .bind(Utc::now() + Duration::minutes(RESET_TOKEN_TTL_MINUTES))
        .execute(pool)
        .await?;

        let link = format!(
            "{}/reset-password?token={token}",
            state.config.frontend_url.trim_end_matches('/')
        );
        let message = format!(
            "Bonjour,\n\n\
             Vous avez demandé la réinitialisation de votre mot de passe.\n\
             Ouvrez ce lien, valable {RESET_TOKEN_TTL_MINUTES} minutes :\n\n\
             {link}\n\n\
             Si vous n'êtes pas à l'origine de cette demande, ignorez ce message.\n"
        );
        let send = crate::notifier::send_mail(
            &state,
            std::slice::from_ref(&email),
            "Réinitialisation de votre mot de passe",
            &message,
        )
        .await;
        if let Err(e) = send {
            // Repli de développement : sans SMTP configuré, le lien ne partirait
            // nulle part et la fonctionnalité serait inutilisable. On le trace
            // donc dans les logs du serveur — à configurer en production.
            tracing::warn!("email de réinitialisation non envoyé ({e}) — lien : {link}");
        }
    }

    Ok(HttpResponse::NoContent().finish())
}

/// POST /api/auth/reset-password — consomme le jeton et pose le nouveau mot de passe.
///
/// Le jeton est à usage unique et toutes les sessions sont révoquées : si le
/// compte était compromis, l'attaquant perd ses jetons de rafraîchissement.
pub async fn reset_password(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: web::Json<ResetPasswordRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    password::validate_strength(&body.password)?;

    let row: Option<(uuid::Uuid, uuid::Uuid, String)> = sqlx::query_as(
        "SELECT r.id, u.id, u.email
         FROM password_resets r JOIN users u ON u.id = r.user_id
         WHERE r.token_hash = $1 AND r.used_at IS NULL AND r.expires_at > now()",
    )
    .bind(tokens::hash(&body.token))
    .fetch_optional(pool)
    .await?;

    let Some((reset_id, user_id, email)) = row else {
        return Err(AppError::BadRequest(
            "lien de réinitialisation invalide ou expiré".into(),
        ));
    };

    let hash = password::hash(&body.password)?;
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE users SET password_hash = $2, updated_at = now() WHERE id = $1")
        .bind(user_id)
        .bind(&hash)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE password_resets SET used_at = now() WHERE id = $1")
        .bind(reset_id)
        .execute(&mut *tx)
        .await?;
    // Toutes les sessions tombent : reconnexion nécessaire partout.
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    log_attempt(pool, Some(user_id), &email, &req, "success", "reset").await;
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
