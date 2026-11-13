//! Statistiques d'exécution par workspace (T-101) — viewer+.
//!
//! v1 : agrégats SQL à la volée sur `executions` (la table matérialisée
//! `stats_executions` de la spec est une optimisation à venir).
//! Filtre optionnel `template_id`, période `7d | 30d | 90d`.

use actix_web::{web, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::auth::extractor::AuthUser;
use crate::errors::AppError;
use crate::rbac::{self, WsRole};
use crate::AppState;

#[derive(Deserialize)]
pub struct StatsQuery {
    pub period: Option<String>,
    pub template_id: Option<Uuid>,
}

fn period_days(query: &StatsQuery) -> Result<i32, AppError> {
    match query.period.as_deref() {
        None | Some("30d") => Ok(30),
        Some("7d") => Ok(7),
        Some("90d") => Ok(90),
        Some(other) => Err(AppError::BadRequest(format!(
            "période inconnue : {other} (7d, 30d, 90d)"
        ))),
    }
}

/// Clause commune : exécutions du workspace sur la période.
/// $1 = ws_id, $2 = jours, $3 = template_id (nullable).
const FROM_SCOPE: &str = "FROM executions e
    JOIN templates t ON t.id = e.template_id
    JOIN projects p ON p.id = t.project_id
    WHERE p.workspace_id = $1
      AND e.created_at >= now() - ($2 || ' days')::interval
      AND ($3::uuid IS NULL OR e.template_id = $3)";

async fn check_access(state: &AppState, user: &AuthUser, ws_id: Uuid) -> Result<(), AppError> {
    let pool = state.pool()?;
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;
    Ok(())
}

/// GET /stats/executions — exécutions par jour et par statut.
pub async fn executions(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<StatsQuery>,
) -> Result<HttpResponse, AppError> {
    let ws_id = path.into_inner();
    check_access(&state, &user, ws_id).await?;
    let days = period_days(&query)?;

    let rows: Vec<(chrono::DateTime<chrono::Utc>, String, i64)> = sqlx::query_as(&format!(
        "SELECT date_trunc('day', e.created_at) AS jour, e.status, count(*)
         {FROM_SCOPE}
         GROUP BY 1, 2 ORDER BY 1"
    ))
    .bind(ws_id)
    .bind(days.to_string())
    .bind(query.template_id)
    .fetch_all(state.pool()?)
    .await?;

    let series: Vec<_> = rows
        .into_iter()
        .map(|(day, status, count)| json!({ "day": day.date_naive(), "status": status, "count": count }))
        .collect();
    Ok(HttpResponse::Ok().json(json!({ "period_days": days, "series": series })))
}

/// GET /stats/success-rate — répartition des statuts terminaux.
pub async fn success_rate(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<StatsQuery>,
) -> Result<HttpResponse, AppError> {
    let ws_id = path.into_inner();
    check_access(&state, &user, ws_id).await?;
    let days = period_days(&query)?;

    let rows: Vec<(String, i64)> = sqlx::query_as(&format!(
        "SELECT e.status, count(*) {FROM_SCOPE} GROUP BY 1"
    ))
    .bind(ws_id)
    .bind(days.to_string())
    .bind(query.template_id)
    .fetch_all(state.pool()?)
    .await?;

    let mut counts = serde_json::Map::new();
    let mut total = 0i64;
    for (status, count) in rows {
        total += count;
        counts.insert(status, json!(count));
    }
    Ok(HttpResponse::Ok().json(json!({
        "period_days": days,
        "total": total,
        "by_status": counts,
    })))
}

/// GET /stats/duration — durée moyenne/min/max par jour (exécutions réussies).
pub async fn duration(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<StatsQuery>,
) -> Result<HttpResponse, AppError> {
    let ws_id = path.into_inner();
    check_access(&state, &user, ws_id).await?;
    let days = period_days(&query)?;

    type DurationRow = (
        chrono::DateTime<chrono::Utc>,
        Option<f64>,
        Option<i64>,
        Option<i64>,
    );
    let rows: Vec<DurationRow> = sqlx::query_as(&format!(
        "SELECT date_trunc('day', e.created_at) AS jour,
                    avg(e.duration_ms)::float8, min(e.duration_ms), max(e.duration_ms)
             {FROM_SCOPE} AND e.status = 'success' AND e.duration_ms IS NOT NULL
             GROUP BY 1 ORDER BY 1"
    ))
    .bind(ws_id)
    .bind(days.to_string())
    .bind(query.template_id)
    .fetch_all(state.pool()?)
    .await?;

    let series: Vec<_> = rows
        .into_iter()
        .map(|(day, avg, min, max)| {
            json!({ "day": day.date_naive(), "avg_ms": avg, "min_ms": min, "max_ms": max })
        })
        .collect();
    Ok(HttpResponse::Ok().json(json!({ "period_days": days, "series": series })))
}

/// GET /stats/volume — lignes et octets traités par jour.
pub async fn volume(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<StatsQuery>,
) -> Result<HttpResponse, AppError> {
    let ws_id = path.into_inner();
    check_access(&state, &user, ws_id).await?;
    let days = period_days(&query)?;

    let rows: Vec<(chrono::DateTime<chrono::Utc>, Option<i64>, Option<i64>)> =
        sqlx::query_as(&format!(
            "SELECT date_trunc('day', e.created_at) AS jour,
                    sum(e.rows_processed), sum(e.bytes_processed)
             {FROM_SCOPE}
             GROUP BY 1 ORDER BY 1"
        ))
        .bind(ws_id)
        .bind(days.to_string())
        .bind(query.template_id)
        .fetch_all(state.pool()?)
        .await?;

    let series: Vec<_> = rows
        .into_iter()
        .map(|(day, rows, bytes)| {
            json!({ "day": day.date_naive(), "rows": rows.unwrap_or(0), "bytes": bytes.unwrap_or(0) })
        })
        .collect();
    Ok(HttpResponse::Ok().json(json!({ "period_days": days, "series": series })))
}

/// GET /stats/top-pipelines — pipelines les plus exécutés.
pub async fn top_pipelines(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<StatsQuery>,
) -> Result<HttpResponse, AppError> {
    let ws_id = path.into_inner();
    check_access(&state, &user, ws_id).await?;
    let days = period_days(&query)?;

    let rows: Vec<(Uuid, String, i64, i64)> = sqlx::query_as(&format!(
        "SELECT t.id, t.name, count(*),
                count(*) FILTER (WHERE e.status = 'error')
         {FROM_SCOPE}
         GROUP BY 1, 2 ORDER BY 3 DESC LIMIT 10"
    ))
    .bind(ws_id)
    .bind(days.to_string())
    .bind(query.template_id)
    .fetch_all(state.pool()?)
    .await?;

    let items: Vec<_> = rows
        .into_iter()
        .map(|(id, name, executions, errors)| {
            json!({ "template_id": id, "name": name, "executions": executions, "errors": errors })
        })
        .collect();
    Ok(HttpResponse::Ok().json(json!({ "period_days": days, "items": items })))
}

/// GET /stats/top-errors — messages d'erreur les plus fréquents.
pub async fn top_errors(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<StatsQuery>,
) -> Result<HttpResponse, AppError> {
    let ws_id = path.into_inner();
    check_access(&state, &user, ws_id).await?;
    let days = period_days(&query)?;

    let rows: Vec<(String, i64)> = sqlx::query_as(&format!(
        "SELECT left(e.error_message, 200), count(*)
         {FROM_SCOPE} AND e.status = 'error' AND e.error_message IS NOT NULL
         GROUP BY 1 ORDER BY 2 DESC LIMIT 10"
    ))
    .bind(ws_id)
    .bind(days.to_string())
    .bind(query.template_id)
    .fetch_all(state.pool()?)
    .await?;

    let items: Vec<_> = rows
        .into_iter()
        .map(|(message, count)| json!({ "message": message, "count": count }))
        .collect();
    Ok(HttpResponse::Ok().json(json!({ "period_days": days, "items": items })))
}
