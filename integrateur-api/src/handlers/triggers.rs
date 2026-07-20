//! Gestion des triggers (T-075/T-078) : CRUD par template, activation,
//! et endpoint webhook public.

use actix_web::{web, HttpRequest, HttpResponse};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::extractor::AuthUser;
use crate::auth::tokens;
use crate::errors::AppError;
use crate::executor;
use crate::models::Trigger;
use crate::rbac::{self, WsRole};
use crate::scheduler;
use crate::AppState;

const SELECT: &str = "SELECT id, template_id, trigger_type, enabled, config, webhook_path,
                             next_run_at, watermark, last_fired_at, created_at
                      FROM triggers";

#[derive(Deserialize)]
pub struct CreateTriggerRequest {
    pub trigger_type: String,
    #[serde(default)]
    pub config: Value,
    pub enabled: Option<bool>,
}

/// Valide la config selon le type et calcule les champs dérivés.
fn validate_config(trigger_type: &str, config: &Value) -> Result<(), AppError> {
    match trigger_type {
        "cron" => {
            let expression = config
                .get("expression")
                .and_then(Value::as_str)
                .ok_or_else(|| AppError::BadRequest("cron : config.expression requise".into()))?;
            scheduler::next_cron_occurrence(expression, Utc::now())
                .map_err(AppError::BadRequest)?;
        }
        "once" => {
            let run_at = config
                .get("run_at")
                .and_then(Value::as_str)
                .ok_or_else(|| AppError::BadRequest("once : config.run_at requis (ISO 8601)".into()))?;
            DateTime::parse_from_rfc3339(run_at).map_err(|_| {
                AppError::BadRequest("once : run_at invalide (format ISO 8601 attendu)".into())
            })?;
        }
        "webhook" => {
            // Chemin personnalisé optionnel (publication API, retour test) :
            // URL stable /api/hooks/<path> — sinon un jeton aléatoire.
            if let Some(path) = config.get("path").and_then(Value::as_str) {
                let valid = (3..=64).contains(&path.len())
                    && path
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
                    && path.chars().next().is_some_and(|c| c.is_ascii_alphanumeric());
                if !valid {
                    return Err(AppError::BadRequest(
                        "webhook : chemin invalide (3-64 car., minuscules/chiffres/-/_)".into(),
                    ));
                }
            }
        }
        "file_watcher" => {
            let path = config
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| AppError::BadRequest("file_watcher : config.path requis".into()))?;
            let p = std::path::Path::new(path);
            if p.is_absolute()
                || p.components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return Err(AppError::BadRequest(
                    "file_watcher : chemin relatif à DATA_DIR requis (pas de ..)".into(),
                ));
            }
        }
        "db_listen" => {
            let channel = config
                .get("channel")
                .and_then(Value::as_str)
                .ok_or_else(|| AppError::BadRequest("db_listen : config.channel requis".into()))?;
            if !scheduler::valid_channel(channel) {
                return Err(AppError::BadRequest(
                    "db_listen : canal invalide (minuscules, chiffres, _)".into(),
                ));
            }
        }
        "connector_watch" => {
            let source = config
                .get("source")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    AppError::BadRequest("connector_watch : config.source requis".into())
                })?;
            if !scheduler::WATCH_SOURCES.contains(&source) {
                return Err(AppError::BadRequest(format!(
                    "connector_watch : source inconnue « {source} » ({})",
                    scheduler::WATCH_SOURCES.join(", ")
                )));
            }
            let conn = config.get("connection_id").and_then(Value::as_str);
            let conn = conn.ok_or_else(|| {
                AppError::BadRequest("connector_watch : config.connection_id requis".into())
            })?;
            Uuid::parse_str(conn).map_err(|_| {
                AppError::BadRequest("connector_watch : connection_id invalide (UUID)".into())
            })?;
            if source == "discord"
                && config
                    .get("channel_id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .is_none()
            {
                return Err(AppError::BadRequest(
                    "connector_watch (discord) : config.channel_id requis".into(),
                ));
            }
        }
        other => {
            return Err(AppError::BadRequest(format!(
                "type de trigger inconnu : {other} (cron, once, webhook, file_watcher, db_listen, connector_watch)"
            )));
        }
    }
    Ok(())
}

