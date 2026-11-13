use actix_web::{web, FromRequest, HttpRequest, HttpResponse};
use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use chrono::{Duration, Utc};
use futures_util::future::LocalBoxFuture;
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::boot_secrets;
use crate::error::AppError;
use crate::state::{AppState, UserRow};

fn public_register_allowed() -> bool {
    if !boot_secrets::is_production() {
        return true;
    }
    matches!(
        std::env::var("ALLOW_PUBLIC_REGISTER")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "1" | "true" | "yes" | "on"
    )
}

const ACCESS_TTL_SECS: i64 = 15 * 60;
const REFRESH_TTL_DAYS: i64 = 7;
const GENERIC_AUTH_ERROR: &str = "Email ou mot de passe incorrect.";

#[derive(Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Deserialize)]
pub struct RegisterRequest {
    pub email: String,
    pub password: String,
    pub display_name: Option<String>,
}

#[derive(Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Serialize)]
pub struct UserPublic {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
}

#[derive(Serialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub user: UserPublic,
}

#[derive(Serialize, Deserialize)]
struct Claims {
    sub: String,
    exp: usize,
    iat: usize,
}

#[derive(Clone)]
pub struct AuthUser {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
}

impl FromRequest for AuthUser {
    type Error = AppError;
    type Future = LocalBoxFuture<'static, Result<Self, AppError>>;

    fn from_request(req: &HttpRequest, _: &mut actix_web::dev::Payload) -> Self::Future {
        let req = req.clone();
        Box::pin(async move {
            let state = req
                .app_data::<web::Data<AppState>>()
                .cloned()
                .ok_or(AppError::Internal)?;

            let header = req
                .headers()
                .get(actix_web::http::header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| AppError::Unauthorized("authentification requise".into()))?;

            let token = header
                .strip_prefix("Bearer ")
                .map(str::trim)
                .ok_or_else(|| AppError::Unauthorized("authentification requise".into()))?;

            current_user(&state, token).await
        })
    }
}

async fn current_user(state: &AppState, token: &str) -> Result<AuthUser, AppError> {
    let data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(state.jwt_secret.as_bytes()),
        &Validation::default(),
    )
    .map_err(|_| AppError::Unauthorized("session invalide".into()))?;

    let user_id = Uuid::parse_str(&data.claims.sub)
        .map_err(|_| AppError::Unauthorized("session invalide".into()))?;

    let user = find_user_by_id(state, user_id)
        .await?
        .ok_or_else(|| AppError::Unauthorized("session invalide".into()))?;

    Ok(AuthUser {
        id: user.id,
        email: user.email,
        display_name: user.display_name,
    })
}

pub fn hash_password(password: &str) -> Result<String, AppError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| AppError::Internal)
}

fn verify_password(password: &str, hash: &str) -> Result<bool, AppError> {
    let parsed = PasswordHash::new(hash).map_err(|_| AppError::Internal)?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}

fn normalize_email(email: &str) -> Result<String, AppError> {
    let email = email.trim().to_lowercase();
    if email.is_empty() || !email.contains('@') {
        return Err(AppError::BadRequest("email invalide".into()));
    }
    Ok(email)
}

fn validate_password_strength(password: &str) -> Result<(), AppError> {
    if password.len() < 10 {
        return Err(AppError::BadRequest(
            "le mot de passe doit contenir au moins 10 caractères".into(),
        ));
    }
    Ok(())
}

fn user_public(user: &UserRow) -> UserPublic {
    UserPublic {
        id: user.id,
        email: user.email.clone(),
        display_name: user.display_name.clone(),
    }
}

fn issue_access_token(secret: &str, user_id: Uuid) -> Result<String, AppError> {
    let now = Utc::now();
    let claims = Claims {
        sub: user_id.to_string(),
        iat: now.timestamp() as usize,
        exp: (now + Duration::seconds(ACCESS_TTL_SECS)).timestamp() as usize,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|_| AppError::Internal)
}

fn hash_refresh(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    format!("{:x}", hasher.finalize())
}

