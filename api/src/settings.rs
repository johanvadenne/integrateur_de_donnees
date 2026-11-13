//! Paramètres d'environnement : membres + droits (FT-02).

use actix_web::{web, HttpResponse};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::AppError;
use crate::orgs::{count_admins, is_admin, require_member};
use crate::state::{AppState, ResourceKind};

#[derive(Serialize)]
pub struct MemberDto {
    pub user_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
}

#[derive(Deserialize)]
pub struct AddMemberRequest {
    pub email: String,
    pub role: Option<String>,
}

#[derive(Deserialize)]
pub struct UpdateMemberRequest {
    pub role: String,
}

#[derive(Serialize)]
pub struct GrantDto {
    pub user_id: Uuid,
    pub kind: String,
    pub resource_id: Uuid,
    pub resource_name: String,
    pub can_read: bool,
    pub can_write: bool,
}

#[derive(Deserialize)]
pub struct SetGrantRequest {
    pub user_id: Uuid,
    pub kind: String,
    pub resource_id: Uuid,
    pub can_read: bool,
    pub can_write: bool,
}

async fn require_admin(state: &AppState, environment_id: Uuid, user_id: Uuid) -> Result<(), AppError> {
    let role = require_member(state, environment_id, user_id).await?;
    if is_admin(&role) {
        Ok(())
    } else {
        Err(AppError::Unauthorized(
            "réservé aux administrateurs".into(),
        ))
    }
}

pub async fn list_members(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    require_member(&state, environment_id, user.id).await?;

    let rows = sqlx::query_as::<_, (Uuid, String, String, String)>(
        r#"
        SELECT u.id, u.email, u.display_name, m.role
        FROM environment_members m
        JOIN users u ON u.id = m.user_id
        WHERE m.environment_id = $1
        ORDER BY u.display_name
        "#,
    )
    .bind(environment_id)
    .fetch_all(&state.pool)
    .await?;

    let result: Vec<MemberDto> = rows
        .into_iter()
        .map(|(user_id, email, display_name, role)| MemberDto {
            user_id,
            email,
            display_name,
            role,
        })
        .collect();

    Ok(HttpResponse::Ok().json(result))
}

pub async fn add_member(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<AddMemberRequest>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    require_admin(&state, environment_id, user.id).await?;

    let email = body.email.trim().to_lowercase();
    let target = sqlx::query_as::<_, (Uuid, String, String)>(
        "SELECT id, email, display_name FROM users WHERE email = $1",
    )
    .bind(&email)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::BadRequest("aucun compte avec cet email".into()))?;

    let role = body.role.as_deref().unwrap_or("member");
    if role != "admin" && role != "member" {
        return Err(AppError::BadRequest("rôle invalide".into()));
    }

    let result = sqlx::query(
        r#"
        INSERT INTO environment_members (environment_id, user_id, role)
        VALUES ($1, $2, $3)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(environment_id)
    .bind(target.0)
    .bind(role)
    .execute(&state.pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::Conflict("déjà membre".into()));
    }

    Ok(HttpResponse::Created().json(MemberDto {
        user_id: target.0,
        email: target.1,
        display_name: target.2,
        role: role.into(),
    }))
}

pub async fn update_member(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
    body: web::Json<UpdateMemberRequest>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, target_id) = path.into_inner();
    require_admin(&state, environment_id, user.id).await?;

    let role = body.role.trim();
    if role != "admin" && role != "member" {
        return Err(AppError::BadRequest("rôle invalide".into()));
    }

    let current_role = sqlx::query_scalar::<_, String>(
        "SELECT role FROM environment_members WHERE environment_id = $1 AND user_id = $2",
    )
    .bind(environment_id)
    .bind(target_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("membre introuvable".into()))?;

    if current_role == "admin" && role == "member" && count_admins(&state, environment_id).await? <= 1
    {
        return Err(AppError::BadRequest(
            "il doit rester au moins un administrateur".into(),
        ));
    }

    sqlx::query(
        "UPDATE environment_members SET role = $3 WHERE environment_id = $1 AND user_id = $2",
    )
    .bind(environment_id)
    .bind(target_id)
    .bind(role)
    .execute(&state.pool)
    .await?;

    Ok(HttpResponse::Ok().json(serde_json::json!({ "ok": true })))
}