/// POST /api/templates/{id}/triggers — editor+.
/// Pour un webhook, la réponse contient `secret` et `url` — le secret n'est
/// jamais restitué ensuite (seul son hash est stocké).
pub async fn create(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreateTriggerRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    let (ws_id, _project_id, _role) =
        rbac::require_template(pool, template_id, user.0.sub, WsRole::Editor).await?;

    validate_config(&body.trigger_type, &body.config)?;
    let enabled = body.enabled.unwrap_or(true);

    // connector_watch : la connexion doit exister dans le workspace du template.
    if body.trigger_type == "connector_watch" {
        let conn_id = Uuid::parse_str(body.config["connection_id"].as_str().expect("validé"))
            .expect("validé");
        let found: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM connections WHERE id = $1 AND workspace_id = $2")
                .bind(conn_id)
                .bind(ws_id)
                .fetch_optional(pool)
                .await?;
        if found.is_none() {
            return Err(AppError::BadRequest(
                "connector_watch : connexion introuvable dans ce workspace".into(),
            ));
        }
    }

    // Champs dérivés par type
    let next_run_at = match body.trigger_type.as_str() {
        "cron" => {
            let expression = body.config["expression"].as_str().expect("validé");
            Some(scheduler::next_cron_occurrence(expression, Utc::now()).expect("validé"))
        }
        "once" => {
            let run_at = body.config["run_at"].as_str().expect("validé");
            Some(DateTime::parse_from_rfc3339(run_at).expect("validé").with_timezone(&Utc))
        }
        // Premier poll (initialisation du curseur) dès le prochain tick
        "connector_watch" => Some(Utc::now()),
        _ => None,
    };
    let watermark = (body.trigger_type == "file_watcher").then(Utc::now);
    let (webhook_path, secret, secret_hash) = if body.trigger_type == "webhook" {
        let path = match body.config.get("path").and_then(Value::as_str) {
            Some(custom) => {
                let taken: Option<(Uuid,)> = sqlx::query_as(
                    "SELECT id FROM triggers WHERE trigger_type = 'webhook' AND webhook_path = $1",
                )
                .bind(custom)
                .fetch_optional(pool)
                .await?;
                if taken.is_some() {
                    return Err(AppError::Conflict(format!(
                        "l'URL /api/hooks/{custom} est déjà utilisée — choisissez un autre chemin"
                    )));
                }
                custom.to_string()
            }
            None => tokens::generate()[..24].to_string(),
        };
        let secret = tokens::generate();
        (
            Some(path),
            Some(secret.clone()),
            Some(tokens::hash(&secret)),
        )
    } else {
        (None, None, None)
    };

    let trigger: Trigger = sqlx::query_as(&format!(
        "INSERT INTO triggers
            (template_id, trigger_type, enabled, config, webhook_path, secret_hash,
             next_run_at, watermark, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         RETURNING {}",
        SELECT.replace("SELECT", "").replace("FROM triggers", "")
    ))
    .bind(template_id)
    .bind(&body.trigger_type)
    .bind(enabled)
    .bind(&body.config)
    .bind(&webhook_path)
    .bind(&secret_hash)
    .bind(next_run_at)
    .bind(watermark)
    .bind(user.0.sub)
    .fetch_one(pool)
    .await?;

    crate::audit::record(
        pool,
        Some(ws_id),
        Some(user.0.sub),
        "create",
        "trigger",
        Some(trigger.id.to_string()),
        json!({ "trigger_type": trigger.trigger_type, "template_id": template_id }),
    )
    .await;

    let mut response = serde_json::to_value(&trigger).expect("sérialisable");
    if let (Some(secret), Some(path)) = (secret, &trigger.webhook_path) {
        response["secret"] = json!(secret);
        response["url"] = json!(format!("/api/hooks/{path}"));
    }
    Ok(HttpResponse::Created().json(response))
}

/// GET /api/templates/{id}/triggers — viewer+.
pub async fn list(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let template_id = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Viewer).await?;

    let triggers: Vec<Trigger> = sqlx::query_as(&format!(
        "{SELECT} WHERE template_id = $1 ORDER BY created_at"
    ))
    .bind(template_id)
    .fetch_all(pool)
    .await?;
    Ok(HttpResponse::Ok().json(triggers))
}

