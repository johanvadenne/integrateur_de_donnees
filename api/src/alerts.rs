//! Alertes Ops sur échec d’exécution (FT-76).

use actix_web::{web, HttpResponse};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::access::require_write;
use crate::auth::AuthUser;
use crate::connectors;
use crate::crypto;
use crate::egress;
use crate::error::AppError;
use crate::orgs::{is_admin, require_member};
use crate::state::{AppState, ResourceKind};

#[derive(Serialize)]
pub struct AlertSettingsDto {
    pub enabled: bool,
    pub channel: String,
    pub has_webhook: bool,
    pub slack_connection_id: Option<Uuid>,
    pub slack_channel: Option<String>,
    pub retention_days: i32,
}

#[derive(Deserialize)]
pub struct UpsertAlerts {
    pub enabled: bool,
    #[serde(default = "default_channel")]
    pub channel: String,
    #[serde(default)]
    pub webhook_url: Option<String>,
    #[serde(default)]
    pub slack_connection_id: Option<Uuid>,
    #[serde(default)]
    pub slack_channel: Option<String>,
    #[serde(default)]
    pub retention_days: Option<i32>,
}

fn default_channel() -> String {
    "webhook".into()
}

async fn load_settings(
    state: &AppState,
    environment_id: Uuid,
) -> Result<
    (
        bool,
        String,
        Option<Vec<u8>>,
        Option<Uuid>,
        Option<String>,
        i32,
    ),
    AppError,
> {
    let row = sqlx::query_as::<_, (bool, String, Option<Vec<u8>>, Option<Uuid>, Option<String>, i32)>(
        r#"
        SELECT enabled, channel, webhook_url_enc, slack_connection_id, slack_channel, retention_days
        FROM environment_alert_settings
        WHERE environment_id = $1
        "#,
    )
    .bind(environment_id)
    .fetch_optional(&state.pool)
    .await?;
    Ok(row.unwrap_or((
        false,
        "webhook".into(),
        None,
        None,
        None,
        30,
    )))
}

pub async fn get_settings(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    require_member(&state, environment_id, user.id).await?;
    let (enabled, channel, enc, slack_id, slack_ch, retention) =
        load_settings(&state, environment_id).await?;
    Ok(HttpResponse::Ok().json(AlertSettingsDto {
        enabled,
        channel,
        has_webhook: enc.is_some(),
        slack_connection_id: slack_id,
        slack_channel: slack_ch,
        retention_days: retention,
    }))
}