pub async fn remove_member(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, target_id) = path.into_inner();
    require_admin(&state, environment_id, user.id).await?;

    let current_role = sqlx::query_scalar::<_, String>(
        "SELECT role FROM environment_members WHERE environment_id = $1 AND user_id = $2",
    )
    .bind(environment_id)
    .bind(target_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("membre introuvable".into()))?;

    if current_role == "admin" && count_admins(&state, environment_id).await? <= 1 {
        return Err(AppError::BadRequest(
            "il doit rester au moins un administrateur".into(),
        ));
    }

    let mut tx = state.pool.begin().await?;

    sqlx::query("DELETE FROM environment_members WHERE environment_id = $1 AND user_id = $2")
        .bind(environment_id)
        .bind(target_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("DELETE FROM resource_grants WHERE environment_id = $1 AND user_id = $2")
        .bind(environment_id)
        .bind(target_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    Ok(HttpResponse::NoContent().finish())
}

pub async fn list_permissions(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    require_admin(&state, environment_id, user.id).await?;

    let rows = sqlx::query_as::<_, (Uuid, String, Uuid, bool, bool)>(
        r#"
        SELECT user_id, kind, resource_id, can_read, can_write
        FROM resource_grants
        WHERE environment_id = $1
        "#,
    )
    .bind(environment_id)
    .fetch_all(&state.pool)
    .await?;

    let mut result = Vec::new();
    for (user_id, kind, resource_id, can_read, can_write) in rows {
        let resource_name = match kind.as_str() {
            "branch" => {
                sqlx::query_scalar::<_, String>("SELECT name FROM branches WHERE id = $1")
                    .bind(resource_id)
                    .fetch_optional(&state.pool)
                    .await?
            }
            "project" => {
                sqlx::query_scalar::<_, String>("SELECT name FROM projects WHERE id = $1")
                    .bind(resource_id)
                    .fetch_optional(&state.pool)
                    .await?
            }
            "folder" => {
                sqlx::query_scalar::<_, String>("SELECT name FROM folders WHERE id = $1")
                    .bind(resource_id)
                    .fetch_optional(&state.pool)
                    .await?
            }
            "connection" => {
                sqlx::query_scalar::<_, String>("SELECT name FROM connections WHERE id = $1")
                    .bind(resource_id)
                    .fetch_optional(&state.pool)
                    .await?
            }
            _ => None,
        }
        .unwrap_or_else(|| "(supprimé)".into());

        result.push(GrantDto {
            user_id,
            kind,
            resource_id,
            resource_name,
            can_read: can_read || can_write,
            can_write,
        });
    }

    Ok(HttpResponse::Ok().json(result))
}

pub async fn set_permission(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<SetGrantRequest>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    require_admin(&state, environment_id, user.id).await?;

    let kind = ResourceKind::parse(&body.kind)
        .ok_or_else(|| AppError::BadRequest("type de ressource invalide".into()))?;

    let target_role = require_member(&state, environment_id, body.user_id).await?;
    if is_admin(&target_role) {
        return Err(AppError::BadRequest(
            "un admin a déjà tous les droits — pas de grant nécessaire".into(),
        ));
    }

    match kind {
        ResourceKind::Branch => {
            let env_id = sqlx::query_scalar::<_, Uuid>(
                "SELECT environment_id FROM branches WHERE id = $1",
            )
            .bind(body.resource_id)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| AppError::BadRequest("branche introuvable".into()))?;
            if env_id != environment_id {
                return Err(AppError::BadRequest("ressource hors environnement".into()));
            }
        }
        ResourceKind::Project => {
            let env_id = sqlx::query_scalar::<_, Uuid>(
                r#"
                SELECT b.environment_id
                FROM projects p
                JOIN branches b ON b.id = p.branch_id
                WHERE p.id = $1
                "#,
            )
            .bind(body.resource_id)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| AppError::BadRequest("projet introuvable".into()))?;
            if env_id != environment_id {
                return Err(AppError::BadRequest("ressource hors environnement".into()));
            }
        }
        ResourceKind::Folder => {
            let env_id = sqlx::query_scalar::<_, Uuid>(
                r#"
                SELECT b.environment_id
                FROM folders f
                JOIN projects p ON p.id = f.project_id
                JOIN branches b ON b.id = p.branch_id
                WHERE f.id = $1
                "#,
            )
            .bind(body.resource_id)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| AppError::BadRequest("dossier introuvable".into()))?;
            if env_id != environment_id {
                return Err(AppError::BadRequest("ressource hors environnement".into()));
            }
        }
        ResourceKind::Connection => {
            let env_id = sqlx::query_scalar::<_, Uuid>(
                "SELECT environment_id FROM connections WHERE id = $1",
            )
            .bind(body.resource_id)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| AppError::BadRequest("connexion introuvable".into()))?;
            if env_id != environment_id {
                return Err(AppError::BadRequest("ressource hors environnement".into()));
            }
        }
    }

    let can_write = body.can_write;
    let can_read = body.can_read || can_write;

    if !can_read && !can_write {
        sqlx::query(
            r#"
            DELETE FROM resource_grants
            WHERE environment_id = $1 AND user_id = $2 AND kind = $3 AND resource_id = $4
            "#,
        )
        .bind(environment_id)
        .bind(body.user_id)
        .bind(kind.as_str())
        .bind(body.resource_id)
        .execute(&state.pool)
        .await?;
    } else {
        sqlx::query(
            r#"
            INSERT INTO resource_grants (environment_id, user_id, kind, resource_id, can_read, can_write)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (environment_id, user_id, kind, resource_id)
            DO UPDATE SET can_read = EXCLUDED.can_read, can_write = EXCLUDED.can_write
            "#,
        )
        .bind(environment_id)
        .bind(body.user_id)
        .bind(kind.as_str())
        .bind(body.resource_id)
        .bind(can_read)
        .bind(can_write)
        .execute(&state.pool)
        .await?;
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({ "ok": true })))
}

