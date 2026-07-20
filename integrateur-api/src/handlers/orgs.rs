//! API organisations et membres (T-014).

use actix_web::{web, HttpResponse};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::extractor::AuthUser;
use crate::errors::AppError;
use crate::models::{Member, Organization, OrganizationWithRole};
use crate::rbac::{self, OrgRole};
use crate::AppState;

#[derive(Deserialize)]
pub struct CreateOrgRequest {
    pub name: String,
}

/// POST /api/organizations — le créateur devient owner.
pub async fn create(
    state: web::Data<AppState>,
    user: AuthUser,
    body: web::Json<CreateOrgRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let name = non_empty(&body.name, "nom")?;

    let mut tx = pool.begin().await?;
    let org: Organization = sqlx::query_as(
        "INSERT INTO organizations (name, slug, owner_id) VALUES ($1, $2, $3) RETURNING *",
    )
    .bind(&name)
    .bind(rbac::slugify(&name))
    .bind(user.0.sub)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO user_organizations (user_id, organization_id, role) VALUES ($1, $2, 'owner')",
    )
    .bind(user.0.sub)
    .bind(org.id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(HttpResponse::Created().json(org))
}

/// GET /api/organizations — mes organisations avec mon rôle.
pub async fn list(state: web::Data<AppState>, user: AuthUser) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let orgs: Vec<OrganizationWithRole> = sqlx::query_as(
        "SELECT o.id, o.name, o.slug, o.owner_id, o.logo, uo.role, o.created_at, o.updated_at
         FROM organizations o
         JOIN user_organizations uo ON uo.organization_id = o.id
         WHERE uo.user_id = $1
         ORDER BY o.name",
    )
    .bind(user.0.sub)
    .fetch_all(pool)
    .await?;
    Ok(HttpResponse::Ok().json(orgs))
}

/// GET /api/organizations/{id}
pub async fn get(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let org_id = path.into_inner();
    rbac::require_org(pool, org_id, user.0.sub, OrgRole::Member).await?;
    let org: Organization = sqlx::query_as("SELECT * FROM organizations WHERE id = $1")
        .bind(org_id)
        .fetch_one(pool)
        .await?;
    Ok(HttpResponse::Ok().json(org))
}

#[derive(Deserialize)]
pub struct UpdateOrgRequest {
    pub name: Option<String>,
    /// Logo : data URL image (`data:image/…`) plafonnée, ou "" pour retirer.
    pub logo: Option<String>,
}

/// PUT /api/organizations/{id} — admin+.
pub async fn update(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<UpdateOrgRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let org_id = path.into_inner();
    rbac::require_org(pool, org_id, user.0.sub, OrgRole::Admin).await?;
    let name = body.name.as_deref().map(|n| non_empty(n, "nom")).transpose()?;
    if let Some(logo) = body.logo.as_deref().filter(|l| !l.is_empty()) {
        if !logo.starts_with("data:image/") {
            return Err(AppError::BadRequest(
                "logo : data URL image attendue (data:image/…)".into(),
            ));
        }
        if logo.len() > 500_000 {
            return Err(AppError::BadRequest(
                "logo : image trop lourde une fois encodée (l'UI la réduit à 256 px)".into(),
            ));
        }
    }
    let org: Organization = sqlx::query_as(
        "UPDATE organizations SET
            name = COALESCE($2, name),
            logo = CASE WHEN $3::text IS NULL THEN logo
                        WHEN $3 = '' THEN NULL ELSE $3 END,
            updated_at = now()
         WHERE id = $1 RETURNING *",
    )
    .bind(org_id)
    .bind(name)
    .bind(body.logo.as_deref())
    .fetch_one(pool)
    .await?;
    Ok(HttpResponse::Ok().json(org))
}