async fn find_user_by_email(state: &AppState, email: &str) -> Result<Option<UserRow>, AppError> {
    let user = sqlx::query_as::<_, UserRow>(
        "SELECT id, email, password_hash, display_name FROM users WHERE email = $1",
    )
    .bind(email)
    .fetch_optional(&state.pool)
    .await?;
    Ok(user)
}

async fn find_user_by_id(state: &AppState, id: Uuid) -> Result<Option<UserRow>, AppError> {
    let user = sqlx::query_as::<_, UserRow>(
        "SELECT id, email, password_hash, display_name FROM users WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?;
    Ok(user)
}

async fn issue_tokens(state: &AppState, user: &UserRow) -> Result<TokenResponse, AppError> {
    let access_token = issue_access_token(&state.jwt_secret, user.id)?;
    let refresh_raw = format!("{}.{}", Uuid::new_v4(), Uuid::new_v4());
    let refresh_hash = hash_refresh(&refresh_raw);
    let family_id = Uuid::new_v4();
    let expires_at = Utc::now() + Duration::days(REFRESH_TTL_DAYS);

    sqlx::query(
        "INSERT INTO refresh_tokens (token_hash, user_id, expires_at, family_id) VALUES ($1, $2, $3, $4)",
    )
    .bind(&refresh_hash)
    .bind(user.id)
    .bind(expires_at)
    .bind(family_id)
    .execute(&state.pool)
    .await?;

    Ok(TokenResponse {
        access_token,
        refresh_token: refresh_raw,
        token_type: "Bearer",
        expires_in: ACCESS_TTL_SECS,
        user: user_public(user),
    })
}

pub async fn login(
    state: web::Data<AppState>,
    body: web::Json<LoginRequest>,
) -> Result<HttpResponse, AppError> {
    let email = normalize_email(&body.email)?;
    let Some(user) = find_user_by_email(&state, &email).await? else {
        return Err(AppError::Unauthorized(GENERIC_AUTH_ERROR.into()));
    };

    if !verify_password(&body.password, &user.password_hash)? {
        return Err(AppError::Unauthorized(GENERIC_AUTH_ERROR.into()));
    }

    let tokens = issue_tokens(&state, &user).await?;
    Ok(HttpResponse::Ok().json(tokens))
}

pub async fn register(
    state: web::Data<AppState>,
    body: web::Json<RegisterRequest>,
) -> Result<HttpResponse, AppError> {
    if !public_register_allowed() {
        return Err(AppError::Forbidden(
            "inscription publique désactivée (ALLOW_PUBLIC_REGISTER)".into(),
        ));
    }
    let email = normalize_email(&body.email)?;
    validate_password_strength(&body.password)?;

    let display_name = body
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| {
            email
                .split('@')
                .next()
                .unwrap_or("utilisateur")
                .to_string()
        });

    if find_user_by_email(&state, &email).await?.is_some() {
        return Err(AppError::Conflict(
            "un compte existe déjà avec cet email".into(),
        ));
    }

    let hash = hash_password(&body.password)?;
    let id = Uuid::new_v4();

    sqlx::query(
        "INSERT INTO users (id, email, password_hash, display_name) VALUES ($1, $2, $3, $4)",
    )
    .bind(id)
    .bind(&email)
    .bind(&hash)
    .bind(&display_name)
    .execute(&state.pool)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(ref db) if db.constraint() == Some("users_email_key") => {
            AppError::Conflict("un compte existe déjà avec cet email".into())
        }
        other => other.into(),
    })?;

    let user = UserRow {
        id,
        email,
        password_hash: hash,
        display_name,
    };

    let tokens = issue_tokens(&state, &user).await?;
    Ok(HttpResponse::Created().json(tokens))
}

pub async fn logout(
    state: web::Data<AppState>,
    body: web::Json<RefreshRequest>,
) -> Result<HttpResponse, AppError> {
    let hash = hash_refresh(&body.refresh_token);
    sqlx::query("DELETE FROM refresh_tokens WHERE token_hash = $1")
        .bind(hash)
        .execute(&state.pool)
        .await?;
    Ok(HttpResponse::NoContent().finish())
}

