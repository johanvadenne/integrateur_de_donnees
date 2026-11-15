//! Exécutions persistées — liste, détail, logs, cancel (FT-07).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use actix_web::{web, HttpResponse};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as JsonValue};
use uuid::Uuid;

use crate::access::{require_read, require_write, resource_access};
use crate::auth::AuthUser;
use crate::error::AppError;
use crate::orgs::is_admin;
use crate::runner::{self, LogTree};
use crate::state::{AppState, ResourceKind};

pub const MAX_EVENTS_PER_EXECUTION: usize = 5_000;

/// Préfixe stable pour campagnes FT-15 (matching `error_summary`).
fn classify_error_summary(raw: &str) -> String {
    let lower = raw.to_lowercase();
    // Préfixes façade script_runtime (`filtre :` / `script :`) en premier.
    // Éviter le piège « javascript ».contains(« script »).
    let code = if lower.starts_with("script :")
        || lower.contains("erreur script")
        || lower.contains("sandbox")
        || lower.contains("script row")
        || lower.contains("script batch")
    {
        "E_SCRIPT"
    } else if lower.starts_with("filtre :")
        || lower.contains("filtre")
        || lower.contains("expression")
        || lower.contains("if/else")
        || lower.contains("caractère inattendu")
    {
        "E_EXPR"
    } else if lower.contains("assignation")
        || lower.contains("mapping")
        || lower.contains("mappings")
    {
        "E_MAP"
    } else if lower.contains("flux vide")
        || lower.contains("aucune liaison")
        || lower.contains("aucune cible")
        || lower.contains("nœud sans")
    {
        "E_GRAPH"
    } else if lower.contains("connexion")
        || lower.contains("connection")
        || lower.contains("connection_id")
        || lower.contains("connecteur")
    {
        "E_CONN"
    } else if lower.contains("join")
        || lower.contains("clé gauche")
        || lower.contains("clé droite")
        || lower.contains("cle gauche")
        || lower.contains("cle droite")
        || lower.contains("entrées left")
    {
        "E_JOIN"
    } else if lower.contains("fichier")
        || lower.contains("chemin")
        || lower.contains("path ")
        || lower.contains("i/o")
        || (lower.contains("introuvable")
            && (lower.contains("fichier") || lower.contains("path") || lower.contains("chemin")))
        || lower.contains("écriture")
        || lower.contains("ecriture")
    {
        "E_IO"
    } else if lower.contains("tronqu") || lower.contains("timeout") || lower.contains("limite") {
        "E_LIMIT"
    } else {
        // sort / switch / aggregate config, etc.
        "E_FAIL"
    };
    format!("{code}: {raw}")
}

#[derive(Serialize)]
pub struct RunAccepted {
    pub id: Uuid,
    pub status: String,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct ExecutionListItem {
    pub id: Uuid,
    pub flow_id: Uuid,
    pub flow_name: String,
    pub status: String,
    pub trigger: String,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub error_summary: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_by_name: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct ExecutionDetail {
    pub id: Uuid,
    pub flow_id: Uuid,
    pub flow_name: String,
    pub environment_id: Uuid,
    pub status: String,
    pub trigger: String,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub error_summary: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_by_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub rows_read: i32,
    pub rows_written: i32,
    pub params: JsonValue,
    pub graph: JsonValue,
    pub schema_drift: Option<JsonValue>,
}

#[derive(Deserialize)]
pub struct ListQuery {
    pub environment_id: Option<Uuid>,
    pub flow_id: Option<Uuid>,
    pub status: Option<String>,
    pub trigger: Option<String>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}

#[derive(Serialize)]
pub struct ListResponse {
    pub items: Vec<ExecutionListItem>,
    pub next_cursor: Option<String>,
}

fn register_cancel_flag(state: &AppState, id: Uuid) -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    if let Ok(mut map) = state.cancel_flags.lock() {
        map.insert(id, Arc::clone(&flag));
    }
    flag
}

fn take_cancel_flag(state: &AppState, id: Uuid) {
    if let Ok(mut map) = state.cancel_flags.lock() {
        map.remove(&id);
    }
    if let Ok(mut map) = state.active_evals.lock() {
        map.remove(&id);
    }
}

fn signal_cancel(state: &AppState, id: Uuid) -> bool {
    if let Ok(map) = state.cancel_flags.lock() {
        if let Some(flag) = map.get(&id) {
            flag.store(true, Ordering::SeqCst);
            return true;
        }
    }
    false
}

fn take_active_eval_id(state: &AppState, id: Uuid) -> Option<String> {
    state
        .active_evals
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&id))
}

