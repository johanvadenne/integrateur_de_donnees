//! API projets (T-018) : CRUD, recherche, filtrage par tag, tri, pagination.

use std::collections::HashSet;

use actix_web::{web, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::auth::extractor::AuthUser;
use crate::errors::AppError;
use crate::handlers::orgs::non_empty;
use crate::handlers::templates;
use crate::models::Project;
use crate::rbac::{self, WsRole};
use crate::repository::{Page, PageParams};
use crate::AppState;

#[derive(Deserialize)]
pub struct CreateProjectRequest {
    pub name: String,
    pub description: Option<String>,
    pub tags: Option<Vec<String>>,
}

/// POST /api/workspaces/{id}/projects — ws admin (spec §6.2).
pub async fn create(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreateProjectRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Admin).await?;
    let name = non_empty(&body.name, "nom")?;

    let project: Project = sqlx::query_as(
        "INSERT INTO projects (name, description, workspace_id, tags)
         VALUES ($1, $2, $3, $4) RETURNING *",
    )
    .bind(&name)
    .bind(body.description.as_deref())
    .bind(ws_id)
    .bind(json!(body.tags.clone().unwrap_or_default()))
    .fetch_one(pool)
    .await?;
    Ok(HttpResponse::Created().json(project))
}

#[derive(Deserialize)]
pub struct ProjectFilters {
    pub search: Option<String>,
    pub tag: Option<String>,
    pub sort: Option<String>,
    pub order: Option<String>,
    #[serde(flatten)]
    pub page: PageParams,
}

/// GET /api/workspaces/{id}/projects — viewer+.
pub async fn list(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<ProjectFilters>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;

    // Colonnes de tri en liste blanche (jamais d'injection dans l'ORDER BY)
    let sort = match query.sort.as_deref() {
        None | Some("updated_at") => "updated_at",
        Some("name") => "name",
        Some("created_at") => "created_at",
        Some(other) => {
            return Err(AppError::BadRequest(format!("tri inconnu : {other}")));
        }
    };
    let order = match query.order.as_deref() {
        None | Some("desc") => "DESC",
        Some("asc") => "ASC",
        Some(other) => {
            return Err(AppError::BadRequest(format!("ordre inconnu : {other}")));
        }
    };
    let search = query.search.as_deref().map(|s| format!("%{}%", s.trim()));
    let tag = query.tag.as_deref().map(|t| json!([t]));

    let where_clause = "workspace_id = $1
         AND ($2::text IS NULL OR name ILIKE $2)
         AND ($3::jsonb IS NULL OR tags @> $3)";

    let (total,): (i64,) = sqlx::query_as(&format!(
        "SELECT count(*) FROM projects WHERE {where_clause}"
    ))
    .bind(ws_id)
    .bind(&search)
    .bind(&tag)
    .fetch_one(pool)
    .await?;

    let items: Vec<Project> = sqlx::query_as(&format!(
        "SELECT * FROM projects WHERE {where_clause} ORDER BY {sort} {order} LIMIT $4 OFFSET $5"
    ))
    .bind(ws_id)
    .bind(&search)
    .bind(&tag)
    .bind(query.page.limit())
    .bind(query.page.offset())
    .fetch_all(pool)
    .await?;

    Ok(HttpResponse::Ok().json(Page::new(items, total, &query.page)))
}

/// GET /api/projects/{id} — viewer+.
pub async fn get(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let project_id = path.into_inner();
    let ws_id = rbac::ws_of_project(pool, project_id).await?;
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;
    let project: Project = sqlx::query_as("SELECT * FROM projects WHERE id = $1")
        .bind(project_id)
        .fetch_one(pool)
        .await?;
    Ok(HttpResponse::Ok().json(project))
}

#[derive(Deserialize)]
pub struct UpdateProjectRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub tags: Option<Vec<String>>,
}