/// DELETE /api/organizations/{id} — owner uniquement. Refusé tant que
/// l'organisation contient des workspaces (retour test : pas de suppression
/// d'un élément dont les sous-éléments ont une activité).
pub async fn delete(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let org_id = path.into_inner();
    rbac::require_org(pool, org_id, user.0.sub, OrgRole::Owner).await?;
    let (workspaces,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM workspaces WHERE organization_id = $1")
            .bind(org_id)
            .fetch_one(pool)
            .await?;
    if workspaces > 0 {
        return Err(AppError::Conflict(format!(
            "suppression impossible : l'organisation contient {workspaces} workspace(s) — supprimez-les d'abord"
        )));
    }
    sqlx::query("DELETE FROM organizations WHERE id = $1")
        .bind(org_id)
        .execute(pool)
        .await?;
    Ok(HttpResponse::NoContent().finish())
}

/// GET /api/organizations/{id}/members
pub async fn members(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let org_id = path.into_inner();
    rbac::require_org(pool, org_id, user.0.sub, OrgRole::Member).await?;
    let members: Vec<Member> = sqlx::query_as(
        "SELECT u.id AS user_id, u.email, u.display_name, uo.role, uo.joined_at
         FROM user_organizations uo
         JOIN users u ON u.id = uo.user_id
         WHERE uo.organization_id = $1
         ORDER BY uo.joined_at",
    )
    .bind(org_id)
    .fetch_all(pool)
    .await?;
    Ok(HttpResponse::Ok().json(members))
}

#[derive(Deserialize)]
pub struct AddMemberRequest {
    pub email: String,
    pub role: String,
}

/// POST /api/organizations/{id}/members — admin+. Le rôle owner n'est pas attribuable.
pub async fn add_member(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<AddMemberRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let org_id = path.into_inner();
    rbac::require_org(pool, org_id, user.0.sub, OrgRole::Admin).await?;
    let role = parse_grantable_role(&body.role)?;

    let target: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM users WHERE email = $1")
        .bind(body.email.trim().to_lowercase())
        .fetch_optional(pool)
        .await?;
    let (target_id,) = target.ok_or_else(|| {
        AppError::NotFound("aucun utilisateur avec cet email sur cette instance".into())
    })?;

    let inserted = sqlx::query(
        "INSERT INTO user_organizations (user_id, organization_id, role) VALUES ($1, $2, $3)
         ON CONFLICT DO NOTHING",
    )
    .bind(target_id)
    .bind(org_id)
    .bind(role.as_str())
    .execute(pool)
    .await?;
    if inserted.rows_affected() == 0 {
        return Err(AppError::Conflict("cet utilisateur est déjà membre".into()));
    }
    Ok(HttpResponse::Created().finish())
}

#[derive(Deserialize)]
pub struct ChangeRoleRequest {
    pub role: String,
}

/// PUT /api/organizations/{id}/members/{user_id} — admin+. L'owner est intouchable.
pub async fn change_member_role(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
    body: web::Json<ChangeRoleRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (org_id, target_id) = path.into_inner();
    rbac::require_org(pool, org_id, user.0.sub, OrgRole::Admin).await?;
    ensure_not_owner(pool, org_id, target_id).await?;
    let role = parse_grantable_role(&body.role)?;
    // Rétrogradation → l'organisation doit garder au moins un owner/admin
    if role == OrgRole::Member {
        ensure_admin_remains(pool, org_id, target_id).await?;
    }

    let updated = sqlx::query(
        "UPDATE user_organizations SET role = $3 WHERE organization_id = $1 AND user_id = $2",
    )
    .bind(org_id)
    .bind(target_id)
    .bind(role.as_str())
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::NotFound("membre introuvable".into()));
    }
    Ok(HttpResponse::NoContent().finish())
}

/// DELETE /api/organizations/{id}/members/{user_id} — admin+, ou soi-même.
/// L'owner ne peut pas être retiré.
pub async fn remove_member(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (org_id, target_id) = path.into_inner();
    if target_id != user.0.sub {
        rbac::require_org(pool, org_id, user.0.sub, OrgRole::Admin).await?;
    } else {
        rbac::require_org(pool, org_id, user.0.sub, OrgRole::Member).await?;
    }
    ensure_not_owner(pool, org_id, target_id).await?;
    ensure_admin_remains(pool, org_id, target_id).await?;

    let deleted =
        sqlx::query("DELETE FROM user_organizations WHERE organization_id = $1 AND user_id = $2")
            .bind(org_id)
            .bind(target_id)
            .execute(pool)
            .await?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("membre introuvable".into()));
    }
    Ok(HttpResponse::NoContent().finish())
}

// ---------------------------------------------------------------------------

/// Retour test : une organisation garde TOUJOURS au moins un owner/admin.
/// Refuse de retirer / rétrograder le dernier d'entre eux.
async fn ensure_admin_remains(
    pool: &sqlx::PgPool,
    org_id: Uuid,
    target_id: Uuid,
) -> Result<(), AppError> {
    let target = rbac::org_role(pool, org_id, target_id).await?;
    if !matches!(target, Some(OrgRole::Owner | OrgRole::Admin)) {
        return Ok(());
    }
    let (admins,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM user_organizations
         WHERE organization_id = $1 AND role IN ('owner', 'admin')",
    )
    .bind(org_id)
    .fetch_one(pool)
    .await?;
    if admins <= 1 {
        return Err(AppError::Conflict(
            "impossible : c'est le dernier administrateur de l'organisation".into(),
        ));
    }
    Ok(())
}

async fn ensure_not_owner(
    pool: &sqlx::PgPool,
    org_id: Uuid,
    target_id: Uuid,
) -> Result<(), AppError> {
    let role = rbac::org_role(pool, org_id, target_id).await?;
    if role == Some(OrgRole::Owner) {
        return Err(AppError::BadRequest(
            "le propriétaire de l'organisation ne peut pas être modifié ou retiré".into(),
        ));
    }
    Ok(())
}

fn parse_grantable_role(raw: &str) -> Result<OrgRole, AppError> {
    match OrgRole::parse(raw) {
        Some(OrgRole::Owner) | None => Err(AppError::BadRequest(
            "rôle invalide (admin ou member)".into(),
        )),
        Some(role) => Ok(role),
    }
}

pub(crate) fn non_empty(value: &str, field: &str) -> Result<String, AppError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(AppError::BadRequest(format!("{field} requis")))
    } else {
        Ok(trimmed.to_string())
    }
}
