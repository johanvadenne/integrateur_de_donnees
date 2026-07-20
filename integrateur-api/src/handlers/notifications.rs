//! Notifications : configuration par template (T-103) et inbox in-app (T-104).

use actix_web::{web, HttpResponse};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::extractor::AuthUser;
use crate::errors::AppError;
use crate::rbac::{self, WsRole};
use crate::AppState;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct NotificationConfig {
    pub id: Uuid,
    pub template_id: Uuid,
    pub event_type: String,
    pub channels: Value,
    pub config: Value,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Deserialize)]
pub struct UpsertNotificationRequest {
    pub event_type: String,
    pub channels: Vec<String>,
    #[serde(default)]
    pub config: Value,
    pub enabled: Option<bool>,
}

fn validate(body: &UpsertNotificationRequest) -> Result<(), AppError> {
    if !matches!(
        body.event_type.as_str(),
        "execution.success" | "execution.failure"
    ) {
        return Err(AppError::BadRequest(
            "event_type : execution.success ou execution.failure".into(),
        ));
    }
    if body.channels.is_empty() {
        return Err(AppError::BadRequest("channels : au moins un canal".into()));
    }
    for channel in &body.channels {
        match channel.as_str() {
            "in_app" => {}
            "email" => {
                let ok = body
                    .config
                    .pointer("/email/to")
                    .and_then(Value::as_array)
                    .is_some_and(|a| !a.is_empty());
                if !ok {
                    return Err(AppError::BadRequest(
                        "email : config.email.to (liste de destinataires) requis".into(),
                    ));
                }
            }
            "webhook" => {
                let ok = body
                    .config
                    .pointer("/webhook/url")
                    .and_then(Value::as_str)
                    .is_some_and(|u| u.starts_with("http://") || u.starts_with("https://"));
                if !ok {
                    return Err(AppError::BadRequest(
                        "webhook : config.webhook.url (http/https) requise".into(),
                    ));
                }
            }
            other => {
                return Err(AppError::BadRequest(format!(
                    "canal inconnu : {other} (in_app, email, webhook — Slack/Discord/SMS post-MVP)"
                )));
            }
        }
    }
    Ok(())
}

/// POST /api/templates/{id}/notifications — editor+.
pub async fn create(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<UpsertNotificationRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Editor).await?;
    validate(&body)?;

    let created: NotificationConfig = sqlx::query_as(
        "INSERT INTO notifications_config
            (template_id, event_type, channels, config, enabled, created_by)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id, template_id, event_type, channels, config, enabled, created_at",
    )
    .bind(template_id)
    .bind(&body.event_type)
    .bind(json!(body.channels))
    .bind(&body.config)
    .bind(body.enabled.unwrap_or(true))
    .bind(user.0.sub)
    .fetch_one(pool)
    .await?;
    Ok(HttpResponse::Created().json(created))
}

/// GET /api/templates/{id}/notifications — viewer+.
pub async fn list(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Viewer).await?;

    let items: Vec<NotificationConfig> = sqlx::query_as(
        "SELECT id, template_id, event_type, channels, config, enabled, created_at
         FROM notifications_config WHERE template_id = $1 ORDER BY created_at",
    )
    .bind(template_id)
    .fetch_all(pool)
    .await?;
    Ok(HttpResponse::Ok().json(items))
}

/// PUT /api/templates/{id}/notifications/{nid} — editor+.
pub async fn update(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
    body: web::Json<UpsertNotificationRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (template_id, notification_id) = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Editor).await?;
    validate(&body)?;

    let updated: Option<NotificationConfig> = sqlx::query_as(
        "UPDATE notifications_config SET
            event_type = $3, channels = $4, config = $5,
            enabled = COALESCE($6, enabled), updated_at = now()
         WHERE id = $1 AND template_id = $2
         RETURNING id, template_id, event_type, channels, config, enabled, created_at",
    )
    .bind(notification_id)
    .bind(template_id)
    .bind(&body.event_type)
    .bind(json!(body.channels))
    .bind(&body.config)
    .bind(body.enabled)
    .fetch_optional(pool)
    .await?;
    let updated = updated.ok_or_else(|| AppError::NotFound("configuration introuvable".into()))?;
    Ok(HttpResponse::Ok().json(updated))
}

/// DELETE /api/templates/{id}/notifications/{nid} — editor+.
pub async fn delete(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (template_id, notification_id) = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Editor).await?;

    let deleted =
        sqlx::query("DELETE FROM notifications_config WHERE id = $1 AND template_id = $2")
            .bind(notification_id)
            .bind(template_id)
            .execute(pool)
            .await?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("configuration introuvable".into()));
    }
    Ok(HttpResponse::NoContent().finish())
}

// ---------------------------------------------------------------------------
// Inbox in-app (T-104)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct InboxItem {
    pub id: Uuid,
    pub kind: String,
    pub title: String,
    pub message: String,
    pub link: Option<String>,
    pub read: bool,
    pub created_at: DateTime<Utc>,
}

/// GET /api/notifications — les 20 dernières + compteur de non-lues.
pub async fn inbox(state: web::Data<AppState>, user: AuthUser) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let items: Vec<InboxItem> = sqlx::query_as(
        "SELECT id, kind, title, message, link, read, created_at
         FROM notifications_inbox WHERE user_id = $1
         ORDER BY created_at DESC LIMIT 20",
    )
    .bind(user.0.sub)
    .fetch_all(pool)
    .await?;
    let (unread,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM notifications_inbox WHERE user_id = $1 AND NOT read")
            .bind(user.0.sub)
            .fetch_one(pool)
            .await?;
    Ok(HttpResponse::Ok().json(json!({ "items": items, "unread": unread })))
}

/// PUT /api/notifications/{id}/read
pub async fn mark_read(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    sqlx::query("UPDATE notifications_inbox SET read = true WHERE id = $1 AND user_id = $2")
        .bind(path.into_inner())
        .bind(user.0.sub)
        .execute(pool)
        .await?;
    Ok(HttpResponse::NoContent().finish())
}

/// PUT /api/notifications/read-all
pub async fn mark_all_read(
    state: web::Data<AppState>,
    user: AuthUser,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    sqlx::query("UPDATE notifications_inbox SET read = true WHERE user_id = $1 AND NOT read")
        .bind(user.0.sub)
        .execute(pool)
        .await?;
    Ok(HttpResponse::NoContent().finish())
}
