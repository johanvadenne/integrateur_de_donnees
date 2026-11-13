//! API templates (T-027) et versionnement immuable (T-028/T-029).

use std::collections::HashSet;

use actix_web::{web, HttpResponse};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::auth::extractor::AuthUser;
use crate::errors::AppError;
use crate::handlers::orgs::non_empty;
use crate::models::{Template, TemplateVersion, TemplateVersionMeta};
use crate::rbac::{self, WsRole};
use crate::repository::{Page, PageParams};
use crate::AppState;

/// Colonnes du modèle `Template` (réutilisées par les requêtes format!).
const TEMPLATE_COLS: &str = "id, name, description, project_id, owner_id, current_version, tags,
                             created_at, updated_at";

/// Graphe vide (template sans version publiée).
fn empty_graph() -> Value {
    json!({ "nodes": [], "edges": [] })
}

#[derive(Deserialize)]
pub struct CreateTemplateRequest {
    pub name: String,
    pub description: Option<String>,
    pub tags: Option<Vec<String>>,
}

/// POST /api/projects/{id}/templates — editor+. Crée un template vide (v0).
pub async fn create(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreateTemplateRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let project_id = path.into_inner();
    let ws_id = rbac::ws_of_project(pool, project_id).await?;
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Editor).await?;
    let name = non_empty(&body.name, "nom")?;

    let template: Template = sqlx::query_as(
        "INSERT INTO templates (name, description, project_id, owner_id, tags)
         VALUES ($1, $2, $3, $4, $5) RETURNING id, name, description, project_id, owner_id,
                current_version, tags, created_at, updated_at",
    )
    .bind(&name)
    .bind(body.description.as_deref())
    .bind(project_id)
    .bind(user.0.sub)
    .bind(json!(body.tags.clone().unwrap_or_default()))
    .fetch_one(pool)
    .await?;
    Ok(HttpResponse::Created().json(template))
}

#[derive(Deserialize)]
pub struct TemplateFilters {
    pub search: Option<String>,
    pub tag: Option<String>,
    #[serde(flatten)]
    pub page: PageParams,
}

/// GET /api/projects/{id}/templates — viewer+, pagination + recherche + tag.
pub async fn list(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<TemplateFilters>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let project_id = path.into_inner();
    let ws_id = rbac::ws_of_project(pool, project_id).await?;
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;

    let search = query.search.as_deref().map(|s| format!("%{}%", s.trim()));
    let tag = query.tag.as_deref().map(|t| json!([t]));
    let where_clause = "project_id = $1 AND deleted_at IS NULL
         AND ($2::text IS NULL OR name ILIKE $2)
         AND ($3::jsonb IS NULL OR tags @> $3)";

    let (total,): (i64,) = sqlx::query_as(&format!(
        "SELECT count(*) FROM templates WHERE {where_clause}"
    ))
    .bind(project_id)
    .bind(&search)
    .bind(&tag)
    .fetch_one(pool)
    .await?;

    let items: Vec<Template> = sqlx::query_as(&format!(
        "SELECT id, name, description, project_id, owner_id, current_version, tags,
                EXISTS(SELECT 1 FROM triggers tr WHERE tr.template_id = templates.id
                       AND tr.trigger_type = 'webhook' AND tr.enabled) AS published,
                created_at, updated_at
         FROM templates WHERE {where_clause}
         ORDER BY updated_at DESC LIMIT $4 OFFSET $5"
    ))
    .bind(project_id)
    .bind(&search)
    .bind(&tag)
    .bind(query.page.limit())
    .bind(query.page.offset())
    .fetch_all(pool)
    .await?;

    Ok(HttpResponse::Ok().json(Page::new(items, total, &query.page)))
}

