//! Types de planification réutilisables (retour test) : un nom + une
//! expression cron par workspace, proposés à la création d'une planification.

use actix_web::{web, HttpResponse};
use chrono::Utc;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::extractor::AuthUser;
use crate::errors::AppError;
use crate::rbac::{self, WsRole};
use crate::scheduler;
use crate::AppState;

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct SchedulePreset {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub expression: String,
    pub created_at: chrono::DateTime<Utc>,
}

const COLS: &str = "id, workspace_id, name, expression, created_at";

/// GET /api/workspaces/{id}/schedule-presets — viewer+.
pub async fn list(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;
    let presets: Vec<SchedulePreset> = sqlx::query_as(&format!(
        "SELECT {COLS} FROM schedule_presets WHERE workspace_id = $1 ORDER BY name"
    ))
    .bind(ws_id)
    .fetch_all(pool)
    .await?;
    Ok(HttpResponse::Ok().json(presets))
}

#[derive(Deserialize)]
pub struct CreatePresetRequest {
    pub name: String,
    pub expression: String,
}

/// POST /api/workspaces/{id}/schedule-presets — editor+.
pub async fn create(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreatePresetRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Editor).await?;
    let name = crate::handlers::orgs::non_empty(&body.name, "nom")?;
    scheduler::next_cron_occurrence(&body.expression, Utc::now()).map_err(AppError::BadRequest)?;

    let preset: SchedulePreset = sqlx::query_as(&format!(
        "INSERT INTO schedule_presets (workspace_id, name, expression, created_by)
         VALUES ($1, $2, $3, $4) RETURNING {COLS}"
    ))
    .bind(ws_id)
    .bind(&name)
    .bind(body.expression.trim())
    .bind(user.0.sub)
    .fetch_one(pool)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            AppError::Conflict("un type de planification porte déjà ce nom".into())
        }
        _ => AppError::from(e),
    })?;
    Ok(HttpResponse::Created().json(preset))
}

/// DELETE /api/workspaces/{id}/schedule-presets/{preset_id} — editor+.
pub async fn delete(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (ws_id, preset_id) = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Editor).await?;
    let deleted =
        sqlx::query("DELETE FROM schedule_presets WHERE id = $1 AND workspace_id = $2")
            .bind(preset_id)
            .bind(ws_id)
            .execute(pool)
            .await?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("type de planification introuvable".into()));
    }
    Ok(HttpResponse::NoContent().finish())
}
