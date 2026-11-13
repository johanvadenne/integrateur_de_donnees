//! Branche → projet → dossier (FT-02).

use actix_web::{web, HttpResponse};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::access::{environment_role, require_write, resource_access};
use crate::auth::AuthUser;
use crate::error::AppError;
use crate::orgs::is_admin;
use crate::state::{AppState, ResourceKind};

#[derive(Deserialize)]
pub struct CreateNamed {
    pub name: String,
}

#[derive(Deserialize)]
pub struct CreateResource {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Serialize)]
pub struct FolderDto {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub created_at: DateTime<Utc>,
    pub created_by_id: Uuid,
    pub created_by_name: String,
    pub can_read: bool,
    pub can_write: bool,
}

#[derive(Serialize)]
pub struct ProjectDto {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub created_at: DateTime<Utc>,
    pub created_by_id: Uuid,
    pub created_by_name: String,
    pub folder_count: usize,
    pub flow_count: usize,
    pub can_read: bool,
    pub can_write: bool,
    pub folders: Vec<FolderDto>,
}

#[derive(Serialize)]
pub struct BranchDto {
    pub id: Uuid,
    pub name: String,
    pub can_read: bool,
    pub can_write: bool,
    pub projects: Vec<ProjectDto>,
}

#[derive(Serialize)]
pub struct TreeDto {
    pub environment_id: Uuid,
    pub role: String,
    pub branches: Vec<BranchDto>,
}

#[derive(sqlx::FromRow)]
struct BranchRow {
    id: Uuid,
    name: String,
}

#[derive(sqlx::FromRow)]
struct ProjectRow {
    id: Uuid,
    name: String,
    description: String,
    created_at: DateTime<Utc>,
    created_by: Uuid,
    created_by_name: String,
}

#[derive(sqlx::FromRow)]
struct FolderRow {
    id: Uuid,
    name: String,
    description: String,
    created_at: DateTime<Utc>,
    created_by: Uuid,
    created_by_name: String,
}

fn non_empty(value: &str, label: &str) -> Result<String, AppError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest(format!("{label} requis")));
    }
    Ok(trimmed.to_string())
}

pub async fn tree(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    let role = environment_role(&state, environment_id, user.id).await?;

    let branch_rows = sqlx::query_as::<_, BranchRow>(
        "SELECT id, name FROM branches WHERE environment_id = $1 ORDER BY name",
    )
    .bind(environment_id)
    .fetch_all(&state.pool)
    .await?;

    let mut branches = Vec::new();
    for branch in branch_rows {
        let b_access =
            resource_access(&state, environment_id, user.id, ResourceKind::Branch, branch.id)
                .await?;
        if !b_access.can_read {
            continue;
        }

        let project_rows = sqlx::query_as::<_, ProjectRow>(
            r#"
            SELECT p.id, p.name, p.description, p.created_at, p.created_by,
                   COALESCE(u.display_name, 'Utilisateur inconnu') AS created_by_name
            FROM projects p
            LEFT JOIN users u ON u.id = p.created_by
            WHERE p.branch_id = $1
            ORDER BY p.name
            "#,
        )
        .bind(branch.id)
        .fetch_all(&state.pool)
        .await?;

        let mut projects = Vec::new();
        for project in project_rows {
            let p_access = resource_access(
                &state,
                environment_id,
                user.id,
                ResourceKind::Project,
                project.id,
            )
            .await?;
            if !p_access.can_read && !is_admin(&role) {
                continue;
            }
            if !p_access.can_read {
                continue;
            }

            let folder_rows = sqlx::query_as::<_, FolderRow>(
                r#"
                SELECT f.id, f.name, f.description, f.created_at, f.created_by,
                       COALESCE(u.display_name, 'Utilisateur inconnu') AS created_by_name
                FROM folders f
                LEFT JOIN users u ON u.id = f.created_by
                WHERE f.project_id = $1
                ORDER BY f.name
                "#,
            )
            .bind(project.id)
            .fetch_all(&state.pool)
            .await?;

            let mut folders = Vec::new();
            for folder in folder_rows {
                let f_access = resource_access(
                    &state,
                    environment_id,
                    user.id,
                    ResourceKind::Folder,
                    folder.id,
                )
                .await?;
                if !f_access.can_read {
                    continue;
                }
                folders.push(FolderDto {
                    id: folder.id,
                    name: folder.name,
                    description: folder.description,
                    created_at: folder.created_at,
                    created_by_id: folder.created_by,
                    created_by_name: folder.created_by_name,
                    can_read: f_access.can_read,
                    can_write: f_access.can_write,
                });
            }

            let folder_ids: Vec<Uuid> = folders.iter().map(|f| f.id).collect();
            let flow_count: i64 = if folder_ids.is_empty() {
                0
            } else {
                sqlx::query_scalar("SELECT COUNT(*) FROM flows WHERE folder_id = ANY($1)")
                    .bind(&folder_ids)
                    .fetch_one(&state.pool)
                    .await?
            };

            projects.push(ProjectDto {
                id: project.id,
                name: project.name,
                description: project.description,
                created_at: project.created_at,
                created_by_id: project.created_by,
                created_by_name: project.created_by_name,
                folder_count: folders.len(),
                flow_count: flow_count as usize,
                can_read: p_access.can_read,
                can_write: p_access.can_write,
                folders,
            });
        }

        branches.push(BranchDto {
            id: branch.id,
            name: branch.name,
            can_read: b_access.can_read,
            can_write: b_access.can_write,
            projects,
        });
    }

    Ok(HttpResponse::Ok().json(TreeDto {
        environment_id,
        role,
        branches,
    }))
}

