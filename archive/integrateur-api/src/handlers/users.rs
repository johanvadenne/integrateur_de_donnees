//! Endpoints du profil courant et des sessions (T-023).

use actix_web::{web, HttpResponse};
use serde::Deserialize;

use crate::auth::extractor::AuthUser;
use crate::auth::password;
use crate::errors::AppError;
use crate::models::{SessionInfo, User, UserPublic};
use crate::AppState;

/// GET /api/users/me
pub async fn me(state: web::Data<AppState>, user: AuthUser) -> Result<HttpResponse, AppError> {
    let current = fetch_user(&state, user.0.sub).await?;
    Ok(HttpResponse::Ok().json(UserPublic::from(current)))
}

#[derive(Deserialize)]
pub struct UpdateMeRequest {
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub locale: Option<String>,
    pub theme: Option<String>,
}

/// PUT /api/users/me — mise à jour partielle du profil.
pub async fn update_me(
    state: web::Data<AppState>,
    user: AuthUser,
    body: web::Json<UpdateMeRequest>,
) -> Result<HttpResponse, AppError> {
    if let Some(locale) = &body.locale {
        if !matches!(locale.as_str(), "fr" | "en") {
            return Err(AppError::BadRequest("locale invalide (fr ou en)".into()));
        }
    }
    if let Some(theme) = &body.theme {
        if !matches!(theme.as_str(), "light" | "dark") {
            return Err(AppError::BadRequest(
                "thème invalide (light ou dark)".into(),
            ));
        }
    }

    let pool = state.pool()?;
    let updated: User = sqlx::query_as(
        "UPDATE users SET
            display_name = COALESCE($2, display_name),
            avatar_url   = COALESCE($3, avatar_url),
            locale       = COALESCE($4, locale),
            theme        = COALESCE($5, theme),
            updated_at   = now()
         WHERE id = $1
         RETURNING *",
    )
    .bind(user.0.sub)
    .bind(body.display_name.as_deref().map(str::trim))
    .bind(body.avatar_url.as_deref())
    .bind(body.locale.as_deref())
    .bind(body.theme.as_deref())
    .fetch_optional(pool)
    .await?
    .ok_or(AppError::Unauthorized)?;

    Ok(HttpResponse::Ok().json(UserPublic::from(updated)))
}

#[derive(Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

/// PUT /api/users/me/password — change le mot de passe et révoque
/// toutes les sessions (les clients doivent se reconnecter).
pub async fn change_password(
    state: web::Data<AppState>,
    user: AuthUser,
    body: web::Json<ChangePasswordRequest>,
) -> Result<HttpResponse, AppError> {
    let current = fetch_user(&state, user.0.sub).await?;
    let stored = current.password_hash.as_deref().ok_or_else(|| {
        AppError::BadRequest("ce compte utilise uniquement OAuth2, pas de mot de passe".into())
    })?;
    if !password::verify(&body.current_password, stored) {
        return Err(AppError::Unauthorized);
    }
    password::validate_strength(&body.new_password)?;

    let pool = state.pool()?;
    let new_hash = password::hash(&body.new_password)?;
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE users SET password_hash = $2, updated_at = now() WHERE id = $1")
        .bind(current.id)
        .bind(&new_hash)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(current.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok(HttpResponse::NoContent().finish())
}

/// GET /api/users/me/sessions
pub async fn sessions(
    state: web::Data<AppState>,
    user: AuthUser,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let sessions: Vec<SessionInfo> = sqlx::query_as(
        "SELECT id, ip, user_agent, created_at, expires_at
         FROM sessions WHERE user_id = $1 AND expires_at > now()
         ORDER BY created_at DESC",
    )
    .bind(user.0.sub)
    .fetch_all(pool)
    .await?;
    Ok(HttpResponse::Ok().json(sessions))
}

/// DELETE /api/users/me/sessions/{id}
pub async fn revoke_session(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<uuid::Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let result = sqlx::query("DELETE FROM sessions WHERE id = $1 AND user_id = $2")
        .bind(path.into_inner())
        .bind(user.0.sub)
        .execute(pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("session introuvable".into()));
    }
    Ok(HttpResponse::NoContent().finish())
}

async fn fetch_user(state: &AppState, id: uuid::Uuid) -> Result<User, AppError> {
    let pool = state.pool()?;
    sqlx::query_as("SELECT * FROM users WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(AppError::Unauthorized)
}