pub async fn list_resources(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    require_admin(&state, environment_id, user.id).await?;

    let branches = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT id, name FROM branches WHERE environment_id = $1 ORDER BY name",
    )
    .bind(environment_id)
    .fetch_all(&state.pool)
    .await?;

    let mut items = Vec::new();
    for (branch_id, branch_name) in branches {
        let project_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM projects WHERE branch_id = $1",
        )
        .bind(branch_id)
        .fetch_one(&state.pool)
        .await?;

        items.push(serde_json::json!({
            "kind": "branch",
            "id": branch_id,
            "name": branch_name,
            "path": branch_name,
            "child_count": project_count,
            "child_label": "projet(s)",
        }));

        let projects = sqlx::query_as::<_, (Uuid, String)>(
            "SELECT id, name FROM projects WHERE branch_id = $1 ORDER BY name",
        )
        .bind(branch_id)
        .fetch_all(&state.pool)
        .await?;

        for (project_id, project_name) in projects {
            let folder_count: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM folders WHERE project_id = $1",
            )
            .bind(project_id)
            .fetch_one(&state.pool)
            .await?;

            items.push(serde_json::json!({
                "kind": "project",
                "id": project_id,
                "name": project_name,
                "path": format!("{}/{}", branch_name, project_name),
                "child_count": folder_count,
                "child_label": "dossier(s)",
            }));

            let folders = sqlx::query_as::<_, (Uuid, String)>(
                "SELECT id, name FROM folders WHERE project_id = $1 ORDER BY name",
            )
            .bind(project_id)
            .fetch_all(&state.pool)
            .await?;

            for (folder_id, folder_name) in folders {
                let flow_count: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM flows WHERE folder_id = $1",
                )
                .bind(folder_id)
                .fetch_one(&state.pool)
                .await?;

                items.push(serde_json::json!({
                    "kind": "folder",
                    "id": folder_id,
                    "name": folder_name,
                    "path": format!("{}/{}/{}", branch_name, project_name, folder_name),
                    "child_count": flow_count,
                    "child_label": "flux",
                }));
            }
        }
    }

    let connections = sqlx::query_as::<_, (Uuid, String, String)>(
        "SELECT id, name, connector_type FROM connections WHERE environment_id = $1 ORDER BY name",
    )
    .bind(environment_id)
    .fetch_all(&state.pool)
    .await?;
    for (conn_id, conn_name, connector_type) in connections {
        items.push(serde_json::json!({
            "kind": "connection",
            "id": conn_id,
            "name": conn_name,
            "path": format!("connexion/{conn_name}"),
            "child_count": 0,
            "child_label": connector_type,
        }));
    }

    Ok(HttpResponse::Ok().json(items))
}
