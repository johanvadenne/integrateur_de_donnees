//! Slack Events API inbound (FT-71) — signature v0, url_verification, message → start_run.

use actix_web::{web, HttpRequest, HttpResponse};
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

use crate::access::require_write;
use crate::auth::AuthUser;
use crate::connectors::tabular_json::docs_to_tabular;
use crate::crypto;
use crate::error::AppError;
use crate::executions;
use crate::orgs::require_member;
use crate::state::{AppState, ResourceKind};

type HmacSha256 = Hmac<Sha256>;

fn rate_limit_slack(app_id: Uuid) -> Result<(), AppError> {
    static MAP: OnceLock<Mutex<HashMap<Uuid, (Instant, u32)>>> = OnceLock::new();
    let map = MAP.get_or_init(|| Mutex::new(HashMap::new()));
    let mut g = map.lock().map_err(|_| AppError::Internal)?;
    let now = Instant::now();
    let entry = g.entry(app_id).or_insert((now, 0));
    if now.duration_since(entry.0) > Duration::from_secs(60) {
        *entry = (now, 1);
        return Ok(());
    }
    if entry.1 >= 60 {
        return Err(AppError::BadRequest("Slack Events rate limit".into()));
    }
    entry.1 += 1;
    Ok(())
}

fn verify_slack_signature(
    signing_secret: &[u8],
    timestamp: &str,
    body: &[u8],
    signature: &str,
) -> bool {
    let ts: i64 = match timestamp.parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    if (now - ts).abs() > 60 * 5 {
        return false;
    }
    let basestring = format!("v0:{timestamp}:{}", String::from_utf8_lossy(body));
    let Ok(mut mac) = HmacSha256::new_from_slice(signing_secret) else {
        return false;
    };
    mac.update(basestring.as_bytes());
    let expected = format!("v0={}", hex::encode(mac.finalize().into_bytes()));
    expected == signature
}

#[derive(serde::Deserialize)]
pub struct UpsertSlackApp {
    pub flow_id: Uuid,
    pub signing_secret: String,
}

/// POST /api/environments/{id}/slack-apps — lie un flow + signing_secret.
pub async fn upsert_app(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<UpsertSlackApp>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    require_member(&state, environment_id, user.id).await?;
    let (folder_id, env): (Uuid, Uuid) = sqlx::query_as(
        r#"
        SELECT fl.folder_id, b.environment_id
        FROM flows fl
        JOIN folders f ON f.id = fl.folder_id
        JOIN projects p ON p.id = f.project_id
        JOIN branches b ON b.id = p.branch_id
        WHERE fl.id = $1
        "#,
    )
    .bind(body.flow_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("flux introuvable".into()))?;
    if env != environment_id {
        return Err(AppError::NotFound("flux introuvable".into()));
    }
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;
    if body.signing_secret.trim().is_empty() {
        return Err(AppError::BadRequest("signing_secret requis".into()));
    }
    let cipher = crypto::cipher(&state.encryption_key)?;
    let enc = crypto::encrypt(&cipher, body.signing_secret.as_bytes())?;
    let id = Uuid::new_v4();
    let app_id = sqlx::query_scalar::<_, Uuid>(
        r#"
        INSERT INTO slack_event_apps (id, flow_id, environment_id, signing_secret_enc, enabled, created_by)
        VALUES ($1, $2, $3, $4, true, $5)
        ON CONFLICT (flow_id) DO UPDATE SET
            signing_secret_enc = EXCLUDED.signing_secret_enc,
            enabled = true,
            created_by = EXCLUDED.created_by
        RETURNING id
        "#,
    )
    .bind(id)
    .bind(body.flow_id)
    .bind(environment_id)
    .bind(enc)
    .bind(user.id)
    .fetch_one(&state.pool)
    .await?;
    Ok(HttpResponse::Ok().json(json!({
        "id": app_id,
        "flow_id": body.flow_id,
        "url_path": format!("/api/slack/events/{app_id}"),
        "message": "Configurez cette URL dans Slack Event Subscriptions."
    })))
}

/// POST /api/slack/events/{id}
pub async fn ingest(
    state: web::Data<AppState>,
    path: web::Path<Uuid>,
    req: HttpRequest,
    body: web::Bytes,
) -> Result<HttpResponse, AppError> {
    let app_id = path.into_inner();
    rate_limit_slack(app_id)?;

    let (flow_id, environment_id, created_by, signing_enc, enabled, draft_graph, published_version) =
        sqlx::query_as::<_, (Uuid, Uuid, Uuid, Vec<u8>, bool, Value, Option<i32>)>(
            r#"
            SELECT sa.flow_id, sa.environment_id, fl.created_by, sa.signing_secret_enc, sa.enabled,
                   fl.graph, fl.published_version
            FROM slack_event_apps sa
            JOIN flows fl ON fl.id = sa.flow_id
            WHERE sa.id = $1
            "#,
        )
        .bind(app_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Slack app introuvable".into()))?;

    if !enabled {
        return Err(AppError::Forbidden("Slack app désactivée".into()));
    }

    let ts = req
        .headers()
        .get("X-Slack-Request-Timestamp")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let sig = req
        .headers()
        .get("X-Slack-Signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let cipher = crypto::cipher(&state.encryption_key)?;
    let secret = crypto::decrypt(&cipher, &signing_enc)?;
    if !verify_slack_signature(&secret, ts, &body, sig) {
        return Err(AppError::Unauthorized("signature Slack invalide".into()));
    }

    let payload: Value = serde_json::from_slice(&body)
        .map_err(|e| AppError::BadRequest(format!("JSON Slack : {e}")))?;

    if payload.get("type").and_then(Value::as_str) == Some("url_verification") {
        let challenge = payload.get("challenge").cloned().unwrap_or(Value::Null);
        return Ok(HttpResponse::Ok().json(json!({ "challenge": challenge })));
    }

    let event = payload.get("event").cloned().unwrap_or(Value::Null);
    let etype = event.get("type").and_then(Value::as_str).unwrap_or("");
    if etype != "message" && etype != "app_mention" {
        return Ok(HttpResponse::Ok().json(json!({ "ok": true, "ignored": etype })));
    }
    if event.get("bot_id").is_some()
        || event.get("subtype").and_then(Value::as_str) == Some("bot_message")
    {
        return Ok(HttpResponse::Ok().json(json!({ "ok": true, "ignored": "bot" })));
    }

    let graph = if let Some(ver) = published_version {
        sqlx::query_scalar::<_, Value>(
            "SELECT graph FROM flow_versions WHERE flow_id = $1 AND version = $2",
        )
        .bind(flow_id)
        .bind(ver)
        .fetch_optional(&state.pool)
        .await?
        .unwrap_or(draft_graph)
    } else {
        draft_graph
    };

    let tabular = docs_to_tabular(&[event]);
    let graph = crate::webhooks::inject_rows_for_trigger(&graph, tabular);
    let accepted = executions::start_run(
        state.clone(),
        created_by,
        flow_id,
        environment_id,
        graph,
        "slack_events",
    )
    .await?;
    Ok(HttpResponse::Accepted().json(accepted))
}
