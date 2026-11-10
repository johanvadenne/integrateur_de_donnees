//! Endpoints d'exécution (T-042/T-098) : soumission asynchrone, statut,
//! historique, logs, annulation.

use std::collections::HashMap;

use actix_web::{web, HttpResponse};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::extractor::AuthUser;
use crate::errors::AppError;
use crate::executor;
use crate::grpc::proto;
use crate::models::Execution;
use crate::rbac::{self, WsRole};
use crate::repository::{Page, PageParams};
use crate::AppState;

#[derive(Deserialize, Default)]
pub struct ExecuteBody {
    #[serde(default)]
    pub variables: HashMap<String, Value>,
    pub mode: Option<String>,
    /// Version à exécuter (défaut : dernière)
    pub version: Option<i32>,
    /// Exécution partielle : s'arrêter à ce nœud (ancêtres + lui).
    pub target_node_id: Option<String>,
    /// Avec `target_node_id` : lignes injectées en entrée → SEUL le nœud
    /// cible s'exécute (jeu de données personnalisé ou mémorisé).
    pub target_input: Option<Value>,
    /// Mode test (retour test 04) : écritures simulées (pas de modification).
    #[serde(default)]
    pub dry_run: bool,
    /// Verbosité des logs : 0 normal, 1 détaillé, 2 max.
    #[serde(default)]
    pub verbosity: u32,
}

/// POST /api/templates/{id}/execute — editor+. Retourne immédiatement (T-042).
pub async fn execute(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: Option<web::Json<ExecuteBody>>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    let body = body.map(|b| b.into_inner()).unwrap_or_default();
    // SB1 : exécution = données/credentials → membership workspace, pas ACL seule.
    // Routes: POST /api/templates/{id}/execute. Tables: user_workspaces.
    // Instruction user: « ok tu peux maintenant continuer ».
    rbac::require_template_ws(pool, template_id, user.0.sub, WsRole::Editor).await?;

    let mode = match body.mode.as_deref() {
        None | Some("dev") => "dev",
        Some("prod") => "prod",
        Some(other) => return Err(AppError::BadRequest(format!("mode inconnu : {other}"))),
    };

    let target = match &body.target_node_id {
        Some(node_id) if !node_id.trim().is_empty() => {
            let input_json = match &body.target_input {
                Some(Value::Array(rows)) => Some(Value::Array(rows.clone()).to_string()),
                Some(_) => {
                    return Err(AppError::BadRequest(
                        "target_input : tableau JSON de lignes attendu".into(),
                    ))
                }
                None => None,
            };
            Some(executor::NodeTarget {
                node_id: node_id.trim().to_string(),
                input_json,
            })
        }
        _ => None,
    };
    // Un test (dry-run et/ou verbeux) est tracé comme tel dans l'historique.
    let is_test = body.dry_run || body.verbosity > 0;
    let trigger_type = if is_test {
        "test"
    } else if target.is_some() {
        "node"
    } else {
        "manual"
    };

    let execution_id = executor::start_execution(
        &state,
        template_id,
        Some(user.0.sub),
        trigger_type,
        mode,
        executor::ExecOptions {
            version: body.version,
            variables: executor::variables_to_strings(&body.variables),
            target,
            dry_run: body.dry_run,
            verbosity: body.verbosity.min(2),
        },
    )
    .await?;

    Ok(HttpResponse::Accepted().json(json!({
        "execution_id": execution_id,
        "status": "queued",
    })))
}

/// GET /api/executions/{id} — viewer+.
pub async fn get(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let execution = load_authorized(&state, user, path.into_inner()).await?;
    let _ = pool;
    Ok(HttpResponse::Ok().json(execution))
}

/// GET /api/templates/{id}/executions — viewer+, historique paginé.
pub async fn list(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<PageParams>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Viewer).await?;

    let (total,): (i64,) = sqlx::query_as("SELECT count(*) FROM executions WHERE template_id = $1")
        .bind(template_id)
        .fetch_one(pool)
        .await?;
    let items: Vec<Execution> = sqlx::query_as(
        "SELECT id, template_id, version_number, user_id, trigger_type, mode, status,
                started_at, finished_at, duration_ms, rows_processed, bytes_processed,
                error_message, created_at
         FROM executions WHERE template_id = $1
         ORDER BY created_at DESC LIMIT $2 OFFSET $3",
    )
    .bind(template_id)
    .bind(query.limit())
    .bind(query.offset())
    .fetch_all(pool)
    .await?;

    Ok(HttpResponse::Ok().json(Page::new(items, total, &query)))
}

