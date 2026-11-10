//! API settings hiérarchiques (T-033) : valeurs effectives avec origine,
//! surcharge et réinitialisation par niveau.

use std::collections::BTreeMap;

use actix_web::{web, HttpResponse};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::auth::extractor::AuthUser;
use crate::errors::AppError;
use crate::rbac::{self, WsRole};
use crate::settings::{self, merge};
use crate::AppState;

type Overrides = BTreeMap<String, Value>;

/// GET /api/settings/instance — admin d'instance uniquement (S14 : secrets SMTP).
pub async fn get_instance(
    state: web::Data<AppState>,
    user: AuthUser,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    require_instance_admin(pool, user.0.sub).await?;
    let instance = load(pool, "SELECT key, value FROM settings_instance", None).await?;
    Ok(HttpResponse::Ok().json(merge(vec![("instance", instance)])))
}

/// PUT /api/settings/instance — admin d'instance uniquement.
/// Body : `{ "clé": valeur, … }` (les valeurs null sont refusées : c'est la racine).
pub async fn put_instance(
    state: web::Data<AppState>,
    user: AuthUser,
    body: web::Json<Overrides>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    require_instance_admin(pool, user.0.sub).await?;

    let mut tx = pool.begin().await?;
    for (key, value) in body.iter() {
        settings::validate_key(key)?;
        if value.is_null() {
            return Err(AppError::BadRequest(format!(
                "{key} : null interdit au niveau instance (pas de niveau supérieur)"
            )));
        }
        sqlx::query(
            "INSERT INTO settings_instance (key, value) VALUES ($1, $2)
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
        )
        .bind(key)
        .bind(value)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    let instance = load(pool, "SELECT key, value FROM settings_instance", None).await?;
    Ok(HttpResponse::Ok().json(merge(vec![("instance", instance)])))
}

/// GET /api/workspaces/{id}/settings — viewer+. Effectif : instance + workspace.
pub async fn get_workspace(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;
    Ok(HttpResponse::Ok().json(effective_workspace(pool, ws_id).await?))
}

/// PUT /api/workspaces/{id}/settings — ws admin. `null` supprime la surcharge.
pub async fn put_workspace(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<Overrides>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Admin).await?;
    apply_overrides(pool, &body, "settings_workspace", "workspace_id", ws_id).await?;
    Ok(HttpResponse::Ok().json(effective_workspace(pool, ws_id).await?))
}

/// GET /api/projects/{id}/settings — viewer+. Instance + workspace + projet.
pub async fn get_project(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let project_id = path.into_inner();
    let ws_id = rbac::ws_of_project(pool, project_id).await?;
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;
    Ok(HttpResponse::Ok().json(effective_project(pool, ws_id, project_id).await?))
}

/// PUT /api/projects/{id}/settings — editor+.
pub async fn put_project(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<Overrides>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let project_id = path.into_inner();
    let ws_id = rbac::ws_of_project(pool, project_id).await?;
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Editor).await?;
    apply_overrides(pool, &body, "settings_project", "project_id", project_id).await?;
    Ok(HttpResponse::Ok().json(effective_project(pool, ws_id, project_id).await?))
}

/// GET /api/templates/{id}/settings — viewer+. Les 4 niveaux.
pub async fn get_pipeline(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    let (ws_id, project_id, _role) =
        rbac::require_template(pool, template_id, user.0.sub, WsRole::Viewer).await?;
    Ok(HttpResponse::Ok().json(effective_pipeline(pool, ws_id, project_id, template_id).await?))
}

/// PUT /api/templates/{id}/settings — editor+.
pub async fn put_pipeline(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<Overrides>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    let (ws_id, project_id, _role) =
        rbac::require_template(pool, template_id, user.0.sub, WsRole::Editor).await?;
    apply_overrides(pool, &body, "settings_pipeline", "template_id", template_id).await?;
    Ok(HttpResponse::Ok().json(effective_pipeline(pool, ws_id, project_id, template_id).await?))
}

