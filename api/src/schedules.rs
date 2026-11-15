//! Planifications CRON (FT-38) — tick mémoire + start_run schedule.

use actix_web::{web, HttpResponse};
use chrono::{DateTime, Utc};
use cron::Schedule;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::str::FromStr;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

use crate::access::{require_read, require_write};
use crate::auth::AuthUser;
use crate::error::AppError;
use crate::executions;
use crate::orgs::require_member;
use crate::state::{AppState, ResourceKind};

fn parse_cron(expr: &str) -> Result<Schedule, AppError> {
    // cron crate expects 6–7 fields (sec min hour day month dow [year])
    let raw = expr.trim();
    let with_sec = if raw.split_whitespace().count() == 5 {
        format!("0 {raw}")
    } else {
        raw.to_string()
    };
    Schedule::from_str(&with_sec)
        .map_err(|e| AppError::BadRequest(format!("expression cron invalide : {e}")))
}

fn next_occurrence(expr: &str, after: DateTime<Utc>) -> Result<DateTime<Utc>, AppError> {
    let schedule = parse_cron(expr)?;
    schedule
        .after(&after)
        .next()
        .ok_or_else(|| AppError::BadRequest("pas de prochaine occurrence cron".into()))
}

async fn flow_folder_env(state: &AppState, flow_id: Uuid) -> Result<(Uuid, Uuid), AppError> {
    sqlx::query_as::<_, (Uuid, Uuid)>(
        r#"
        SELECT fl.folder_id, b.environment_id
        FROM flows fl
        JOIN folders f ON f.id = fl.folder_id
        JOIN projects p ON p.id = f.project_id
        JOIN branches b ON b.id = p.branch_id
        WHERE fl.id = $1
        "#,
    )
    .bind(flow_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("flux introuvable".into()))
}

async fn published_graph(pool: &PgPool, flow_id: Uuid) -> Result<(Uuid, Value, Uuid), AppError> {
    let row = sqlx::query_as::<_, (bool, Option<i32>, Value, Uuid, Uuid)>(
        r#"
        SELECT f.published, f.published_version, f.graph, f.created_by, b.environment_id
        FROM flows f
        JOIN folders fo ON fo.id = f.folder_id
        JOIN projects p ON p.id = fo.project_id
        JOIN branches b ON b.id = p.branch_id
        WHERE f.id = $1
        "#,
    )
    .bind(flow_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("flux introuvable".into()))?;
    let (published, published_version, draft, created_by, environment_id) = row;
    if !published {
        return Err(AppError::BadRequest("flux non publié".into()));
    }
    let graph = if let Some(ver) = published_version {
        sqlx::query_scalar::<_, Value>(
            "SELECT graph FROM flow_versions WHERE flow_id = $1 AND version = $2",
        )
        .bind(flow_id)
        .bind(ver)
        .fetch_optional(pool)
        .await?
        .unwrap_or(draft)
    } else {
        draft
    };
    Ok((environment_id, graph, created_by))
}

#[derive(Deserialize)]
pub struct UpsertSchedule {
    pub flow_id: Uuid,
    pub cron_expr: String,
    pub enabled: Option<bool>,
}

pub async fn upsert(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<UpsertSchedule>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    let _ = require_member(&state, environment_id, user.id).await?;
    let (folder_id, env_of_flow) = flow_folder_env(&state, body.flow_id).await?;
    if env_of_flow != environment_id {
        return Err(AppError::NotFound("flux introuvable".into()));
    }
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;

    let published: bool =
        sqlx::query_scalar("SELECT published FROM flows WHERE id = $1")
            .bind(body.flow_id)
            .fetch_one(&state.pool)
            .await?;
    if !published {
        return Err(AppError::BadRequest(
            "publiez le flux avant de planifier".into(),
        ));
    }

    let _ = parse_cron(&body.cron_expr)?;
    let now = Utc::now();
    let next = next_occurrence(&body.cron_expr, now)?;
    let enabled = body.enabled.unwrap_or(true);
    let id = Uuid::new_v4();

    let row_id = sqlx::query_scalar::<_, Uuid>(
        r#"
        INSERT INTO flow_schedules (
            id, flow_id, environment_id, cron_expr, enabled, next_run_at, created_by
        ) VALUES ($1, $2, $3, $4, $5, $6, $7)
        ON CONFLICT (flow_id) DO UPDATE SET
            cron_expr = EXCLUDED.cron_expr,
            enabled = EXCLUDED.enabled,
            next_run_at = EXCLUDED.next_run_at,
            created_by = EXCLUDED.created_by
        RETURNING id
        "#,
    )
    .bind(id)
    .bind(body.flow_id)
    .bind(environment_id)
    .bind(body.cron_expr.trim())
    .bind(enabled)
    .bind(next)
    .bind(user.id)
    .fetch_one(&state.pool)
    .await?;

    Ok(HttpResponse::Ok().json(json!({
        "id": row_id,
        "flow_id": body.flow_id,
        "cron_expr": body.cron_expr.trim(),
        "enabled": enabled,
        "next_run_at": next,
    })))
}