/// GET /api/templates/{id}/callers — viewer+. Templates du workspace dont la
/// dernière version référence CE template via un nœud `pipeline/call` (onglet
/// Dépendances, retour test 04 : « qui appelle ce template »).
pub async fn callers(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    let (ws_id, _project_id, _role) =
        rbac::require_template(pool, template_id, user.0.sub, WsRole::Viewer).await?;

    let rows: Vec<(Value,)> = sqlx::query_as(
        "SELECT to_jsonb(x) FROM (
            SELECT t.id, t.name, p.name AS project_name
            FROM templates t
            JOIN projects p ON p.id = t.project_id
            JOIN LATERAL (
                SELECT content FROM template_versions v
                WHERE v.template_id = t.id ORDER BY v.version_number DESC LIMIT 1
            ) v ON true
            WHERE p.workspace_id = $2 AND t.deleted_at IS NULL AND t.id <> $1
              AND v.content->'nodes' @> jsonb_build_array(
                    jsonb_build_object('type', 'pipeline/call',
                                       'config', jsonb_build_object('template_id', $1::text)))
            ORDER BY t.name
        ) x",
    )
    .bind(template_id)
    .bind(ws_id)
    .fetch_all(pool)
    .await?;
    let items: Vec<Value> = rows.into_iter().map(|(v,)| v).collect();
    Ok(HttpResponse::Ok().json(items))
}

/// GET /api/workspaces/{id}/templates — viewer+. Liste légère (id, nom, projet)
/// de tous les templates du workspace, pour les sélecteurs (planification…).
pub async fn list_workspace(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;

    let rows: Vec<(Value,)> = sqlx::query_as(
        "SELECT to_jsonb(x) FROM (
            SELECT t.id, t.name, t.project_id, p.name AS project_name
            FROM templates t
            JOIN projects p ON p.id = t.project_id
            WHERE p.workspace_id = $1 AND t.deleted_at IS NULL
            ORDER BY p.name, t.name
        ) x",
    )
    .bind(ws_id)
    .fetch_all(pool)
    .await?;
    let items: Vec<Value> = rows.into_iter().map(|(v,)| v).collect();
    Ok(HttpResponse::Ok().json(items))
}

/// GET /api/projects/{id}/templates/overview — viewer+. Vue tableau enrichie
/// (retour test 05) : chaque pipeline avec ses statistiques d'exécution
/// (total / réussites / échecs / dernière exécution) pour l'accueil Studio.
pub async fn overview(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let project_id = path.into_inner();
    let ws_id = rbac::ws_of_project(pool, project_id).await?;
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;

    let rows: Vec<(Value,)> = sqlx::query_as(
        "SELECT to_jsonb(x) FROM (
            SELECT t.id, t.name, t.description, t.tags, t.current_version,
                   t.created_at, t.updated_at,
                   EXISTS(SELECT 1 FROM triggers tr WHERE tr.template_id = t.id
                          AND tr.trigger_type = 'webhook' AND tr.enabled) AS published,
                   COALESCE(e.total, 0)   AS total_executions,
                   COALESCE(e.ok, 0)      AS success_count,
                   COALESCE(e.ko, 0)      AS error_count,
                   e.last_execution_at
            FROM templates t
            LEFT JOIN (
                SELECT template_id,
                       count(*)                                  AS total,
                       count(*) FILTER (WHERE status = 'success') AS ok,
                       count(*) FILTER (WHERE status = 'error')   AS ko,
                       max(created_at)                            AS last_execution_at
                FROM executions GROUP BY template_id
            ) e ON e.template_id = t.id
            WHERE t.project_id = $1 AND t.deleted_at IS NULL
            ORDER BY t.updated_at DESC
        ) x",
    )
    .bind(project_id)
    .fetch_all(pool)
    .await?;
    let items: Vec<Value> = rows.into_iter().map(|(v,)| v).collect();
    Ok(HttpResponse::Ok().json(items))
}