#[derive(Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

pub async fn me(user: AuthUser) -> Result<HttpResponse, AppError> {
    Ok(HttpResponse::Ok().json(UserPublic {
        id: user.id,
        email: user.email,
        display_name: user.display_name,
    }))
}

pub async fn change_password(
    state: web::Data<AppState>,
    user: AuthUser,
    body: web::Json<ChangePasswordRequest>,
) -> Result<HttpResponse, AppError> {
    validate_password_strength(&body.new_password)?;

    let row = find_user_by_id(&state, user.id)
        .await?
        .ok_or_else(|| AppError::Unauthorized("session invalide".into()))?;

    if !verify_password(&body.current_password, &row.password_hash)? {
        return Err(AppError::BadRequest("mot de passe actuel incorrect".into()));
    }

    let hash = hash_password(&body.new_password)?;
    sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
        .bind(&hash)
        .bind(user.id)
        .execute(&state.pool)
        .await?;

    Ok(HttpResponse::NoContent().finish())
}

pub async fn refresh(
    state: web::Data<AppState>,
    body: web::Json<RefreshRequest>,
) -> Result<HttpResponse, AppError> {
    let hash = hash_refresh(&body.refresh_token);

    let mut tx = state.pool.begin().await?;

    let row = sqlx::query_as::<_, (Uuid, chrono::DateTime<Utc>, Uuid)>(
        "SELECT user_id, expires_at, family_id FROM refresh_tokens WHERE token_hash = $1 FOR UPDATE",
    )
    .bind(&hash)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((user_id, expires_at, family_id)) = row else {
        // Token déjà consommé → reuse : invalider toute la famille.
        if let Some(family_id) = sqlx::query_scalar::<_, Uuid>(
            "SELECT family_id FROM refresh_token_reuse WHERE token_hash = $1",
        )
        .bind(&hash)
        .fetch_optional(&mut *tx)
        .await?
        {
            sqlx::query("DELETE FROM refresh_tokens WHERE family_id = $1")
                .bind(family_id)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            return Err(AppError::Unauthorized(
                "session invalidée (réutilisation de refresh)".into(),
            ));
        }
        tx.commit().await?;
        return Err(AppError::Unauthorized("session invalide".into()));
    };

    sqlx::query("DELETE FROM refresh_tokens WHERE token_hash = $1")
        .bind(&hash)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO refresh_token_reuse (token_hash, user_id, family_id) VALUES ($1, $2, $3)
         ON CONFLICT (token_hash) DO NOTHING",
    )
    .bind(&hash)
    .bind(user_id)
    .bind(family_id)
    .execute(&mut *tx)
    .await?;

    if expires_at < Utc::now() {
        tx.commit().await?;
        return Err(AppError::Unauthorized("session expirée".into()));
    }

    let user = sqlx::query_as::<_, UserRow>(
        "SELECT id, email, password_hash, display_name FROM users WHERE id = $1",
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::Unauthorized("session invalide".into()))?;

    let access_token = issue_access_token(&state.jwt_secret, user.id)?;
    let refresh_raw = format!("{}.{}", Uuid::new_v4(), Uuid::new_v4());
    let refresh_hash = hash_refresh(&refresh_raw);
    let new_expires = Utc::now() + Duration::days(REFRESH_TTL_DAYS);

    sqlx::query(
        "INSERT INTO refresh_tokens (token_hash, user_id, expires_at, family_id) VALUES ($1, $2, $3, $4)",
    )
    .bind(&refresh_hash)
    .bind(user.id)
    .bind(new_expires)
    .bind(family_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(HttpResponse::Ok().json(TokenResponse {
        access_token,
        refresh_token: refresh_raw,
        token_type: "Bearer",
        expires_in: ACCESS_TTL_SECS,
        user: user_public(&user),
    }))
}