#[derive(Deserialize)]
pub struct WorkspaceExecutionsQuery {
    // Champs explicites : serde(flatten) casse les nombres en query string
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub status: Option<String>,
    pub trigger_type: Option<String>,
}

/// GET /api/workspaces/{id}/executions — viewer+. Historique du workspace
/// avec filtres statut/déclencheur (T-100).
pub async fn list_workspace(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<WorkspaceExecutionsQuery>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;
    let pagination = PageParams {
        page: query.page.unwrap_or(1),
        per_page: query.per_page.unwrap_or(20),
    };

    const SCOPE: &str = "FROM executions e
        JOIN templates t ON t.id = e.template_id
        JOIN projects p ON p.id = t.project_id
        WHERE p.workspace_id = $1
          AND ($2::text IS NULL OR e.status = $2)
          AND ($3::text IS NULL OR e.trigger_type = $3)";

    let (total,): (i64,) = sqlx::query_as(&format!("SELECT count(*) {SCOPE}"))
        .bind(ws_id)
        .bind(&query.status)
        .bind(&query.trigger_type)
        .fetch_one(pool)
        .await?;

    let rows: Vec<(Value,)> = sqlx::query_as(&format!(
        "SELECT to_jsonb(x) FROM (
            SELECT e.id, e.template_id, t.name AS template_name, e.version_number,
                   e.trigger_type, e.mode, e.status, e.started_at, e.finished_at,
                   e.duration_ms, e.rows_processed, e.error_message, e.created_at
            {SCOPE}
            ORDER BY e.created_at DESC LIMIT $4 OFFSET $5
        ) x"
    ))
    .bind(ws_id)
    .bind(&query.status)
    .bind(&query.trigger_type)
    .bind(pagination.limit())
    .bind(pagination.offset())
    .fetch_all(pool)
    .await?;

    let items: Vec<Value> = rows.into_iter().map(|(v,)| v).collect();
    Ok(HttpResponse::Ok().json(Page::new(items, total, &pagination)))
}

#[derive(Deserialize)]
pub struct LogsQuery {
    #[serde(default)]
    pub offset: usize,
    pub limit: Option<usize>,
}

/// GET /api/executions/{id}/logs — viewer+. Contenu JSONL paginé (T-098).
pub async fn logs(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<LogsQuery>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let execution_id = path.into_inner();
    load_authorized(&state, user, execution_id).await?;

    let row: Option<(Option<String>,)> =
        sqlx::query_as("SELECT log_file_path FROM executions WHERE id = $1")
            .bind(execution_id)
            .fetch_optional(pool)
            .await?;
    let path = row.and_then(|(p,)| p);

    let limit = query.limit.unwrap_or(200).min(1000);
    let (lines, total) = match path {
        Some(p) => read_log_slice(&p, query.offset, limit)?,
        None => (Vec::new(), 0),
    };

    Ok(HttpResponse::Ok().json(json!({
        "lines": lines,
        "offset": query.offset,
        "count": lines.len(),
        "total": total,
    })))
}

/// POST /api/executions/{id}/cancel — editor+.
pub async fn cancel(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let execution_id = path.into_inner();
    let user_id = user.0.sub;
    let execution = load_authorized_with_role(&state, user, execution_id, WsRole::Editor).await?;

    if !matches!(execution.status.as_str(), "queued" | "running") {
        return Err(AppError::Conflict(format!(
            "exécution déjà terminée (statut : {})",
            execution.status
        )));
    }

    let response =
        crate::grpc::cancel_execution(
            &state.config.engine_grpc_url,
            state.config.engine_grpc_token.as_deref(),
            &execution_id.to_string(),
        )
        .await?;
    if response.cancelled {
        // L'executor mettra aussi à jour via le flux ; ceinture et bretelles
        let _ = sqlx::query(
            "UPDATE executions SET status = 'cancelled', finished_at = now()
             WHERE id = $1 AND status IN ('queued', 'running')",
        )
        .bind(execution_id)
        .execute(pool)
        .await;
    }
    let (ws_id, _) = rbac::ws_of_template(pool, execution.template_id).await?;
    crate::audit::record(
        pool,
        Some(ws_id),
        Some(user_id),
        "cancel",
        "execution",
        Some(execution_id.to_string()),
        json!({ "cancelled": response.cancelled }),
    )
    .await;
    Ok(HttpResponse::Ok().json(json!({
        "cancelled": response.cancelled,
        "message": response.message,
    })))
}