/// GET /api/templates/{id} — viewer+. Métadonnées + contenu de la dernière version.
pub async fn get(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Viewer).await?;

    let template: Template = sqlx::query_as(
        "SELECT id, name, description, project_id, owner_id, current_version, tags,
                EXISTS(SELECT 1 FROM triggers tr WHERE tr.template_id = templates.id
                       AND tr.trigger_type = 'webhook' AND tr.enabled) AS published,
                created_at, updated_at
         FROM templates WHERE id = $1",
    )
    .bind(template_id)
    .fetch_one(pool)
    .await?;

    let latest: Option<TemplateVersion> = sqlx::query_as(
        "SELECT * FROM template_versions WHERE template_id = $1 ORDER BY version_number DESC LIMIT 1",
    )
    .bind(template_id)
    .fetch_optional(pool)
    .await?;

    Ok(HttpResponse::Ok().json(json!({
        "template": template,
        "latest_version": latest,
    })))
}

#[derive(Deserialize)]
pub struct UpdateTemplateRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub tags: Option<Vec<String>>,
}

/// PUT /api/templates/{id} — editor+. Métadonnées uniquement (le contenu passe par les versions).
pub async fn update(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<UpdateTemplateRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Editor).await?;

    if let Some(name) = &body.name {
        non_empty(name, "nom")?;
    }
    let template: Template = sqlx::query_as(
        "UPDATE templates SET
            name        = COALESCE($2, name),
            description = COALESCE($3, description),
            tags        = COALESCE($4, tags),
            updated_at  = now()
         WHERE id = $1 AND deleted_at IS NULL
         RETURNING id, name, description, project_id, owner_id, current_version, tags,
                   created_at, updated_at",
    )
    .bind(template_id)
    .bind(body.name.as_deref().map(str::trim))
    .bind(body.description.as_deref())
    .bind(body.tags.clone().map(|t| json!(t)))
    .fetch_one(pool)
    .await?;
    Ok(HttpResponse::Ok().json(template))
}

/// DELETE /api/templates/{id} — editor+. Soft delete. Refusé si le template
/// est publié (webhook actif) ou utilisé comme sous-pipeline par un autre
/// template du workspace (retour test).
pub async fn delete(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    let (ws_id, _project_id, _role) =
        rbac::require_template(pool, template_id, user.0.sub, WsRole::Editor).await?;

    let (webhooks,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM triggers
         WHERE template_id = $1 AND trigger_type = 'webhook' AND enabled",
    )
    .bind(template_id)
    .fetch_one(pool)
    .await?;
    if webhooks > 0 {
        return Err(AppError::Conflict(
            "suppression impossible : le template est publié sur l'API (webhook actif) — dépubliez-le d'abord".into(),
        ));
    }

    // Référencé comme sous-pipeline ? La dernière version de chaque template
    // actif du workspace est scannée par containment JSONB sur les nœuds
    // pipeline/call (même restriction de workspace que resolve_sub_templates).
    let dependents: Vec<(String,)> = sqlx::query_as(
        "SELECT t.name FROM templates t
         JOIN projects p ON p.id = t.project_id
         JOIN LATERAL (
            SELECT content FROM template_versions v
            WHERE v.template_id = t.id ORDER BY v.version_number DESC LIMIT 1
         ) v ON true
         WHERE p.workspace_id = $2 AND t.deleted_at IS NULL AND t.id <> $1
           AND v.content->'nodes' @> jsonb_build_array(
                jsonb_build_object('type', 'pipeline/call',
                                   'config', jsonb_build_object('template_id', $1::text)))
         LIMIT 3",
    )
    .bind(template_id)
    .bind(ws_id)
    .fetch_all(pool)
    .await?;
    if !dependents.is_empty() {
        let names: Vec<String> = dependents.into_iter().map(|(n,)| n).collect();
        return Err(AppError::Conflict(format!(
            "suppression impossible : utilisé comme sous-pipeline par {}",
            names.join(", ")
        )));
    }

    sqlx::query("UPDATE templates SET deleted_at = now() WHERE id = $1")
        .bind(template_id)
        .execute(pool)
        .await?;
    crate::audit::record(
        pool,
        Some(ws_id),
        Some(user.0.sub),
        "delete",
        "template",
        Some(template_id.to_string()),
        serde_json::json!({}),
    )
    .await;
    Ok(HttpResponse::NoContent().finish())
}

#[derive(Deserialize)]
pub struct SaveVersionRequest {
    pub content: Value,
    pub commit_message: Option<String>,
}