/// GET /api/workspaces/{id}/schedules — viewer+. Toutes les planifications
/// (cron + one-off) du workspace, enrichies du nom du template et du projet.
/// Vue dédiée « Planification » : on réutilise les endpoints triggers par
/// template pour créer/basculer/éditer/supprimer.
pub async fn list_schedules(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;

    let rows: Vec<(Value,)> = sqlx::query_as(
        "SELECT to_jsonb(x) FROM (
            SELECT tr.id, tr.template_id, t.name AS template_name, p.name AS project_name,
                   tr.trigger_type, tr.enabled, tr.config, tr.next_run_at,
                   tr.last_fired_at, tr.created_at
            FROM triggers tr
            JOIN templates t ON t.id = tr.template_id AND t.deleted_at IS NULL
            JOIN projects p ON p.id = t.project_id
            WHERE p.workspace_id = $1 AND tr.trigger_type IN ('cron', 'once')
            ORDER BY tr.enabled DESC, tr.next_run_at NULLS LAST, tr.created_at DESC
        ) x",
    )
    .bind(ws_id)
    .fetch_all(pool)
    .await?;
    let items: Vec<Value> = rows.into_iter().map(|(v,)| v).collect();
    Ok(HttpResponse::Ok().json(items))
}

#[derive(Deserialize)]
pub struct UpdateTriggerRequest {
    pub config: Option<Value>,
    pub enabled: Option<bool>,
}

/// PUT /api/templates/{id}/triggers/{trigger_id} — editor+.
pub async fn update(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
    body: web::Json<UpdateTriggerRequest>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (template_id, trigger_id) = path.into_inner();
    rbac::require_template(pool, template_id, user.0.sub, WsRole::Editor).await?;

    let existing: Option<(String, Value)> = sqlx::query_as(
        "SELECT trigger_type, config FROM triggers WHERE id = $1 AND template_id = $2",
    )
    .bind(trigger_id)
    .bind(template_id)
    .fetch_optional(pool)
    .await?;
    let (trigger_type, old_config) =
        existing.ok_or_else(|| AppError::NotFound("trigger introuvable".into()))?;

    let config = body.config.clone().unwrap_or(old_config);
    validate_config(&trigger_type, &config)?;
    let next_run_at = match trigger_type.as_str() {
        "cron" => {
            let expression = config["expression"].as_str().expect("validé");
            Some(scheduler::next_cron_occurrence(expression, Utc::now()).expect("validé"))
        }
        "once" => {
            let run_at = config["run_at"].as_str().expect("validé");
            Some(DateTime::parse_from_rfc3339(run_at).expect("validé").with_timezone(&Utc))
        }
        "connector_watch" => Some(Utc::now()),
        _ => None,
    };

    let trigger: Trigger = sqlx::query_as(&format!(
        "UPDATE triggers SET
            config = $3,
            enabled = COALESCE($4, enabled),
            next_run_at = COALESCE($5, next_run_at),
            updated_at = now()
         WHERE id = $1 AND template_id = $2
         RETURNING {}",
        SELECT.replace("SELECT", "").replace("FROM triggers", "")
    ))
    .bind(trigger_id)
    .bind(template_id)
    .bind(&config)
    .bind(body.enabled)
    .bind(next_run_at)
    .fetch_one(pool)
    .await?;
    Ok(HttpResponse::Ok().json(trigger))
}

/// DELETE /api/templates/{id}/triggers/{trigger_id} — editor+.
pub async fn delete(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (template_id, trigger_id) = path.into_inner();
    let (ws_id, _project_id, _role) =
        rbac::require_template(pool, template_id, user.0.sub, WsRole::Editor).await?;

    let deleted = sqlx::query("DELETE FROM triggers WHERE id = $1 AND template_id = $2")
        .bind(trigger_id)
        .bind(template_id)
        .execute(pool)
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("trigger introuvable".into()));
    }
    crate::audit::record(
        pool,
        Some(ws_id),
        Some(user.0.sub),
        "delete",
        "trigger",
        Some(trigger_id.to_string()),
        json!({ "template_id": template_id }),
    )
    .await;
    Ok(HttpResponse::NoContent().finish())
}