pub async fn create_branch(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreateNamed>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    let role = environment_role(&state, environment_id, user.id).await?;
    if !is_admin(&role) {
        return Err(AppError::Unauthorized(
            "seul un admin peut créer une branche".into(),
        ));
    }
    let name = non_empty(&body.name, "nom")?;
    let id = Uuid::new_v4();

    sqlx::query("INSERT INTO branches (id, environment_id, name) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(environment_id)
        .bind(&name)
        .execute(&state.pool)
        .await?;

    Ok(HttpResponse::Created().json(serde_json::json!({ "id": id, "name": name })))
}

pub async fn create_project(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreateResource>,
) -> Result<HttpResponse, AppError> {
    let branch_id = path.into_inner();
    let environment_id = sqlx::query_scalar::<_, Uuid>(
        "SELECT environment_id FROM branches WHERE id = $1",
    )
    .bind(branch_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("branche introuvable".into()))?;

    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Branch,
        branch_id,
    )
    .await?;

    let name = non_empty(&body.name, "nom")?;
    let description = body.description.trim().to_string();
    let id = Uuid::new_v4();
    let created_at = Utc::now();

    sqlx::query(
        r#"
        INSERT INTO projects (id, branch_id, name, description, created_at, created_by)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(id)
    .bind(branch_id)
    .bind(&name)
    .bind(&description)
    .bind(created_at)
    .bind(user.id)
    .execute(&state.pool)
    .await?;

    Ok(HttpResponse::Created().json(serde_json::json!({
        "id": id,
        "name": name,
        "description": description,
        "created_at": created_at,
        "created_by_id": user.id,
    })))
}

pub async fn create_folder(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreateResource>,
) -> Result<HttpResponse, AppError> {
    let project_id = path.into_inner();
    let environment_id = sqlx::query_scalar::<_, Uuid>(
        r#"
        SELECT b.environment_id
        FROM projects p
        JOIN branches b ON b.id = p.branch_id
        WHERE p.id = $1
        "#,
    )
    .bind(project_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("projet introuvable".into()))?;

    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Project,
        project_id,
    )
    .await?;

    let name = non_empty(&body.name, "nom")?;
    let description = body.description.trim().to_string();
    let id = Uuid::new_v4();
    let created_at = Utc::now();

    sqlx::query(
        r#"
        INSERT INTO folders (id, project_id, name, description, created_at, created_by)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(id)
    .bind(project_id)
    .bind(&name)
    .bind(&description)
    .bind(created_at)
    .bind(user.id)
    .execute(&state.pool)
    .await?;

    Ok(HttpResponse::Created().json(serde_json::json!({
        "id": id,
        "name": name,
        "description": description,
        "created_at": created_at,
        "created_by_id": user.id,
    })))
}

pub async fn rename_branch(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreateNamed>,
) -> Result<HttpResponse, AppError> {
    let branch_id = path.into_inner();
    let environment_id = sqlx::query_scalar::<_, Uuid>(
        "SELECT environment_id FROM branches WHERE id = $1",
    )
    .bind(branch_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("branche introuvable".into()))?;

    let role = environment_role(&state, environment_id, user.id).await?;
    if !is_admin(&role) {
        return Err(AppError::Unauthorized(
            "seul un admin peut renommer une branche".into(),
        ));
    }

    let name = non_empty(&body.name, "nom")?;
    sqlx::query("UPDATE branches SET name = $2 WHERE id = $1")
        .bind(branch_id)
        .bind(&name)
        .execute(&state.pool)
        .await?;

    Ok(HttpResponse::Ok().json(serde_json::json!({ "id": branch_id, "name": name })))
}

pub async fn delete_branch(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let branch_id = path.into_inner();
    let environment_id = sqlx::query_scalar::<_, Uuid>(
        "SELECT environment_id FROM branches WHERE id = $1",
    )
    .bind(branch_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("branche introuvable".into()))?;

    let role = environment_role(&state, environment_id, user.id).await?;
    if !is_admin(&role) {
        return Err(AppError::Unauthorized(
            "seul un admin peut supprimer une branche".into(),
        ));
    }

    let mut tx = state.pool.begin().await?;

    let project_ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM projects WHERE branch_id = $1")
            .bind(branch_id)
            .fetch_all(&mut *tx)
            .await?;

    let folder_ids: Vec<Uuid> = if project_ids.is_empty() {
        Vec::new()
    } else {
        sqlx::query_scalar("SELECT id FROM folders WHERE project_id = ANY($1)")
            .bind(&project_ids)
            .fetch_all(&mut *tx)
            .await?
    };

    let mut resource_ids = vec![branch_id];
    resource_ids.extend(project_ids.iter().copied());
    resource_ids.extend(folder_ids);

    sqlx::query("DELETE FROM resource_grants WHERE resource_id = ANY($1)")
        .bind(&resource_ids)
        .execute(&mut *tx)
        .await?;

    sqlx::query("DELETE FROM branches WHERE id = $1")
        .bind(branch_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(HttpResponse::NoContent().finish())
}

pub async fn rename_project(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreateNamed>,
) -> Result<HttpResponse, AppError> {
    let project_id = path.into_inner();
    let row = sqlx::query_as::<_, (Uuid, Uuid)>(
        r#"
        SELECT p.branch_id, b.environment_id
        FROM projects p
        JOIN branches b ON b.id = p.branch_id
        WHERE p.id = $1
        "#,
    )
    .bind(project_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("projet introuvable".into()))?;

    let (branch_id, environment_id) = row;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Branch,
        branch_id,
    )
    .await?;

    let name = non_empty(&body.name, "nom")?;
    sqlx::query("UPDATE projects SET name = $2 WHERE id = $1")
        .bind(project_id)
        .bind(&name)
        .execute(&state.pool)
        .await?;

    Ok(HttpResponse::Ok().json(serde_json::json!({ "id": project_id, "name": name })))
}

pub async fn delete_project(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let project_id = path.into_inner();
    let row = sqlx::query_as::<_, (Uuid, Uuid)>(
        r#"
        SELECT p.branch_id, b.environment_id
        FROM projects p
        JOIN branches b ON b.id = p.branch_id
        WHERE p.id = $1
        "#,
    )
    .bind(project_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("projet introuvable".into()))?;

    let (branch_id, environment_id) = row;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Branch,
        branch_id,
    )
    .await?;

    let mut tx = state.pool.begin().await?;

    let folder_ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM folders WHERE project_id = $1")
            .bind(project_id)
            .fetch_all(&mut *tx)
            .await?;

    let mut resource_ids = vec![project_id];
    resource_ids.extend(folder_ids);

    sqlx::query("DELETE FROM resource_grants WHERE resource_id = ANY($1)")
        .bind(&resource_ids)
        .execute(&mut *tx)
        .await?;

    sqlx::query("DELETE FROM projects WHERE id = $1")
        .bind(project_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(HttpResponse::NoContent().finish())
}

pub async fn rename_folder(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreateNamed>,
) -> Result<HttpResponse, AppError> {
    let folder_id = path.into_inner();
    let row = sqlx::query_as::<_, (Uuid, Uuid)>(
        r#"
        SELECT f.project_id, b.environment_id
        FROM folders f
        JOIN projects p ON p.id = f.project_id
        JOIN branches b ON b.id = p.branch_id
        WHERE f.id = $1
        "#,
    )
    .bind(folder_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("dossier introuvable".into()))?;

    let (project_id, environment_id) = row;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Project,
        project_id,
    )
    .await?;

    let name = non_empty(&body.name, "nom")?;
    sqlx::query("UPDATE folders SET name = $2 WHERE id = $1")
        .bind(folder_id)
        .bind(&name)
        .execute(&state.pool)
        .await?;

    Ok(HttpResponse::Ok().json(serde_json::json!({ "id": folder_id, "name": name })))
}

pub async fn delete_folder(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let folder_id = path.into_inner();
    let row = sqlx::query_as::<_, (Uuid, Uuid)>(
        r#"
        SELECT f.project_id, b.environment_id
        FROM folders f
        JOIN projects p ON p.id = f.project_id
        JOIN branches b ON b.id = p.branch_id
        WHERE f.id = $1
        "#,
    )
    .bind(folder_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("dossier introuvable".into()))?;

    let (project_id, environment_id) = row;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Project,
        project_id,
    )
    .await?;

    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM resource_grants WHERE resource_id = $1")
        .bind(folder_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM folders WHERE id = $1")
        .bind(folder_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok(HttpResponse::NoContent().finish())
}