/// POST /api/templates/{id}/versions — editor+. Chaque sauvegarde crée une
/// version immuable, numérotée automatiquement, avec hash SHA-256 (T-028).
pub async fn save_version(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<SaveVersionRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    let (ws_id, _project_id, _role) =
        rbac::require_template(pool, template_id, user.0.sub, WsRole::Editor).await?;

    let version = insert_version(
        pool,
        template_id,
        &body.content,
        body.commit_message.as_deref(),
        user.0.sub,
    )
    .await?;
    crate::audit::record(
        pool,
        Some(ws_id),
        Some(user.0.sub),
        "save_version",
        "template",
        Some(template_id.to_string()),
        serde_json::json!({ "version": version.version_number,
            "commit_message": body.commit_message }),
    )
    .await;
    Ok(HttpResponse::Created().json(version))
}

/// GET /api/templates/{id}/versions — viewer+. Historique paginé, sans contenu.
pub async fn list_versions(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<PageParams>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Viewer).await?;

    let (total,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM template_versions WHERE template_id = $1")
            .bind(template_id)
            .fetch_one(pool)
            .await?;
    let items: Vec<TemplateVersionMeta> = sqlx::query_as(
        "SELECT tv.id, tv.template_id, tv.version_number, tv.schema_version, tv.commit_message,
                tv.author_id, u.display_name AS author_name, tv.hash_sha256, tv.created_at
         FROM template_versions tv
         LEFT JOIN users u ON u.id = tv.author_id
         WHERE tv.template_id = $1
         ORDER BY tv.version_number DESC LIMIT $2 OFFSET $3",
    )
    .bind(template_id)
    .bind(query.limit())
    .bind(query.offset())
    .fetch_all(pool)
    .await?;

    Ok(HttpResponse::Ok().json(Page::new(items, total, &query)))
}

/// GET /api/templates/{id}/versions/{n} — viewer+. Version complète.
pub async fn get_version(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, i32)>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (template_id, number) = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Viewer).await?;

    let version: Option<TemplateVersion> = sqlx::query_as(
        "SELECT * FROM template_versions WHERE template_id = $1 AND version_number = $2",
    )
    .bind(template_id)
    .bind(number)
    .fetch_optional(pool)
    .await?;
    let version = version.ok_or_else(|| AppError::NotFound("version introuvable".into()))?;
    Ok(HttpResponse::Ok().json(version))
}

/// POST /api/templates/{id}/rollback/{n} — editor+. Restaure en créant une
/// nouvelle version à partir de l'ancienne (T-029) : l'historique reste intact.
pub async fn rollback(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, i32)>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (template_id, number) = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Editor).await?;

    let source: Option<(Value,)> = sqlx::query_as(
        "SELECT content FROM template_versions WHERE template_id = $1 AND version_number = $2",
    )
    .bind(template_id)
    .bind(number)
    .fetch_optional(pool)
    .await?;
    let (content,) = source.ok_or_else(|| AppError::NotFound("version introuvable".into()))?;

    let version = insert_version(
        pool,
        template_id,
        &content,
        Some(&format!("rollback vers la version {number}")),
        user.0.sub,
    )
    .await?;
    Ok(HttpResponse::Created().json(version))
}

// ---------------------------------------------------------------------------
// Export / import (T-030) et migration entre workspaces (copier / écraser)
// ---------------------------------------------------------------------------

/// GET /api/templates/{id}/export — viewer+. Document JSON portable
/// (métadonnées + contenu de la version courante) à télécharger.
pub async fn export(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Viewer).await?;

    let template: Template = sqlx::query_as(&format!(
        "SELECT {TEMPLATE_COLS} FROM templates WHERE id = $1"
    ))
    .bind(template_id)
    .fetch_one(pool)
    .await?;
    let latest: Option<(Value, String)> = sqlx::query_as(
        "SELECT content, schema_version FROM template_versions
         WHERE template_id = $1 ORDER BY version_number DESC LIMIT 1",
    )
    .bind(template_id)
    .fetch_optional(pool)
    .await?;
    let (content, schema_version) = latest.unwrap_or_else(|| (empty_graph(), "1.0".into()));

    Ok(HttpResponse::Ok().json(json!({
        "format": "integrateur-template",
        "export_version": 1,
        "name": template.name,
        "description": template.description,
        "tags": template.tags,
        "schema_version": schema_version,
        "content": content,
    })))
}

