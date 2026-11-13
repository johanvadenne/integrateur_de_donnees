//! Flux dans un dossier (FT-04) + publish / versions (FT-24 P4).

use actix_web::{web, HttpResponse};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use uuid::Uuid;

use crate::access::{require_write, resource_access};
use crate::auth::AuthUser;
use crate::error::AppError;
use crate::executions;
use crate::runner;
use crate::state::{AppState, ResourceKind};

#[derive(Deserialize)]
pub struct CreateFlow {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Graphe optionnel à la création (sinon canvas vide).
    pub graph: Option<JsonValue>,
}

#[derive(Deserialize)]
pub struct UpdateFlow {
    pub name: Option<String>,
    pub description: Option<String>,
    pub graph: Option<JsonValue>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct FlowDto {
    pub id: Uuid,
    pub folder_id: Uuid,
    pub name: String,
    pub description: String,
    pub graph: JsonValue,
    pub published: bool,
    pub published_at: Option<DateTime<Utc>>,
    pub published_version: Option<i32>,
    pub created_at: DateTime<Utc>,
    pub created_by_id: Uuid,
    pub created_by_name: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct FlowVersionDto {
    pub id: Uuid,
    pub flow_id: Uuid,
    pub version: i32,
    pub graph: JsonValue,
    pub message: String,
    pub created_at: DateTime<Utc>,
    pub created_by_id: Uuid,
    pub created_by_name: String,
}

#[derive(Deserialize)]
pub struct PublishBody {
    #[serde(default)]
    pub message: String,
}

fn non_empty(value: &str, label: &str) -> Result<String, AppError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest(format!("{label} requis")));
    }
    Ok(trimmed.to_string())
}

async fn ensure_unique_flow_name(
    state: &AppState,
    folder_id: Uuid,
    name: &str,
    exclude_id: Option<Uuid>,
) -> Result<(), AppError> {
    let exists: bool = sqlx::query_scalar(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM flows
            WHERE folder_id = $1
              AND lower(name) = lower($2)
              AND ($3::uuid IS NULL OR id <> $3)
        )
        "#,
    )
    .bind(folder_id)
    .bind(name)
    .bind(exclude_id)
    .fetch_one(&state.pool)
    .await?;

    if exists {
        return Err(AppError::Conflict(
            "un flux porte déjà ce nom dans ce dossier".into(),
        ));
    }
    Ok(())
}

fn map_flow_name_conflict(err: sqlx::Error) -> AppError {
    match &err {
        sqlx::Error::Database(db) if db.constraint() == Some("idx_flows_folder_name_unique") => {
            AppError::Conflict("un flux porte déjà ce nom dans ce dossier".into())
        }
        _ => err.into(),
    }
}

async fn folder_context(
    state: &AppState,
    folder_id: Uuid,
) -> Result<(Uuid, Uuid), AppError> {
    sqlx::query_as::<_, (Uuid, Uuid)>(
        r#"
        SELECT f.id, b.environment_id
        FROM folders f
        JOIN projects p ON p.id = f.project_id
        JOIN branches b ON b.id = p.branch_id
        WHERE f.id = $1
        "#,
    )
    .bind(folder_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("dossier introuvable".into()))
}