async fn cancel_active_engine_eval(state: &AppState, id: Uuid) {
    let Some(eval_id) = take_active_eval_id(state, id) else {
        return;
    };
    if eval_id.is_empty() {
        return;
    }
    match crate::engine_client::EngineClient::from_env() {
        Ok(client) => {
            if let Err(e) = client.cancel_eval(&eval_id).await {
                eprintln!("execution {id} cancel_eval {eval_id}: {e}");
            }
        }
        Err(e) => eprintln!("execution {id} cancel_eval client: {e}"),
    }
}

async fn flow_folder_env(
    state: &AppState,
    flow_id: Uuid,
) -> Result<(Uuid, Uuid), AppError> {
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

async fn execution_access_context(
    state: &AppState,
    execution_id: Uuid,
) -> Result<(Uuid, Uuid, Uuid), AppError> {
    // folder_id, environment_id, flow_id
    sqlx::query_as::<_, (Uuid, Uuid, Uuid)>(
        r#"
        SELECT fl.folder_id, e.environment_id, e.flow_id
        FROM executions e
        JOIN flows fl ON fl.id = e.flow_id
        WHERE e.id = $1
        "#,
    )
    .bind(execution_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("exécution introuvable".into()))
}

fn truncate_log_tree(mut tree: LogTree) -> LogTree {
    let mut count = 0usize;
    for node in &mut tree.nodes {
        if count >= MAX_EVENTS_PER_EXECUTION {
            node.events.clear();
            continue;
        }
        let room = MAX_EVENTS_PER_EXECUTION - count;
        if node.events.len() > room {
            node.events.truncate(room);
            node.events.push(runner::LogEvent {
                at: Utc::now(),
                level: "warn".into(),
                message: "logs tronqués (borne FT-07)".into(),
            });
        }
        count += node.events.len();
    }
    tree
}

/// Démarre un run : insert `queued`, répond `{id,status}`, exécute en tâche de fond.
pub async fn start_run(
    state: web::Data<AppState>,
    user_id: Uuid,
    flow_id: Uuid,
    environment_id: Uuid,
    graph: JsonValue,
    trigger: &str,
) -> Result<RunAccepted, AppError> {
    let id = Uuid::new_v4();
    sqlx::query(
        r#"
        INSERT INTO executions (
            id, flow_id, environment_id, status, trigger, created_by, params
        ) VALUES ($1, $2, $3, 'queued', $4, $5, '{}'::jsonb)
        "#,
    )
    .bind(id)
    .bind(flow_id)
    .bind(environment_id)
    .bind(trigger)
    .bind(user_id)
    .execute(&state.pool)
    .await?;

    let cancel = register_cancel_flag(&state, id);
    let worker_state = state.get_ref().clone();
    let graph_clone = graph;

    tokio::spawn(async move {
        if let Err(err) = run_worker(worker_state, id, environment_id, graph_clone, cancel).await {
            eprintln!("execution {id} worker error: {err}");
        }
    });

    Ok(RunAccepted {
        id,
        status: "queued".into(),
    })
}

async fn run_worker(
    state: AppState,
    execution_id: Uuid,
    environment_id: Uuid,
    graph: JsonValue,
    cancel: Arc<AtomicBool>,
) -> Result<(), AppError> {
    let started = Utc::now();
    let updated = sqlx::query(
        r#"
        UPDATE executions
        SET status = 'running', started_at = $2
        WHERE id = $1 AND status = 'queued'
        "#,
    )
    .bind(execution_id)
    .bind(started)
    .execute(&state.pool)
    .await?;

    if updated.rows_affected() == 0 {
        take_cancel_flag(&state, execution_id);
        return Ok(());
    }

    if cancel.load(Ordering::SeqCst) {
        finalize_cancelled(&state, execution_id, LogTree { nodes: vec![] }).await?;
        take_cancel_flag(&state, execution_id);
        return Ok(());
    }

    let outcome = runner::run_graph_traced(
        &state,
        environment_id,
        &graph,
        Some(execution_id),
        Some(cancel.clone()),
    )
    .await;

    match outcome {
        Ok((result, tree, drift)) => {
            if cancel.load(Ordering::SeqCst) {
                finalize_cancelled(&state, execution_id, truncate_log_tree(tree)).await?;
            } else {
                let tree = truncate_log_tree(tree);
                let finished = Utc::now();
                let drift_json = drift.as_ref().map(|d| {
                    json!({
                        "added": d.added,
                        "removed": d.removed,
                    })
                });
                sqlx::query(
                    r#"
                    UPDATE executions
                    SET status = 'succeeded',
                        finished_at = $2,
                        error_summary = NULL,
                        log_tree = $3,
                        rows_read = $4,
                        rows_written = $5,
                        schema_drift = $6
                    WHERE id = $1 AND status = 'running'
                    "#,
                )
                .bind(execution_id)
                .bind(finished)
                .bind(json!({
                    "nodes": tree.nodes,
                }))
                .bind(result.rows_read as i32)
                .bind(result.rows_written as i32)
                .bind(drift_json)
                .execute(&state.pool)
                .await?;
            }
        }
        Err(AppError::Cancelled) => {
            let tree = LogTree { nodes: vec![] };
            finalize_cancelled(&state, execution_id, tree).await?;
        }
        Err(err) => {
            let raw = err.to_string();
            let summary = classify_error_summary(&raw);
            let finished = Utc::now();
            let tree = truncate_log_tree(LogTree {
                nodes: vec![runner::NodeLog {
                    node_id: "_run".into(),
                    node_type: "pipeline".into(),
                    label: "Exécution".into(),
                    status: "failed".into(),
                    events: vec![runner::LogEvent {
                        at: finished,
                        level: "error".into(),
                        message: summary.clone(),
                    }],
                }],
            });
            sqlx::query(
                r#"
                UPDATE executions
                SET status = 'failed',
                    finished_at = $2,
                    error_summary = $3,
                    log_tree = $4
                WHERE id = $1 AND status IN ('queued', 'running')
                "#,
            )
            .bind(execution_id)
            .bind(finished)
            .bind(&summary)
            .bind(json!({ "nodes": tree.nodes }))
            .execute(&state.pool)
            .await?;

            // FT-76 — alerte best-effort
            let flow_name = sqlx::query_scalar::<_, String>(
                r#"
                SELECT fl.name FROM executions e
                JOIN flows fl ON fl.id = e.flow_id
                WHERE e.id = $1
                "#,
            )
            .bind(execution_id)
            .fetch_optional(&state.pool)
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| "flux".into());
            let _ = crate::alerts::notify_failure(
                &state,
                environment_id,
                execution_id,
                &flow_name,
                &summary,
            )
            .await;
        }
    }

    take_cancel_flag(&state, execution_id);
    Ok(())
}