#[derive(Deserialize)]
pub struct ImportTemplateRequest {
    pub name: String,
    pub description: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub content: Value,
}

/// POST /api/projects/{id}/templates/import — editor+. Crée un template à
/// partir d'un document exporté (nouvelle entrée, pas d'écrasement).
pub async fn import(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<ImportTemplateRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let project_id = path.into_inner();
    let ws_id = rbac::ws_of_project(pool, project_id).await?;
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Editor).await?;
    let name = non_empty(&body.name, "nom")?;

    let created: Template = sqlx::query_as(&format!(
        "INSERT INTO templates (name, description, project_id, owner_id, tags)
         VALUES ($1, $2, $3, $4, $5) RETURNING {TEMPLATE_COLS}"
    ))
    .bind(&name)
    .bind(body.description.as_deref())
    .bind(project_id)
    .bind(user.0.sub)
    .bind(json!(body.tags))
    .fetch_one(pool)
    .await?;
    insert_version(pool, created.id, &body.content, Some("import"), user.0.sub).await?;
    let refreshed = fetch_template(pool, created.id).await?;
    let missing = connection_warnings(pool, ws_id, &body.content).await;

    crate::audit::record(
        pool,
        Some(ws_id),
        Some(user.0.sub),
        "import",
        "template",
        Some(created.id.to_string()),
        json!({ "name": name }),
    )
    .await;
    Ok(HttpResponse::Created().json(json!({
        "template": refreshed, "missing_connections": missing
    })))
}

#[derive(Deserialize)]
pub struct CopyTemplateRequest {
    pub target_project_id: Uuid,
}

/// POST /api/templates/{id}/copy — copie vers un projet (éventuellement d'un
/// autre workspace). Écrase le template de même nom s'il existe dans la cible.
pub async fn copy(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CopyTemplateRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let source_id = path.into_inner();
    rbac::require_template(pool, source_id, user.0.sub, WsRole::Viewer).await?;
    let target_ws = rbac::ws_of_project(pool, body.target_project_id).await?;
    rbac::require_ws(pool, target_ws, user.0.sub, WsRole::Editor).await?;

    let (template, overwritten, content) =
        copy_template_into_project(pool, source_id, body.target_project_id, user.0.sub).await?;
    let missing = connection_warnings(pool, target_ws, &content).await;

    crate::audit::record(
        pool,
        Some(target_ws),
        Some(user.0.sub),
        "copy",
        "template",
        Some(template.id.to_string()),
        json!({ "source": source_id, "overwritten": overwritten }),
    )
    .await;
    Ok(HttpResponse::Ok().json(json!({
        "template": template, "overwritten": overwritten, "missing_connections": missing
    })))
}

/// Copie le template source dans le projet cible ; écrase (nouvelle version) le
/// template de même nom s'il existe, sinon en crée un. Renvoie aussi le contenu.
pub(crate) async fn copy_template_into_project(
    pool: &sqlx::PgPool,
    source_template_id: Uuid,
    target_project_id: Uuid,
    author_id: Uuid,
) -> Result<(Template, bool, Value), AppError> {
    let source = fetch_template(pool, source_template_id).await?;
    let latest: Option<(Value,)> = sqlx::query_as(
        "SELECT content FROM template_versions WHERE template_id = $1
         ORDER BY version_number DESC LIMIT 1",
    )
    .bind(source_template_id)
    .fetch_optional(pool)
    .await?;
    let content = latest.map(|(c,)| c).unwrap_or_else(empty_graph);

    let existing: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM templates
         WHERE project_id = $1 AND name = $2 AND deleted_at IS NULL LIMIT 1",
    )
    .bind(target_project_id)
    .bind(&source.name)
    .fetch_optional(pool)
    .await?;

    let (target_id, overwritten) = if let Some((id,)) = existing {
        (id, true)
    } else {
        let created: Template = sqlx::query_as(&format!(
            "INSERT INTO templates (name, description, project_id, owner_id, tags)
             VALUES ($1, $2, $3, $4, $5) RETURNING {TEMPLATE_COLS}"
        ))
        .bind(&source.name)
        .bind(source.description.as_deref())
        .bind(target_project_id)
        .bind(author_id)
        .bind(&source.tags)
        .fetch_one(pool)
        .await?;
        (created.id, false)
    };

    let message = if overwritten {
        "copie (écrasement)"
    } else {
        "copie"
    };
    insert_version(pool, target_id, &content, Some(message), author_id).await?;
    let template = fetch_template(pool, target_id).await?;
    Ok((template, overwritten, content))
}