/// PUT /api/templates/{id}/triggers/{trigger_id}/toggle — editor+.
pub async fn toggle(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (template_id, trigger_id) = path.into_inner();
    let (ws_id, _project_id, _role) =
        rbac::require_template(pool, template_id, user.0.sub, WsRole::Editor).await?;

    // Réactivation d'un cron : repartir d'une échéance future (pas de rattrapage)
    let trigger: Option<Trigger> = sqlx::query_as(&format!(
        "UPDATE triggers SET
            enabled = NOT enabled,
            next_run_at = CASE
                WHEN trigger_type = 'cron' AND NOT enabled THEN next_run_at
                ELSE next_run_at
            END,
            updated_at = now()
         WHERE id = $1 AND template_id = $2
         RETURNING {}",
        SELECT.replace("SELECT", "").replace("FROM triggers", "")
    ))
    .bind(trigger_id)
    .bind(template_id)
    .fetch_optional(pool)
    .await?;
    let mut trigger = trigger.ok_or_else(|| AppError::NotFound("trigger introuvable".into()))?;

    // Si on vient de réactiver un cron, recalcule la prochaine échéance
    if trigger.enabled && trigger.trigger_type == "cron" {
        if let Some(expression) = trigger.config.get("expression").and_then(Value::as_str) {
            if let Ok(next) = scheduler::next_cron_occurrence(expression, Utc::now()) {
                sqlx::query("UPDATE triggers SET next_run_at = $2 WHERE id = $1")
                    .bind(trigger_id)
                    .bind(next)
                    .execute(pool)
                    .await?;
                trigger.next_run_at = Some(next);
            }
        }
    }
    crate::audit::record(
        pool,
        Some(ws_id),
        Some(user.0.sub),
        "toggle",
        "trigger",
        Some(trigger_id.to_string()),
        json!({ "enabled": trigger.enabled }),
    )
    .await;
    Ok(HttpResponse::Ok().json(trigger))
}

/// POST /api/hooks/{path} — endpoint PUBLIC (T-075). Authentification par
/// secret (header `X-Webhook-Secret`), body JSON injecté comme variable
/// `webhook_payload`.
pub async fn receive_webhook(
    state: web::Data<AppState>,
    request: HttpRequest,
    path: web::Path<String>,
    body: Option<web::Json<Value>>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let hook_path = path.into_inner();

    let row: Option<(Uuid, Uuid, Option<String>, bool)> = sqlx::query_as(
        "SELECT id, template_id, secret_hash, enabled FROM triggers
         WHERE trigger_type = 'webhook' AND webhook_path = $1",
    )
    .bind(&hook_path)
    .fetch_optional(pool)
    .await?;
    // 404 indistinct : ne pas révéler l'existence d'un hook désactivé
    let (trigger_id, template_id, secret_hash, enabled) =
        row.ok_or_else(|| AppError::NotFound("webhook inconnu".into()))?;
    if !enabled {
        return Err(AppError::NotFound("webhook inconnu".into()));
    }

    if let Some(expected) = secret_hash {
        let provided = request
            .headers()
            .get("X-Webhook-Secret")
            .and_then(|v| v.to_str().ok())
            .ok_or(AppError::Unauthorized)?;
        if tokens::hash(provided) != expected {
            return Err(AppError::Unauthorized);
        }
    }

    let payload = body.map(|b| b.into_inner()).unwrap_or(Value::Null);
    // Paramètres d'appel (retour test) : les champs primitifs de l'objet JSON
    // deviennent des variables individuelles ({{var.nom}}), en plus du payload
    // complet dans {{var.webhook_payload}}.
    let mut variables =
        std::collections::HashMap::from([("webhook_payload".to_string(), payload.to_string())]);
    if let Some(object) = payload.as_object() {
        for (key, value) in object {
            let text = match value {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                _ => continue,
            };
            variables.entry(key.clone()).or_insert(text);
        }
    }

    sqlx::query("UPDATE triggers SET last_fired_at = now() WHERE id = $1")
        .bind(trigger_id)
        .execute(pool)
        .await?;
    let execution_id = executor::start_execution(
        &state,
        template_id,
        None,
        "webhook",
        "dev",
        executor::ExecOptions::with_variables(variables),
    )
    .await?;

    Ok(HttpResponse::Accepted().json(json!({
        "execution_id": execution_id,
        "status": "queued",
    })))
}
