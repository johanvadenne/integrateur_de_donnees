//! API workspaces et membres (T-016).

use actix_web::{web, HttpResponse};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::extractor::AuthUser;
use crate::errors::AppError;
use crate::handlers::orgs::non_empty;
use crate::models::{Member, Workspace};
use crate::rbac::{self, OrgRole, WsRole};
use crate::AppState;

#[derive(Deserialize)]
pub struct CreateWorkspaceRequest {
    pub name: String,
}

/// POST /api/organizations/{id}/workspaces — org admin+. Le créateur devient admin.
pub async fn create(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreateWorkspaceRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let org_id = path.into_inner();
    rbac::require_org(pool, org_id, user.0.sub, OrgRole::Admin).await?;
    let name = non_empty(&body.name, "nom")?;

    let mut tx = pool.begin().await?;
    let ws: Workspace = sqlx::query_as(
        "INSERT INTO workspaces (name, slug, organization_id) VALUES ($1, $2, $3) RETURNING *",
    )
    .bind(&name)
    .bind(rbac::slugify(&name))
    .bind(org_id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO user_workspaces (user_id, workspace_id, role) VALUES ($1, $2, 'admin')",
    )
    .bind(user.0.sub)
    .bind(ws.id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(HttpResponse::Created().json(ws))
}

/// GET /api/organizations/{id}/workspaces — tous pour un org admin+,
/// sinon uniquement ceux où l'utilisateur est membre.
pub async fn list(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let org_id = path.into_inner();
    let role = rbac::require_org(pool, org_id, user.0.sub, OrgRole::Member).await?;

    let workspaces: Vec<Workspace> = if role >= OrgRole::Admin {
        sqlx::query_as("SELECT * FROM workspaces WHERE organization_id = $1 ORDER BY name")
            .bind(org_id)
            .fetch_all(pool)
            .await?
    } else {
        sqlx::query_as(
            "SELECT w.* FROM workspaces w
             JOIN user_workspaces uw ON uw.workspace_id = w.id
             WHERE w.organization_id = $1 AND uw.user_id = $2
             ORDER BY w.name",
        )
        .bind(org_id)
        .bind(user.0.sub)
        .fetch_all(pool)
        .await?
    };
    Ok(HttpResponse::Ok().json(workspaces))
}

/// GET /api/workspaces/{id}
pub async fn get(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    let role = rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;
    let ws: Workspace = sqlx::query_as("SELECT * FROM workspaces WHERE id = $1")
        .bind(ws_id)
        .fetch_one(pool)
        .await?;
    Ok(HttpResponse::Ok().json(serde_json::json!({
        "id": ws.id, "name": ws.name, "slug": ws.slug,
        "organization_id": ws.organization_id, "color": ws.color,
        "created_at": ws.created_at, "updated_at": ws.updated_at,
        "my_role": role.as_str(),
    })))
}

#[derive(Deserialize)]
pub struct UpdateWorkspaceRequest {
    pub name: Option<String>,
    /// Couleur d'identification (#rrggbb), ou "" pour retirer.
    pub color: Option<String>,
}

/// PUT /api/workspaces/{id} — ws admin.
pub async fn update(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<UpdateWorkspaceRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Admin).await?;
    let name = body.name.as_deref().map(|n| non_empty(n, "nom")).transpose()?;
    if let Some(color) = body.color.as_deref().filter(|c| !c.is_empty()) {
        let valid = color.len() == 7
            && color.starts_with('#')
            && color[1..].chars().all(|c| c.is_ascii_hexdigit());
        if !valid {
            return Err(AppError::BadRequest(
                "couleur invalide : format #rrggbb attendu".into(),
            ));
        }
    }
    let ws: Workspace = sqlx::query_as(
        "UPDATE workspaces SET
            name = COALESCE($2, name),
            color = CASE WHEN $3::text IS NULL THEN color
                         WHEN $3 = '' THEN NULL ELSE $3 END,
            updated_at = now()
         WHERE id = $1 RETURNING *",
    )
    .bind(ws_id)
    .bind(name)
    .bind(body.color.as_deref())
    .fetch_one(pool)
    .await?;
    Ok(HttpResponse::Ok().json(ws))
}