async fn fetch_template(pool: &sqlx::PgPool, id: Uuid) -> Result<Template, AppError> {
    sqlx::query_as(&format!(
        "SELECT {TEMPLATE_COLS} FROM templates WHERE id = $1"
    ))
    .bind(id)
    .fetch_one(pool)
    .await
    .map_err(Into::into)
}

/// `connection_id` référencés dans les nœuds mais absents du workspace cible
/// (les connexions sont scopées par workspace : une copie inter-workspace peut
/// devoir les re-lier). Best-effort, sert d'avertissement.
pub(crate) async fn connection_warnings(
    pool: &sqlx::PgPool,
    ws_id: Uuid,
    content: &Value,
) -> Vec<String> {
    let ids = collect_connection_ids(content);
    if ids.is_empty() {
        return Vec::new();
    }
    let uuids: Vec<Uuid> = ids.iter().filter_map(|s| Uuid::parse_str(s).ok()).collect();
    let present: HashSet<Uuid> = sqlx::query_as::<_, (Uuid,)>(
        "SELECT id FROM connections WHERE workspace_id = $1 AND id = ANY($2)",
    )
    .bind(ws_id)
    .bind(&uuids)
    .fetch_all(pool)
    .await
    .unwrap_or_default()
    .into_iter()
    .map(|(id,)| id)
    .collect();
    ids.into_iter()
        .filter(|raw| match Uuid::parse_str(raw) {
            Ok(u) => !present.contains(&u),
            Err(_) => true, // référence non-UUID → à vérifier manuellement
        })
        .collect()
}

fn collect_connection_ids(content: &Value) -> Vec<String> {
    let mut ids = Vec::new();
    if let Some(nodes) = content.get("nodes").and_then(Value::as_array) {
        for node in nodes {
            let cid = node
                .get("config")
                .and_then(|c| c.get("connection_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some(cid) = cid {
                if !ids.iter().any(|x| x == cid) {
                    ids.push(cid.to_string());
                }
            }
        }
    }
    ids
}

// ---------------------------------------------------------------------------
// Partage : permissions par template (T-031). L'ACL est additive au rôle
// workspace (cf. rbac::require_template) : elle accorde davantage à des
// utilisateurs précis, jamais moins.
// ---------------------------------------------------------------------------

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct TemplateMember {
    pub user_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub permission: String,
}

/// GET /api/templates/{id}/permissions — viewer+. Partages explicites du template.
pub async fn list_permissions(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Viewer).await?;
    let members: Vec<TemplateMember> = sqlx::query_as(
        "SELECT u.id AS user_id, u.email, u.display_name, tp.permission
         FROM template_permissions tp
         JOIN users u ON u.id = tp.user_id
         WHERE tp.template_id = $1
         ORDER BY u.display_name",
    )
    .bind(template_id)
    .fetch_all(pool)
    .await?;
    Ok(HttpResponse::Ok().json(members))
}

#[derive(Deserialize)]
pub struct AddPermissionRequest {
    pub email: String,
    pub permission: String,
}