async fn finalize_cancelled(
    state: &AppState,
    execution_id: Uuid,
    tree: LogTree,
) -> Result<(), AppError> {
    let finished = Utc::now();
    sqlx::query(
        r#"
        UPDATE executions
        SET status = 'cancelled',
            finished_at = $2,
            error_summary = 'exécution annulée',
            log_tree = $3
        WHERE id = $1 AND status IN ('queued', 'running')
        "#,
    )
    .bind(execution_id)
    .bind(finished)
    .bind(json!({ "nodes": tree.nodes }))
    .execute(&state.pool)
    .await?;
    Ok(())
}

pub async fn list_executions(
    state: web::Data<AppState>,
    user: AuthUser,
    query: web::Query<ListQuery>,
) -> Result<HttpResponse, AppError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let fetch = limit + 1;

    let (environment_id, flow_id) = match (query.environment_id, query.flow_id) {
        (Some(env), flow) => (env, flow),
        (None, Some(flow)) => {
            let (_folder, env) = flow_folder_env(&state, flow).await?;
            (env, Some(flow))
        }
        (None, None) => {
            return Err(AppError::BadRequest(
                "environment_id ou flow_id requis".into(),
            ));
        }
    };

    crate::orgs::require_member(&state, environment_id, user.id).await?;

    let cursor_created: Option<DateTime<Utc>> = query
        .cursor
        .as_ref()
        .and_then(|c| DateTime::parse_from_rfc3339(c).ok())
        .map(|d| d.with_timezone(&Utc));

    let status = query.status.clone();
    let trigger = query.trigger.clone();

    let rows = sqlx::query_as::<_, ExecutionListItem>(
        r#"
        SELECT e.id, e.flow_id, fl.name AS flow_name, e.status, e.trigger,
               e.started_at, e.finished_at, e.error_summary, e.created_by,
               u.display_name AS created_by_name, e.created_at
        FROM executions e
        JOIN flows fl ON fl.id = e.flow_id
        JOIN folders f ON f.id = fl.folder_id
        LEFT JOIN users u ON u.id = e.created_by
        WHERE e.environment_id = $1
          AND ($2::uuid IS NULL OR e.flow_id = $2)
          AND ($3::text IS NULL OR e.status = $3)
          AND ($4::text IS NULL OR e.trigger = $4)
          AND ($5::timestamptz IS NULL OR e.created_at >= $5)
          AND ($6::timestamptz IS NULL OR e.created_at <= $6)
          AND ($7::timestamptz IS NULL OR e.created_at < $7)
        ORDER BY e.created_at DESC
        LIMIT $8
        "#,
    )
    .bind(environment_id)
    .bind(flow_id)
    .bind(status.as_deref())
    .bind(trigger.as_deref())
    .bind(query.from)
    .bind(query.to)
    .bind(cursor_created)
    .bind(fetch)
    .fetch_all(&state.pool)
    .await?;

    let role = crate::orgs::require_member(&state, environment_id, user.id).await?;
    let mut filtered = Vec::new();
    for item in rows {
        if is_admin(&role) {
            filtered.push(item);
            continue;
        }
        let (folder_id, _) = flow_folder_env(&state, item.flow_id).await?;
        let access = resource_access(
            &state,
            environment_id,
            user.id,
            ResourceKind::Folder,
            folder_id,
        )
        .await?;
        if access.can_read {
            filtered.push(item);
        }
    }

    let next_cursor = if filtered.len() as i64 > limit {
        filtered.pop();
        filtered
            .last()
            .map(|i| i.created_at.to_rfc3339())
    } else {
        None
    };

    // Re-trim after RBAC filter to limit
    let items: Vec<_> = filtered.into_iter().take(limit as usize).collect();
    let next_cursor = next_cursor.or_else(|| {
        if items.len() as i64 >= limit {
            items.last().map(|i| i.created_at.to_rfc3339())
        } else {
            None
        }
    });

    Ok(HttpResponse::Ok().json(ListResponse {
        items,
        next_cursor,
    }))
}