pub async fn get_for_flow(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, flow_id) = path.into_inner();
    let (folder_id, env_of_flow) = flow_folder_env(&state, flow_id).await?;
    if env_of_flow != environment_id {
        return Err(AppError::NotFound("flux introuvable".into()));
    }
    require_read(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;
    let row = sqlx::query_as::<_, (Uuid, String, bool, Option<DateTime<Utc>>, Option<DateTime<Utc>>)>(
        r#"
        SELECT id, cron_expr, enabled, next_run_at, last_run_at
        FROM flow_schedules
        WHERE flow_id = $1 AND environment_id = $2
        "#,
    )
    .bind(flow_id)
    .bind(environment_id)
    .fetch_optional(&state.pool)
    .await?;
    Ok(HttpResponse::Ok().json(json!({
        "schedule": row.map(|(id, cron_expr, enabled, next_run_at, last_run_at)| json!({
            "id": id,
            "cron_expr": cron_expr,
            "enabled": enabled,
            "next_run_at": next_run_at,
            "last_run_at": last_run_at,
        })),
    })))
}

pub async fn revoke(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, flow_id) = path.into_inner();
    let (folder_id, env_of_flow) = flow_folder_env(&state, flow_id).await?;
    if env_of_flow != environment_id {
        return Err(AppError::NotFound("flux introuvable".into()));
    }
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;
    sqlx::query("DELETE FROM flow_schedules WHERE flow_id = $1 AND environment_id = $2")
        .bind(flow_id)
        .bind(environment_id)
        .execute(&state.pool)
        .await?;
    Ok(HttpResponse::Ok().json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct ListSchedulesQuery {
    pub enabled: Option<bool>,
    pub flow_id: Option<Uuid>,
}

/// Liste les schedules d'un environnement (FT-46).
pub async fn list_for_environment(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<ListSchedulesQuery>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    require_member(&state, environment_id, user.id).await?;

    let rows = sqlx::query_as::<
        _,
        (
            Uuid,
            Uuid,
            String,
            String,
            bool,
            Option<DateTime<Utc>>,
            Option<DateTime<Utc>>,
        ),
    >(
        r#"
        SELECT s.id, s.flow_id, f.name, s.cron_expr, s.enabled, s.next_run_at, s.last_run_at
        FROM flow_schedules s
        JOIN flows f ON f.id = s.flow_id
        WHERE s.environment_id = $1
          AND ($2::bool IS NULL OR s.enabled = $2)
          AND ($3::uuid IS NULL OR s.flow_id = $3)
        ORDER BY s.next_run_at NULLS LAST, f.name
        "#,
    )
    .bind(environment_id)
    .bind(query.enabled)
    .bind(query.flow_id)
    .fetch_all(&state.pool)
    .await?;

    let schedules: Vec<Value> = rows
        .into_iter()
        .map(
            |(id, flow_id, flow_name, cron_expr, enabled, next_run_at, last_run_at)| {
                json!({
                    "id": id,
                    "flow_id": flow_id,
                    "flow_name": flow_name,
                    "cron_expr": cron_expr,
                    "enabled": enabled,
                    "next_run_at": next_run_at,
                    "last_run_at": last_run_at,
                })
            },
        )
        .collect();

    Ok(HttpResponse::Ok().json(json!({ "schedules": schedules })))
}

#[derive(Deserialize)]
pub struct PatchScheduleBody {
    pub enabled: Option<bool>,
}

/// Pause / reprise d'un schedule par id (FT-46).
pub async fn patch_schedule(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
    body: web::Json<PatchScheduleBody>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, schedule_id) = path.into_inner();
    let row = sqlx::query_as::<_, (Uuid, Uuid, String, bool)>(
        r#"
        SELECT s.flow_id, fl.folder_id, s.cron_expr, s.enabled
        FROM flow_schedules s
        JOIN flows fl ON fl.id = s.flow_id
        WHERE s.id = $1 AND s.environment_id = $2
        "#,
    )
    .bind(schedule_id)
    .bind(environment_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("schedule introuvable".into()))?;
    let (_flow_id, folder_id, cron_expr, _was_enabled) = row;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;

    let Some(enabled) = body.enabled else {
        return Err(AppError::BadRequest("enabled requis".into()));
    };
    let next = if enabled {
        Some(next_occurrence(&cron_expr, Utc::now())?)
    } else {
        None
    };
    sqlx::query(
        r#"
        UPDATE flow_schedules
        SET enabled = $2, next_run_at = COALESCE($3, next_run_at)
        WHERE id = $1 AND environment_id = $4
        "#,
    )
    .bind(schedule_id)
    .bind(enabled)
    .bind(next)
    .bind(environment_id)
    .execute(&state.pool)
    .await?;

    Ok(HttpResponse::Ok().json(json!({
        "ok": true,
        "id": schedule_id,
        "enabled": enabled,
        "next_run_at": next,
    })))
}