async fn flow_context(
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

async fn fetch_flow(state: &AppState, flow_id: Uuid) -> Result<FlowDto, AppError> {
    sqlx::query_as::<_, FlowDto>(
        r#"
        SELECT fl.id, fl.folder_id, fl.name, fl.description, fl.graph,
               fl.published, fl.published_at, fl.published_version,
               fl.created_at, fl.created_by AS created_by_id,
               COALESCE(u.display_name, 'Utilisateur inconnu') AS created_by_name,
               fl.updated_at
        FROM flows fl
        LEFT JOIN users u ON u.id = fl.created_by
        WHERE fl.id = $1
        "#,
    )
    .bind(flow_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("flux introuvable".into()))
}

pub async fn list_flows(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let folder_id = path.into_inner();
    let (_, environment_id) = folder_context(&state, folder_id).await?;
    let access =
        resource_access(&state, environment_id, user.id, ResourceKind::Folder, folder_id).await?;
    if !access.can_read {
        return Err(AppError::Forbidden("lecture non autorisée".into()));
    }

    let rows = sqlx::query_as::<_, FlowDto>(
        r#"
        SELECT fl.id, fl.folder_id, fl.name, fl.description, fl.graph,
               fl.published, fl.published_at, fl.published_version,
               fl.created_at, fl.created_by AS created_by_id,
               COALESCE(u.display_name, 'Utilisateur inconnu') AS created_by_name,
               fl.updated_at
        FROM flows fl
        LEFT JOIN users u ON u.id = fl.created_by
        WHERE fl.folder_id = $1
        ORDER BY fl.name
        "#,
    )
    .bind(folder_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(HttpResponse::Ok().json(rows))
}

pub async fn create_flow(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreateFlow>,
) -> Result<HttpResponse, AppError> {
    let folder_id = path.into_inner();
    let (_, environment_id) = folder_context(&state, folder_id).await?;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;

    let name = non_empty(&body.name, "nom")?;
    ensure_unique_flow_name(&state, folder_id, &name, None).await?;
    let description = body.description.trim().to_string();
    let id = Uuid::new_v4();
    let now = Utc::now();
    let graph = body
        .graph
        .clone()
        .unwrap_or_else(|| serde_json::json!({ "nodes": [], "edges": [] }));

    sqlx::query(
        r#"
        INSERT INTO flows (id, folder_id, name, description, graph, created_at, created_by, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $6)
        "#,
    )
    .bind(id)
    .bind(folder_id)
    .bind(&name)
    .bind(&description)
    .bind(&graph)
    .bind(now)
    .bind(user.id)
    .execute(&state.pool)
    .await
    .map_err(map_flow_name_conflict)?;

    let flow = fetch_flow(&state, id).await?;
    Ok(HttpResponse::Created().json(flow))
}

pub async fn get_flow(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let flow_id = path.into_inner();
    let (folder_id, environment_id) = flow_context(&state, flow_id).await?;
    let access =
        resource_access(&state, environment_id, user.id, ResourceKind::Folder, folder_id).await?;
    if !access.can_read {
        return Err(AppError::Forbidden("lecture non autorisée".into()));
    }

    let flow = fetch_flow(&state, flow_id).await?;
    Ok(HttpResponse::Ok().json(flow))
}

pub async fn update_flow(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<UpdateFlow>,
) -> Result<HttpResponse, AppError> {
    let flow_id = path.into_inner();
    let (folder_id, environment_id) = flow_context(&state, flow_id).await?;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;

    let current = fetch_flow(&state, flow_id).await?;
    let name = match &body.name {
        Some(n) => non_empty(n, "nom")?,
        None => current.name.clone(),
    };
    if name.to_lowercase() != current.name.to_lowercase() {
        ensure_unique_flow_name(&state, folder_id, &name, Some(flow_id)).await?;
    }
    let description = body
        .description
        .as_ref()
        .map(|d| d.trim().to_string())
        .unwrap_or(current.description);
    let graph = body.graph.clone().unwrap_or(current.graph);
    let updated_at = Utc::now();

    sqlx::query(
        r#"
        UPDATE flows
        SET name = $2, description = $3, graph = $4, updated_at = $5
        WHERE id = $1
        "#,
    )
    .bind(flow_id)
    .bind(&name)
    .bind(&description)
    .bind(&graph)
    .bind(updated_at)
    .execute(&state.pool)
    .await
    .map_err(map_flow_name_conflict)?;

    let flow = fetch_flow(&state, flow_id).await?;
    Ok(HttpResponse::Ok().json(flow))
}

pub async fn delete_flow(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let flow_id = path.into_inner();
    let (folder_id, environment_id) = flow_context(&state, flow_id).await?;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;

    let current = fetch_flow(&state, flow_id).await?;
    if current.published {
        return Err(AppError::Conflict(
            "flux publié : dépublier avant suppression".into(),
        ));
    }

    let result = sqlx::query("DELETE FROM flows WHERE id = $1")
        .bind(flow_id)
        .execute(&state.pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("flux introuvable".into()));
    }

    Ok(HttpResponse::NoContent().finish())
}

pub async fn publish_flow(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<PublishBody>,
) -> Result<HttpResponse, AppError> {
    let flow_id = path.into_inner();
    let (folder_id, environment_id) = flow_context(&state, flow_id).await?;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;

    let current = fetch_flow(&state, flow_id).await?;
    let next_version: i32 = sqlx::query_scalar(
        r#"SELECT COALESCE(MAX(version), 0) + 1 FROM flow_versions WHERE flow_id = $1"#,
    )
    .bind(flow_id)
    .fetch_one(&state.pool)
    .await?;

    let version_id = Uuid::new_v4();
    let now = Utc::now();
    let message = body.message.trim().to_string();

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        r#"
        INSERT INTO flow_versions (id, flow_id, version, graph, message, created_at, created_by)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
    )
    .bind(version_id)
    .bind(flow_id)
    .bind(next_version)
    .bind(&current.graph)
    .bind(&message)
    .bind(now)
    .bind(user.id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        UPDATE flows
        SET published = true, published_at = $2, published_version = $3, updated_at = $2
        WHERE id = $1
        "#,
    )
    .bind(flow_id)
    .bind(now)
    .bind(next_version)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    let flow = fetch_flow(&state, flow_id).await?;
    Ok(HttpResponse::Ok().json(flow))
}