// ---------------------------------------------------------------------------

async fn require_instance_admin(pool: &PgPool, user_id: Uuid) -> Result<(), AppError> {
    let row: Option<(bool,)> = sqlx::query_as("SELECT is_admin FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
    match row {
        Some((true,)) => Ok(()),
        _ => Err(AppError::Forbidden),
    }
}

async fn load(pool: &PgPool, query: &str, scope: Option<Uuid>) -> Result<Overrides, AppError> {
    let mut q = sqlx::query_as::<_, (String, Value)>(query);
    if let Some(id) = scope {
        q = q.bind(id);
    }
    Ok(q.fetch_all(pool).await?.into_iter().collect())
}

async fn effective_workspace(
    pool: &PgPool,
    ws_id: Uuid,
) -> Result<BTreeMap<String, settings::EffectiveSetting>, AppError> {
    let instance = load(pool, "SELECT key, value FROM settings_instance", None).await?;
    let workspace = load(
        pool,
        "SELECT key, value FROM settings_workspace WHERE workspace_id = $1",
        Some(ws_id),
    )
    .await?;
    Ok(merge(vec![
        ("instance", instance),
        ("workspace", workspace),
    ]))
}

async fn effective_project(
    pool: &PgPool,
    ws_id: Uuid,
    project_id: Uuid,
) -> Result<BTreeMap<String, settings::EffectiveSetting>, AppError> {
    let instance = load(pool, "SELECT key, value FROM settings_instance", None).await?;
    let workspace = load(
        pool,
        "SELECT key, value FROM settings_workspace WHERE workspace_id = $1",
        Some(ws_id),
    )
    .await?;
    let project = load(
        pool,
        "SELECT key, value FROM settings_project WHERE project_id = $1",
        Some(project_id),
    )
    .await?;
    Ok(merge(vec![
        ("instance", instance),
        ("workspace", workspace),
        ("project", project),
    ]))
}

pub(crate) async fn effective_pipeline(
    pool: &PgPool,
    ws_id: Uuid,
    project_id: Uuid,
    template_id: Uuid,
) -> Result<BTreeMap<String, settings::EffectiveSetting>, AppError> {
    let instance = load(pool, "SELECT key, value FROM settings_instance", None).await?;
    let workspace = load(
        pool,
        "SELECT key, value FROM settings_workspace WHERE workspace_id = $1",
        Some(ws_id),
    )
    .await?;
    let project = load(
        pool,
        "SELECT key, value FROM settings_project WHERE project_id = $1",
        Some(project_id),
    )
    .await?;
    let pipeline = load(
        pool,
        "SELECT key, value FROM settings_pipeline WHERE template_id = $1",
        Some(template_id),
    )
    .await?;
    Ok(merge(vec![
        ("instance", instance),
        ("workspace", workspace),
        ("project", project),
        ("pipeline", pipeline),
    ]))
}

/// Applique un lot de surcharges : upsert, ou suppression si valeur null.
/// `table` et `scope_col` sont des constantes internes (jamais du user input).
async fn apply_overrides(
    pool: &PgPool,
    overrides: &Overrides,
    table: &str,
    scope_col: &str,
    scope_id: Uuid,
) -> Result<(), AppError> {
    let mut tx = pool.begin().await?;
    for (key, value) in overrides {
        settings::validate_key(key)?;
        if value.is_null() {
            sqlx::query(&format!(
                "DELETE FROM {table} WHERE {scope_col} = $1 AND key = $2"
            ))
            .bind(scope_id)
            .bind(key)
            .execute(&mut *tx)
            .await?;
        } else {
            sqlx::query(&format!(
                "INSERT INTO {table} ({scope_col}, key, value) VALUES ($1, $2, $3)
                 ON CONFLICT ({scope_col}, key) DO UPDATE SET value = EXCLUDED.value"
            ))
            .bind(scope_id)
            .bind(key)
            .bind(value)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}