pub async fn upsert_settings(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<UpsertAlerts>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    let role = require_member(&state, environment_id, user.id).await?;
    if !is_admin(&role) {
        return Err(AppError::Forbidden(
            "seuls les admins d’environnement peuvent configurer les alertes".into(),
        ));
    }
    let channel = body.channel.trim().to_ascii_lowercase();
    if channel != "webhook" && channel != "slack" {
        return Err(AppError::BadRequest("channel invalide (webhook|slack)".into()));
    }
    let retention = body.retention_days.unwrap_or(30).clamp(1, 3650);
    let (_, _, existing_enc, _, _, _) = load_settings(&state, environment_id).await?;
    let enc = if let Some(url) = body.webhook_url.as_deref().map(str::trim).filter(|s| !s.is_empty())
    {
        egress::validate_outbound_url(url)?;
        let cipher = crypto::cipher(&state.encryption_key)?;
        Some(crypto::encrypt(&cipher, url.as_bytes())?)
    } else {
        existing_enc
    };
    if let Some(cid) = body.slack_connection_id {
        require_write(
            &state,
            environment_id,
            user.id,
            ResourceKind::Connection,
            cid,
        )
        .await?;
    }
    sqlx::query(
        r#"
        INSERT INTO environment_alert_settings (
            environment_id, enabled, channel, webhook_url_enc,
            slack_connection_id, slack_channel, retention_days, updated_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, now())
        ON CONFLICT (environment_id) DO UPDATE SET
            enabled = EXCLUDED.enabled,
            channel = EXCLUDED.channel,
            webhook_url_enc = COALESCE(EXCLUDED.webhook_url_enc, environment_alert_settings.webhook_url_enc),
            slack_connection_id = EXCLUDED.slack_connection_id,
            slack_channel = EXCLUDED.slack_channel,
            retention_days = EXCLUDED.retention_days,
            updated_at = now()
        "#,
    )
    .bind(environment_id)
    .bind(body.enabled)
    .bind(&channel)
    .bind(enc)
    .bind(body.slack_connection_id)
    .bind(body.slack_channel.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .bind(retention)
    .execute(&state.pool)
    .await?;
    let (enabled, channel, enc, slack_id, slack_ch, retention) =
        load_settings(&state, environment_id).await?;
    Ok(HttpResponse::Ok().json(AlertSettingsDto {
        enabled,
        channel,
        has_webhook: enc.is_some(),
        slack_connection_id: slack_id,
        slack_channel: slack_ch,
        retention_days: retention,
    }))
}

/// Envoie une alerte test.
pub async fn test_alert(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    require_member(&state, environment_id, user.id).await?;
    notify_failure(
        &state,
        environment_id,
        Uuid::nil(),
        "test",
        "BorderFlow alerte test (FT-76)",
    )
    .await?;
    Ok(HttpResponse::Ok().json(json!({ "ok": true })))
}

/// Appelé après échec d’exécution (best-effort).
pub async fn notify_failure(
    state: &AppState,
    environment_id: Uuid,
    execution_id: Uuid,
    flow_name: &str,
    summary: &str,
) -> Result<(), AppError> {
    let (enabled, channel, enc, slack_id, slack_ch, _) =
        load_settings(state, environment_id).await?;
    if !enabled {
        return Ok(());
    }
    let payload = json!({
        "event": "execution.failed",
        "environment_id": environment_id,
        "execution_id": execution_id,
        "flow": flow_name,
        "error_summary": summary,
    });
    match channel.as_str() {
        "slack" => {
            let Some(cid) = slack_id else {
                return Err(AppError::BadRequest("slack_connection_id requis".into()));
            };
            let (ctype, config, encrypted) =
                crate::connections::load_row(state, environment_id, cid).await?;
            if ctype != "slack" {
                return Err(AppError::BadRequest("connexion Slack requise".into()));
            }
            let credentials = match encrypted {
                Some(b) => crate::connections::decrypt_credentials(state, &b)?,
                None => json!({}),
            };
            let merged = connectors::merge_config_credentials(&config, &credentials);
            let channel = slack_ch.unwrap_or_else(|| "#general".into());
            let text = format!("BorderFlow échec « {flow_name} » : {summary}");
            let headers = vec!["text".into()];
            let rows = vec![vec![text]];
            let mut m = merged;
            if let Some(obj) = m.as_object_mut() {
                obj.insert("channel".into(), Value::String(channel));
            }
            let _ = connectors::slack::write_rows(&m, None, &headers, &rows).await?;
        }
        _ => {
            let Some(bytes) = enc else {
                return Err(AppError::BadRequest("webhook_url manquant".into()));
            };
            let cipher = crypto::cipher(&state.encryption_key)?;
            let url_bytes = crypto::decrypt(&cipher, &bytes)?;
            let url = String::from_utf8(url_bytes)
                .map_err(|_| AppError::BadRequest("webhook_url invalide".into()))?;
            egress::validate_outbound_url(&url)?;
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|_| AppError::Internal)?;
            let resp = client
                .post(&url)
                .json(&payload)
                .send()
                .await
                .map_err(|e| AppError::BadRequest(format!("alerte webhook : {e}")))?;
            if !resp.status().is_success() {
                return Err(AppError::BadRequest(format!(
                    "alerte webhook HTTP {}",
                    resp.status()
                )));
            }
        }
    }
    Ok(())
}

/// FT-77 — purge exécutions au-delà de retention_days.
pub async fn run_retention(state: &AppState, environment_id: Uuid) -> Result<u64, AppError> {
    let (_, _, _, _, _, days) = load_settings(state, environment_id).await?;
    let res = sqlx::query(
        r#"
        DELETE FROM executions
        WHERE environment_id = $1
          AND finished_at IS NOT NULL
          AND finished_at < now() - ($2::text || ' days')::interval
        "#,
    )
    .bind(environment_id)
    .bind(days.to_string())
    .execute(&state.pool)
    .await?;
    Ok(res.rows_affected())
}

pub async fn purge_retention(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    let role = require_member(&state, environment_id, user.id).await?;
    if !is_admin(&role) {
        return Err(AppError::Forbidden("admin requis".into()));
    }
    let n = run_retention(&state, environment_id).await?;
    Ok(HttpResponse::Ok().json(json!({ "deleted": n })))
}