/// PUT /api/projects/{id} — editor+.
pub async fn update(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<UpdateProjectRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let project_id = path.into_inner();
    let ws_id = rbac::ws_of_project(pool, project_id).await?;
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Editor).await?;

    if let Some(name) = &body.name {
        non_empty(name, "nom")?;
    }
    let project: Project = sqlx::query_as(
        "UPDATE projects SET
            name        = COALESCE($2, name),
            description = COALESCE($3, description),
            tags        = COALESCE($4, tags),
            updated_at  = now()
         WHERE id = $1 RETURNING *",
    )
    .bind(project_id)
    .bind(body.name.as_deref().map(str::trim))
    .bind(body.description.as_deref())
    .bind(body.tags.clone().map(|t| json!(t)))
    .fetch_one(pool)
    .await?;
    Ok(HttpResponse::Ok().json(project))
}

#[derive(Deserialize)]
pub struct CopyProjectRequest {
    pub target_workspace_id: Uuid,
}

/// POST /api/projects/{id}/copy — copie le projet et ses templates vers un
/// autre workspace. Écrase (par nom) le projet et les templates existants.
pub async fn copy(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CopyProjectRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let source_id = path.into_inner();
    let src_ws = rbac::ws_of_project(pool, source_id).await?;
    rbac::require_ws(pool, src_ws, user.0.sub, WsRole::Viewer).await?;
    let target_ws = body.target_workspace_id;
    rbac::require_ws(pool, target_ws, user.0.sub, WsRole::Editor).await?;

    let source: Project = sqlx::query_as("SELECT * FROM projects WHERE id = $1")
        .bind(source_id)
        .fetch_one(pool)
        .await?;

    // Projet cible : même nom → réutiliser, sinon créer.
    let existing: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM projects WHERE workspace_id = $1 AND name = $2 LIMIT 1")
            .bind(target_ws)
            .bind(&source.name)
            .fetch_optional(pool)
            .await?;
    let (target_project_id, overwritten) = if let Some((id,)) = existing {
        (id, true)
    } else {
        let created: Project = sqlx::query_as(
            "INSERT INTO projects (name, description, workspace_id, tags)
             VALUES ($1, $2, $3, $4) RETURNING *",
        )
        .bind(&source.name)
        .bind(source.description.as_deref())
        .bind(target_ws)
        .bind(&source.tags)
        .fetch_one(pool)
        .await?;
        (created.id, false)
    };

    // Copie chaque template non supprimé (écrasement par nom géré par le helper).
    let template_ids: Vec<(Uuid,)> =
        sqlx::query_as("SELECT id FROM templates WHERE project_id = $1 AND deleted_at IS NULL")
            .bind(source_id)
            .fetch_all(pool)
            .await?;
    let mut copied = 0u32;
    let mut missing: HashSet<String> = HashSet::new();
    for (tid,) in &template_ids {
        let (_, _, content) =
            templates::copy_template_into_project(pool, *tid, target_project_id, user.0.sub)
                .await?;
        for warn in templates::connection_warnings(pool, target_ws, &content).await {
            missing.insert(warn);
        }
        copied += 1;
    }

    crate::audit::record(
        pool,
        Some(target_ws),
        Some(user.0.sub),
        "copy",
        "project",
        Some(target_project_id.to_string()),
        json!({ "source": source_id, "overwritten": overwritten, "templates": copied }),
    )
    .await;
    Ok(HttpResponse::Ok().json(json!({
        "project_id": target_project_id,
        "overwritten": overwritten,
        "templates_copied": copied,
        "missing_connections": missing.into_iter().collect::<Vec<_>>(),
    })))
}

/// DELETE /api/projects/{id} — ws admin. Refusé tant que le projet contient
/// des templates actifs (retour test).
pub async fn delete(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let project_id = path.into_inner();
    let ws_id = rbac::ws_of_project(pool, project_id).await?;
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Admin).await?;
    let (templates,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM templates WHERE project_id = $1 AND deleted_at IS NULL",
    )
    .bind(project_id)
    .fetch_one(pool)
    .await?;
    if templates > 0 {
        return Err(AppError::Conflict(format!(
            "suppression impossible : le projet contient {templates} template(s) — supprimez-les d'abord"
        )));
    }
    sqlx::query("DELETE FROM projects WHERE id = $1")
        .bind(project_id)
        .execute(pool)
        .await?;
    Ok(HttpResponse::NoContent().finish())
}