/// POST /api/templates/{id}/permissions — owner du template ou admin workspace.
/// La cible doit appartenir à l'organisation du workspace. Ré-attribue si déjà
/// partagé (upsert).
pub async fn add_permission(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<AddPermissionRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    let (ws_id, _project_id, _role) =
        rbac::require_template(pool, template_id, user.0.sub, WsRole::Admin).await?;
    let permission = valid_permission(&body.permission)?;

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

    sqlx::query(
        "INSERT INTO template_permissions (template_id, user_id, permission)
         VALUES ($1, $2, $3)
         ON CONFLICT (template_id, user_id) DO UPDATE SET permission = EXCLUDED.permission",
    )
    .bind(template_id)
    .bind(target_id)
    .bind(permission)
    .execute(pool)
    .await?;
    crate::audit::record(
        pool,
        Some(ws_id),
        Some(user.0.sub),
        "share",
        "template",
        Some(template_id.to_string()),
        json!({ "user_id": target_id, "permission": permission }),
    )
    .await;
    Ok(HttpResponse::Created().finish())
}

#[derive(Deserialize)]
pub struct ChangePermissionRequest {
    pub permission: String,
}

/// PUT /api/templates/{id}/permissions/{user_id} — owner du template ou admin ws.
pub async fn change_permission(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
    body: web::Json<ChangePermissionRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (template_id, target_id) = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Admin).await?;
    let permission = valid_permission(&body.permission)?;

    let updated = sqlx::query(
        "UPDATE template_permissions SET permission = $3 WHERE template_id = $1 AND user_id = $2",
    )
    .bind(template_id)
    .bind(target_id)
    .bind(permission)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::NotFound("partage introuvable".into()));
    }
    Ok(HttpResponse::NoContent().finish())
}

/// DELETE /api/templates/{id}/permissions/{user_id} — owner/admin, ou soi-même.
pub async fn remove_permission(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (template_id, target_id) = path.into_inner();
    // Un utilisateur peut toujours retirer son propre partage.
    let min = if target_id == user.0.sub {
        WsRole::Viewer
    } else {
        WsRole::Admin
    };
    rbac::require_template(pool, template_id, user.0.sub, min).await?;

    let deleted =
        sqlx::query("DELETE FROM template_permissions WHERE template_id = $1 AND user_id = $2")
            .bind(template_id)
            .bind(target_id)
            .execute(pool)
            .await?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("partage introuvable".into()));
    }
    Ok(HttpResponse::NoContent().finish())
}

/// Valide une permission ACL de template.
fn valid_permission(permission: &str) -> Result<&'static str, AppError> {
    match permission {
        "owner" => Ok("owner"),
        "editor" => Ok("editor"),
        "viewer" => Ok("viewer"),
        _ => Err(AppError::BadRequest(
            "permission invalide (owner, editor ou viewer)".into(),
        )),
    }
}

// ---------------------------------------------------------------------------

/// Insère une version en transaction : numéro = current_version + 1,
/// verrouillage de la ligne template pour sérialiser les sauvegardes concurrentes.
async fn insert_version(
    pool: &sqlx::PgPool,
    template_id: Uuid,
    content: &Value,
    commit_message: Option<&str>,
    author_id: Uuid,
) -> Result<TemplateVersion, AppError> {
    let hash: String = Sha256::digest(content.to_string().as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();

    let mut tx = pool.begin().await?;
    let row: Option<(i32,)> =
        sqlx::query_as("SELECT current_version FROM templates WHERE id = $1 FOR UPDATE")
            .bind(template_id)
            .fetch_optional(&mut *tx)
            .await?;
    let (current,) = row.ok_or_else(|| AppError::NotFound("template introuvable".into()))?;
    let next = current + 1;

    let version: TemplateVersion = sqlx::query_as(
        "INSERT INTO template_versions
            (template_id, version_number, content, commit_message, author_id, hash_sha256)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING *",
    )
    .bind(template_id)
    .bind(next)
    .bind(content)
    .bind(commit_message)
    .bind(author_id)
    .bind(&hash)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("UPDATE templates SET current_version = $2, updated_at = now() WHERE id = $1")
        .bind(template_id)
        .bind(next)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok(version)
}