pub async fn get_execution(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let id = path.into_inner();
    let (folder_id, environment_id, _flow_id) = execution_access_context(&state, id).await?;
    require_read(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;

    let row = sqlx::query_as::<_, ExecutionDetail>(
        r#"
        SELECT e.id, e.flow_id, fl.name AS flow_name, e.environment_id, e.status, e.trigger,
               e.started_at, e.finished_at, e.error_summary, e.created_by,
               u.display_name AS created_by_name, e.created_at,
               e.rows_read, e.rows_written, e.params, fl.graph, e.schema_drift
        FROM executions e
        JOIN flows fl ON fl.id = e.flow_id
        LEFT JOIN users u ON u.id = e.created_by
        WHERE e.id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("exécution introuvable".into()))?;

    Ok(HttpResponse::Ok().json(row))
}

pub async fn get_execution_logs(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let id = path.into_inner();
    let (folder_id, environment_id, _) = execution_access_context(&state, id).await?;
    require_read(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;

    let row = sqlx::query_as::<_, (String, Option<String>, JsonValue)>(
        r#"
        SELECT status, error_summary, log_tree
        FROM executions WHERE id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("exécution introuvable".into()))?;

    let (status, error_summary, log_tree) = row;
    let nodes = log_tree
        .get("nodes")
        .cloned()
        .unwrap_or_else(|| json!([]));

    Ok(HttpResponse::Ok().json(json!({
        "execution_id": id,
        "status": status,
        "error_summary": error_summary,
        "nodes": nodes,
    })))
}

pub async fn cancel_execution(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let id = path.into_inner();
    let (folder_id, environment_id, _) = execution_access_context(&state, id).await?;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;

    let status: Option<String> = sqlx::query_scalar("SELECT status FROM executions WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?;

    let Some(status) = status else {
        return Err(AppError::NotFound("exécution introuvable".into()));
    };

    if status != "queued" && status != "running" {
        return Err(AppError::Conflict(format!(
            "annulation impossible (statut {status})"
        )));
    }

    // Signal coopératif + cancel_eval mid-WASM. Pour `running`, le worker
    // finalise (log_tree) — on ne marque cancelled ici que si encore `queued`.
    signal_cancel(&state, id);
    cancel_active_engine_eval(&state, id).await;

    let finished = Utc::now();
    sqlx::query(
        r#"
        UPDATE executions
        SET status = 'cancelled',
            finished_at = COALESCE(finished_at, $2),
            error_summary = COALESCE(error_summary, 'exécution annulée')
        WHERE id = $1 AND status = 'queued'
        "#,
    )
    .bind(id)
    .bind(finished)
    .execute(&state.pool)
    .await?;

    let out_status = if status == "queued" {
        "cancelled"
    } else {
        // running : worker finalisera en cancelled (+ log_tree)
        "running"
    };
    Ok(HttpResponse::Ok().json(json!({
        "id": id,
        "status": out_status,
    })))
}