/// Suppression d'un schedule par id (FT-46).
pub async fn delete_schedule(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, schedule_id) = path.into_inner();
    let row = sqlx::query_as::<_, (Uuid,)>(
        r#"
        SELECT fl.folder_id
        FROM flow_schedules s
        JOIN flows fl ON fl.id = s.flow_id
        WHERE s.id = $1 AND s.environment_id = $2
        "#,
    )
    .bind(schedule_id)
    .bind(environment_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("schedule introuvable".into()))?;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        row.0,
    )
    .await?;
    sqlx::query("DELETE FROM flow_schedules WHERE id = $1 AND environment_id = $2")
        .bind(schedule_id)
        .bind(environment_id)
        .execute(&state.pool)
        .await?;
    Ok(HttpResponse::Ok().json(json!({ "ok": true })))
}

/// Boucle de tick démarrée depuis `main`.
pub fn spawn_ticker(state: AppState) {
    let running = Arc::new(AtomicBool::new(true));
    let _keep = running.clone();
    tokio::spawn(async move {
        let interval_secs: u64 = std::env::var("SCHEDULE_TICK_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(30);
        let mut interval = tokio::time::interval(Duration::from_secs(interval_secs));
        loop {
            interval.tick().await;
            if let Err(e) = tick_once(&state).await {
                eprintln!("schedule tick: {e}");
            }
        }
    });
}

async fn tick_once(state: &AppState) -> Result<(), AppError> {
    let now = Utc::now();
    let due = sqlx::query_as::<_, (Uuid, Uuid, Uuid, String)>(
        r#"
        SELECT id, flow_id, environment_id, cron_expr
        FROM flow_schedules
        WHERE enabled = true AND next_run_at IS NOT NULL AND next_run_at <= $1
        LIMIT 20
        "#,
    )
    .bind(now)
    .fetch_all(&state.pool)
    .await?;

    for (sched_id, flow_id, _env_id, cron_expr) in due {
        let (environment_id, graph, created_by) =
            match published_graph(&state.pool, flow_id).await {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("schedule {sched_id}: skip {e}");
                    let next = next_occurrence(&cron_expr, now).unwrap_or(now + chrono::Duration::hours(1));
                    let _ = sqlx::query(
                        "UPDATE flow_schedules SET next_run_at = $2 WHERE id = $1",
                    )
                    .bind(sched_id)
                    .bind(next)
                    .execute(&state.pool)
                    .await;
                    continue;
                }
            };

        let data = web::Data::new(state.clone());
        match executions::start_run(
            data,
            created_by,
            flow_id,
            environment_id,
            graph,
            "schedule",
        )
        .await
        {
            Ok(_) => {
                let next = next_occurrence(&cron_expr, now)?;
                sqlx::query(
                    r#"
                    UPDATE flow_schedules
                    SET last_run_at = $2, next_run_at = $3
                    WHERE id = $1
                    "#,
                )
                .bind(sched_id)
                .bind(now)
                .bind(next)
                .execute(&state.pool)
                .await?;
            }
            Err(e) => {
                eprintln!("schedule {sched_id} start_run: {e}");
                let next = next_occurrence(&cron_expr, now).unwrap_or(now + chrono::Duration::hours(1));
                let _ = sqlx::query(
                    "UPDATE flow_schedules SET next_run_at = $2 WHERE id = $1",
                )
                .bind(sched_id)
                .bind(next)
                .execute(&state.pool)
                .await;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cron_five_fields() {
        let n = next_occurrence("*/5 * * * *", Utc::now()).unwrap();
        assert!(n > Utc::now());
    }
}