pub async fn unpublish_flow(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let flow_id = path.into_inner();
    let (folder_id, environment_id) = flow_context(&state, flow_id).await?;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;

    sqlx::query(
        r#"
        UPDATE flows
        SET published = false, published_at = NULL, updated_at = $2
        WHERE id = $1
        "#,
    )
    .bind(flow_id)
    .bind(Utc::now())
    .execute(&state.pool)
    .await?;

    let flow = fetch_flow(&state, flow_id).await?;
    Ok(HttpResponse::Ok().json(flow))
}

pub async fn list_flow_versions(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let flow_id = path.into_inner();
    let (folder_id, environment_id) = flow_context(&state, flow_id).await?;
    let access =
        resource_access(&state, environment_id, user.id, ResourceKind::Folder, folder_id).await?;
    if !access.can_read {
        return Err(AppError::Forbidden("lecture non autorisée".into()));
    }

    let rows = sqlx::query_as::<_, FlowVersionDto>(
        r#"
        SELECT v.id, v.flow_id, v.version, v.graph, v.message, v.created_at,
               v.created_by AS created_by_id,
               COALESCE(u.display_name, 'Utilisateur inconnu') AS created_by_name
        FROM flow_versions v
        LEFT JOIN users u ON u.id = v.created_by
        WHERE v.flow_id = $1
        ORDER BY v.version DESC
        "#,
    )
    .bind(flow_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(HttpResponse::Ok().json(rows))
}

#[derive(Deserialize)]
pub struct RunFlowBody {
    /// Si fourni, exécute ce graphe (ex. brouillon studio) plutôt que celui persisté.
    pub graph: Option<JsonValue>,
}

pub async fn run_flow(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<RunFlowBody>,
) -> Result<HttpResponse, AppError> {
    let flow_id = path.into_inner();
    let (folder_id, environment_id) = flow_context(&state, flow_id).await?;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;

    let flow = fetch_flow(&state, flow_id).await?;
    let graph = body.graph.clone().unwrap_or(flow.graph);
    let accepted =
        executions::start_run(state, user.id, flow_id, environment_id, graph, "manual").await?;
    Ok(HttpResponse::Accepted().json(accepted))
}

#[derive(Deserialize)]
pub struct NodeTestBody {
    pub graph: Option<JsonValue>,
    #[serde(default)]
    pub use_sample: bool,
    #[serde(default = "default_test_limit")]
    pub limit: usize,
}

fn default_test_limit() -> usize {
    20
}

pub async fn test_flow_node(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, String)>,
    body: web::Json<NodeTestBody>,
) -> Result<HttpResponse, AppError> {
    let (flow_id, node_id) = path.into_inner();
    let (folder_id, environment_id) = flow_context(&state, flow_id).await?;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;

    let flow = fetch_flow(&state, flow_id).await?;
    let graph = body.graph.clone().unwrap_or(flow.graph);
    let _ = body.use_sample; // v0 : même chemin que le run (fichier source)
    let result =
        runner::test_node(&state, environment_id, &graph, &node_id, body.limit).await?;
    Ok(HttpResponse::Ok().json(result))
}