/// DELETE /api/workspaces/{id} — ws admin. Refusé tant que le workspace
/// contient des projets (retour test).
pub async fn delete(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Admin).await?;
    let (projects,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM projects WHERE workspace_id = $1")
            .bind(ws_id)
            .fetch_one(pool)
            .await?;
    if projects > 0 {
        return Err(AppError::Conflict(format!(
            "suppression impossible : le workspace contient {projects} projet(s) — supprimez-les d'abord"
        )));
    }
    sqlx::query("DELETE FROM workspaces WHERE id = $1")
        .bind(ws_id)
        .execute(pool)
        .await?;
    Ok(HttpResponse::NoContent().finish())
}

/// GET /api/workspaces/{id}/members
pub async fn members(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;
    let members: Vec<Member> = sqlx::query_as(
        "SELECT u.id AS user_id, u.email, u.display_name, uw.role, uw.joined_at
         FROM user_workspaces uw
         JOIN users u ON u.id = uw.user_id
         WHERE uw.workspace_id = $1
         ORDER BY uw.joined_at",
    )
    .bind(ws_id)
    .fetch_all(pool)
    .await?;
    Ok(HttpResponse::Ok().json(members))
}

#[derive(Deserialize)]
pub struct AddWsMemberRequest {
    pub email: String,
    pub role: String,
}

/// POST /api/workspaces/{id}/members — ws admin. Le membre doit appartenir à l'organisation.
pub async fn add_member(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<AddWsMemberRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Admin).await?;
    let role = WsRole::parse(&body.role)
        .ok_or_else(|| AppError::BadRequest("rôle invalide (admin, editor ou viewer)".into()))?;

    let target: Option<(Uuid,)> = sqlx::query_as(
        "SELECT u.id FROM users u
         JOIN user_organizations uo ON uo.user_id = u.id
         JOIN workspaces w ON w.organization_id = uo.organization_id
         WHERE w.id = $1 AND u.email = $2",
    )
    .bind(ws_id)
    .bind(body.email.trim().to_lowercase())
    .fetch_optional(pool)
    .await?;
    let (target_id,) = target.ok_or_else(|| {
        AppError::NotFound("utilisateur introuvable dans l'organisation de ce workspace".into())
    })?;

    let inserted = sqlx::query(
        "INSERT INTO user_workspaces (user_id, workspace_id, role) VALUES ($1, $2, $3)
         ON CONFLICT DO NOTHING",
    )
    .bind(target_id)
    .bind(ws_id)
    .bind(role.as_str())
    .execute(pool)
    .await?;
    if inserted.rows_affected() == 0 {
        return Err(AppError::Conflict("cet utilisateur est déjà membre".into()));
    }
    Ok(HttpResponse::Created().finish())
}

#[derive(Deserialize)]
pub struct ChangeWsRoleRequest {
    pub role: String,
}

/// PUT /api/workspaces/{id}/members/{user_id} — ws admin.
pub async fn change_member_role(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
    body: web::Json<ChangeWsRoleRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (ws_id, target_id) = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Admin).await?;
    let role = WsRole::parse(&body.role)
        .ok_or_else(|| AppError::BadRequest("rôle invalide (admin, editor ou viewer)".into()))?;

    let updated = sqlx::query(
        "UPDATE user_workspaces SET role = $3 WHERE workspace_id = $1 AND user_id = $2",
    )
    .bind(ws_id)
    .bind(target_id)
    .bind(role.as_str())
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::NotFound("membre introuvable".into()));
    }
    Ok(HttpResponse::NoContent().finish())
}

/// DELETE /api/workspaces/{id}/members/{user_id} — ws admin, ou soi-même.
pub async fn remove_member(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (ws_id, target_id) = path.into_inner();
    if target_id != user.0.sub {
        rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Admin).await?;
    } else {
        rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;
    }

    let deleted =
        sqlx::query("DELETE FROM user_workspaces WHERE workspace_id = $1 AND user_id = $2")
            .bind(ws_id)
            .bind(target_id)
            .execute(pool)
            .await?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("membre introuvable".into()));
    }
    Ok(HttpResponse::NoContent().finish())
}