/// POST /api/executions/{id}/resume — editor+. Reprend l'exécution depuis
/// le dernier checkpoint (T-073). Les nœuds déjà terminés sont sautés ;
/// les variables surchargées du run initial ne sont pas rejouées (v1 :
/// la reprise utilise les defaults du template).
pub async fn resume(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let execution_id = path.into_inner();
    let user_id = user.0.sub;
    let execution = load_authorized_with_role(&state, user, execution_id, WsRole::Editor).await?;

    if !matches!(execution.status.as_str(), "error" | "cancelled") {
        return Err(AppError::Conflict(format!(
            "reprise impossible : statut {} (attendu error ou cancelled)",
            execution.status
        )));
    }
    let version_number = execution
        .version_number
        .ok_or_else(|| AppError::BadRequest("exécution sans version associée".into()))?;

    let (ws_id, project_id) = rbac::ws_of_template(pool, execution.template_id).await?;
    let content: Option<(Value,)> = sqlx::query_as(
        "SELECT content FROM template_versions WHERE template_id = $1 AND version_number = $2",
    )
    .bind(execution.template_id)
    .bind(version_number)
    .fetch_optional(pool)
    .await?;
    let (content,) =
        content.ok_or_else(|| AppError::NotFound("version du template introuvable".into()))?;

    let limits = executor::resolved_limits(pool, ws_id, project_id, execution.template_id).await?;
    let connections = executor::resolve_template_connections(
        pool,
        state.config.encryption_key.as_deref(),
        ws_id,
        &content,
    )
    .await?;
    let plugins = executor::resolve_template_plugins(pool, ws_id, &content).await?;
    let sub_templates = executor::resolve_sub_templates(pool, ws_id, &content).await?;

    sqlx::query(
        "UPDATE executions SET status = 'queued', error_message = NULL, finished_at = NULL
         WHERE id = $1",
    )
    .bind(execution_id)
    .execute(pool)
    .await?;

    let request = proto::ExecuteRequest {
        execution_id: execution_id.to_string(),
        template_id: execution.template_id.to_string(),
        template_version: version_number.to_string(),
        template_json: content.to_string(),
        mode: if execution.mode == "prod" {
            proto::ExecutionMode::ProdAot as i32
        } else {
            proto::ExecutionMode::DevJit as i32
        },
        variables: std::collections::HashMap::new(),
        limits: Some(limits),
        connections,
        plugins,
        sub_templates,
        target_node_id: String::new(),
        target_input_json: String::new(),
        dry_run: false,
        verbosity: 0,
        resume: true,
    };

    crate::audit::record(
        pool,
        Some(ws_id),
        Some(user_id),
        "resume",
        "execution",
        Some(execution_id.to_string()),
        json!({}),
    )
    .await;

    let state_owned = state.get_ref().clone();
    tokio::spawn(executor::launch(state_owned, execution_id, request));

    Ok(HttpResponse::Accepted().json(json!({
        "execution_id": execution_id,
        "status": "queued",
        "resumed": true,
    })))
}

// ---------------------------------------------------------------------------

async fn load_authorized(
    state: &AppState,
    user: AuthUser,
    execution_id: Uuid,
) -> Result<Execution, AppError> {
    load_authorized_with_role(state, user, execution_id, WsRole::Viewer).await
}

async fn load_authorized_with_role(
    state: &AppState,
    user: AuthUser,
    execution_id: Uuid,
    min: WsRole,
) -> Result<Execution, AppError> {
    let pool = state.pool()?;
    let execution: Option<Execution> = sqlx::query_as(
        "SELECT id, template_id, version_number, user_id, trigger_type, mode, status,
                started_at, finished_at, duration_ms, rows_processed, bytes_processed,
                error_message, created_at
         FROM executions WHERE id = $1",
    )
    .bind(execution_id)
    .fetch_optional(pool)
    .await?;
    let execution = execution.ok_or_else(|| AppError::NotFound("exécution introuvable".into()))?;

    // cancel/resume (Editor+) : membership workspace (SB1) ; lecture (Viewer) : ACL OK.
    if min >= WsRole::Editor {
        rbac::require_template_ws(pool, execution.template_id, user.0.sub, min).await?;
    } else {
        rbac::require_template(pool, execution.template_id, user.0.sub, min).await?;
    }
    Ok(execution)
}

fn read_log_slice(
    path: &str,
    offset: usize,
    limit: usize,
) -> Result<(Vec<Value>, usize), AppError> {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return Ok((Vec::new(), 0)), // fichier pas encore créé
    };
    let all: Vec<&str> = content.lines().collect();
    let total = all.len();
    let lines = all
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|l| serde_json::from_str(l).unwrap_or_else(|_| json!({ "raw": l })))
        .collect();
    Ok((lines, total))
}
