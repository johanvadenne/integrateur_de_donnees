//! Webhooks inbound (FT-34) — POST public sur flux publié.

use actix_web::{web, HttpRequest, HttpResponse};
use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use hmac::{Hmac, Mac};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::Deserialize;
use serde_json::{json, Value};
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

use crate::access::{require_read, require_write};
use crate::auth::AuthUser;
use crate::connectors::tabular_json::docs_to_tabular;
use crate::crypto;
use crate::error::AppError;
use crate::executions;
use crate::orgs::require_member;
use crate::state::{AppState, ResourceKind};

const DEFAULT_SIGNATURE_HEADER: &str = "X-BorderFlow-Signature";

fn parse_hmac_algo(raw: &str) -> Result<&'static str, AppError> {
    match raw.to_ascii_lowercase().as_str() {
        "sha256" => Ok("sha256"),
        "sha1" => Ok("sha1"),
        "sha512" => Ok("sha512"),
        _ => Err(AppError::BadRequest(
            "hmac_algo invalide (sha256|sha1|sha512)".into(),
        )),
    }
}

fn normalize_signature_header(raw: &str) -> Result<String, AppError> {
    let h = raw.trim();
    if h.is_empty() || h.len() > 128 {
        return Err(AppError::BadRequest("signature_header invalide".into()));
    }
    if h.chars()
        .any(|c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    {
        return Err(AppError::BadRequest("signature_header invalide".into()));
    }
    Ok(h.to_string())
}

async fn record_ingest_event(
    pool: &sqlx::PgPool,
    hook_id: Uuid,
    environment_id: Uuid,
    ok: bool,
    reason: &str,
) {
    let _ = sqlx::query(
        r#"
        INSERT INTO webhook_ingest_events (hook_id, environment_id, ok, reason)
        VALUES ($1, $2, $3, $4)
        "#,
    )
    .bind(hook_id)
    .bind(environment_id)
    .bind(ok)
    .bind(reason)
    .execute(pool)
    .await;
}

async fn flow_folder_env(
    state: &AppState,
    flow_id: Uuid,
) -> Result<(Uuid, Uuid), AppError> {
    sqlx::query_as::<_, (Uuid, Uuid)>(
        r#"
        SELECT fl.folder_id, b.environment_id
        FROM flows fl
        JOIN folders f ON f.id = fl.folder_id
        JOIN projects p ON p.id = f.project_id
        JOIN branches b ON b.id = p.branch_id
        WHERE fl.id = $1
        "#,
    )
    .bind(flow_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("flux introuvable".into()))
}

fn hash_secret(plain: &str) -> Result<String, AppError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(plain.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| AppError::Internal)
}

fn verify_secret(plain: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(plain.as_bytes(), &parsed)
        .is_ok()
}

fn new_plain_secret() -> String {
    let mut raw = [0u8; 32];
    OsRng.fill_bytes(&mut raw);
    let hex: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    format!("bfwh_{hex}")
}

fn rate_limit_hook(hook_id: Uuid) -> Result<(), AppError> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};
    static STATE: OnceLock<Mutex<HashMap<Uuid, Vec<Instant>>>> = OnceLock::new();
    let map = STATE.get_or_init(|| Mutex::new(HashMap::new()));
    let max = std::env::var("RATE_LIMIT_WEBHOOK_PER_MIN")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(60);
    let Ok(mut guard) = map.lock() else {
        return Ok(());
    };
    let now = Instant::now();
    let entry = guard.entry(hook_id).or_default();
    entry.retain(|t| now.duration_since(*t) < Duration::from_secs(60));
    if entry.len() >= max {
        return Err(AppError::TooManyRequests(
            "rate limit webhook dépassé".into(),
        ));
    }
    entry.push(now);
    Ok(())
}

fn inject_webhook_rows(graph: &Value, tabular: Vec<Vec<String>>) -> Value {
    inject_rows_for_trigger(graph, tabular)
}

/// Injecte des lignes tabulaires dans le graphe (webhook / Slack Events).
pub fn inject_rows_for_trigger(graph: &Value, tabular: Vec<Vec<String>>) -> Value {
    let mut g = graph.clone();
    if let Some(obj) = g.as_object_mut() {
        obj.insert("_webhook_rows".into(), json!(tabular));
    }
    g
}

fn replay_store() -> &'static Mutex<HashMap<(Uuid, String), Instant>> {
    static S: OnceLock<Mutex<HashMap<(Uuid, String), Instant>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

fn check_replay(hook_id: Uuid, nonce: &str) -> Result<(), AppError> {
    let Ok(mut map) = replay_store().lock() else {
        return Ok(());
    };
    let now = Instant::now();
    map.retain(|_, t| now.duration_since(*t) < Duration::from_secs(300));
    let key = (hook_id, nonce.to_string());
    if map.contains_key(&key) {
        return Err(AppError::BadRequest("replay webhook détecté".into()));
    }
    map.insert(key, now);
    Ok(())
}

fn strip_sig_prefix<'a>(raw: &'a str, algo: &str) -> &'a str {
    let trimmed = raw.trim();
    let prefix = format!("{algo}=");
    trimmed
        .strip_prefix(&prefix)
        .or_else(|| trimmed.strip_prefix(&prefix.to_ascii_uppercase()))
        .unwrap_or(trimmed)
}

fn verify_hmac_algo(key: &[u8], body: &[u8], signature_hex: &str, algo: &str) -> bool {
    let Ok(sig) = hex::decode(signature_hex.trim()) else {
        return false;
    };
    macro_rules! verify {
        ($t:ty) => {{
            let Ok(mut mac) = Hmac::<$t>::new_from_slice(key) else {
                return false;
            };
            mac.update(body);
            mac.verify_slice(&sig).is_ok()
        }};
    }
    match algo {
        "sha256" => verify!(Sha256),
        "sha1" => verify!(Sha1),
        "sha512" => verify!(Sha512),
        _ => false,
    }
}

/// POST /api/hooks/{id} — public, secret header ou HMAC.
pub async fn ingest(
    state: web::Data<AppState>,
    path: web::Path<Uuid>,
    req: HttpRequest,
    body_bytes: web::Bytes,
) -> Result<HttpResponse, AppError> {
    let hook_id = path.into_inner();

    let row = sqlx::query_as::<
        _,
        (
            Uuid,
            Uuid,
            Uuid,
            String,
            bool,
            String,
            Option<Vec<u8>>,
            String,
            String,
            bool,
            Option<i32>,
            Value,
            Uuid,
        ),
    >(
        r#"
        SELECT w.id, w.flow_id, w.environment_id, w.secret_hash, w.enabled,
               COALESCE(w.auth_mode, 'secret'), w.signing_secret_enc,
               COALESCE(w.hmac_algo, 'sha256'),
               COALESCE(w.signature_header, 'X-BorderFlow-Signature'),
               f.published, f.published_version, f.graph, f.created_by
        FROM flow_webhooks w
        JOIN flows f ON f.id = w.flow_id
        WHERE w.id = $1
        "#,
    )
    .bind(hook_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("webhook introuvable".into()))?;

    let (
        _id,
        flow_id,
        environment_id,
        secret_hash,
        enabled,
        auth_mode,
        signing_enc,
        hmac_algo,
        signature_header,
        published,
        published_version,
        draft_graph,
        created_by,
    ) = row;

    if let Err(e) = rate_limit_hook(hook_id) {
        if let AppError::TooManyRequests(ref msg) = e {
            record_ingest_event(&state.pool, hook_id, environment_id, false, msg).await;
        }
        return Err(e);
    }

    if !enabled || !published {
        let reason = "webhook ou flux non publié";
        record_ingest_event(&state.pool, hook_id, environment_id, false, reason).await;
        return Err(AppError::Forbidden(reason.into()));
    }

    if auth_mode == "hmac" {
        let sig_raw = req
            .headers()
            .get(signature_header.as_str())
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let sig = strip_sig_prefix(sig_raw, &hmac_algo);
        let nonce = req
            .headers()
            .get("X-BorderFlow-Nonce")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let ts = req
            .headers()
            .get("X-BorderFlow-Timestamp")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if nonce.is_empty() || (now - ts).abs() > 300 {
            record_ingest_event(
                &state.pool,
                hook_id,
                environment_id,
                false,
                "HMAC timestamp/nonce invalide",
            )
            .await;
            return Err(AppError::Unauthorized(
                "HMAC timestamp/nonce invalide".into(),
            ));
        }
        if let Err(e) = check_replay(hook_id, nonce) {
            record_ingest_event(
                &state.pool,
                hook_id,
                environment_id,
                false,
                "replay webhook détecté",
            )
            .await;
            return Err(e);
        }
        let Some(enc) = signing_enc else {
            record_ingest_event(
                &state.pool,
                hook_id,
                environment_id,
                false,
                "clé HMAC absente",
            )
            .await;
            return Err(AppError::Unauthorized("clé HMAC absente".into()));
        };
        let cipher = crypto::cipher(&state.encryption_key)?;
        let key = crypto::decrypt(&cipher, &enc)?;
        if !verify_hmac_algo(&key, &body_bytes, sig, &hmac_algo) {
            record_ingest_event(
                &state.pool,
                hook_id,
                environment_id,
                false,
                "signature HMAC invalide",
            )
            .await;
            return Err(AppError::Unauthorized("signature HMAC invalide".into()));
        }
    } else {
        let secret = req
            .headers()
            .get("X-BorderFlow-Secret")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if secret.is_empty() || !verify_secret(secret, &secret_hash) {
            record_ingest_event(
                &state.pool,
                hook_id,
                environment_id,
                false,
                "secret webhook invalide",
            )
            .await;
            return Err(AppError::Unauthorized("secret webhook invalide".into()));
        }
    }

    let graph = if let Some(ver) = published_version {
        sqlx::query_scalar::<_, Value>(
            r#"
            SELECT graph FROM flow_versions
            WHERE flow_id = $1 AND version = $2
            "#,
        )
        .bind(flow_id)
        .bind(ver)
        .fetch_optional(&state.pool)
        .await?
        .unwrap_or(draft_graph)
    } else {
        draft_graph
    };

    let body: Value = if body_bytes.is_empty() {
        Value::Null
    } else {
        match serde_json::from_slice(&body_bytes) {
            Ok(v) => v,
            Err(e) => {
                let msg = format!("JSON webhook : {e}");
                record_ingest_event(&state.pool, hook_id, environment_id, false, &msg).await;
                return Err(AppError::BadRequest(msg));
            }
        }
    };
    let docs = match body {
        Value::Array(items) => items,
        Value::Object(o) => vec![Value::Object(o)],
        other => vec![other],
    };
    let tabular = docs_to_tabular(&docs);
    let graph = inject_webhook_rows(&graph, tabular);

    let accepted = executions::start_run(
        state.clone(),
        created_by,
        flow_id,
        environment_id,
        graph,
        "webhook",
    )
    .await?;
    record_ingest_event(&state.pool, hook_id, environment_id, true, "accepted").await;
    Ok(HttpResponse::Accepted().json(accepted))
}

#[derive(Deserialize)]
pub struct CreateWebhook {
    pub flow_id: Uuid,
    #[serde(default)]
    pub auth_mode: Option<String>,
    #[serde(default)]
    pub hmac_algo: Option<String>,
    #[serde(default)]
    pub signature_header: Option<String>,
}

#[derive(Deserialize)]
pub struct ListWebhookEventsQuery {
    pub ok: Option<bool>,
    pub hook_id: Option<Uuid>,
    pub limit: Option<i64>,
}

/// POST /api/environments/{id}/webhooks — auth, crée ou régénère le secret.
pub async fn create_or_rotate(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<CreateWebhook>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    let _ = require_member(&state, environment_id, user.id).await?;
    let (folder_id, env_of_flow) = flow_folder_env(&state, body.flow_id).await?;
    if env_of_flow != environment_id {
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

    let published: bool = sqlx::query_scalar(
        "SELECT published FROM flows WHERE id = $1",
    )
    .bind(body.flow_id)
    .fetch_one(&state.pool)
    .await?;
    if !published {
        return Err(AppError::BadRequest(
            "publiez le flux avant de créer un webhook".into(),
        ));
    }

    let auth_mode = body
        .auth_mode
        .as_deref()
        .unwrap_or("secret")
        .to_ascii_lowercase();
    if auth_mode != "secret" && auth_mode != "hmac" {
        return Err(AppError::BadRequest(
            "auth_mode invalide (secret|hmac)".into(),
        ));
    }
    let hmac_algo = parse_hmac_algo(
        body
            .hmac_algo
            .as_deref()
            .unwrap_or("sha256"),
    )?;
    let signature_header = normalize_signature_header(
        body
            .signature_header
            .as_deref()
            .unwrap_or(DEFAULT_SIGNATURE_HEADER),
    )?;
    let plain = new_plain_secret();
    let secret_hash = hash_secret(&plain)?;
    let signing_enc = if auth_mode == "hmac" {
        let cipher = crypto::cipher(&state.encryption_key)?;
        Some(crypto::encrypt(&cipher, plain.as_bytes())?)
    } else {
        None
    };
    let id = Uuid::new_v4();

    let hook_id = sqlx::query_scalar::<_, Uuid>(
        r#"
        INSERT INTO flow_webhooks (
            id, flow_id, environment_id, secret_hash, enabled, created_by,
            auth_mode, signing_secret_enc, hmac_algo, signature_header
        )
        VALUES ($1, $2, $3, $4, true, $5, $6, $7, $8, $9)
        ON CONFLICT (flow_id) DO UPDATE SET
            secret_hash = EXCLUDED.secret_hash,
            enabled = true,
            created_by = EXCLUDED.created_by,
            auth_mode = EXCLUDED.auth_mode,
            signing_secret_enc = EXCLUDED.signing_secret_enc,
            hmac_algo = EXCLUDED.hmac_algo,
            signature_header = EXCLUDED.signature_header
        RETURNING id
        "#,
    )
    .bind(id)
    .bind(body.flow_id)
    .bind(environment_id)
    .bind(&secret_hash)
    .bind(user.id)
    .bind(&auth_mode)
    .bind(signing_enc)
    .bind(hmac_algo)
    .bind(&signature_header)
    .fetch_one(&state.pool)
    .await?;

    Ok(HttpResponse::Ok().json(json!({
        "id": hook_id,
        "flow_id": body.flow_id,
        "url_path": format!("/api/hooks/{hook_id}"),
        "auth_mode": auth_mode,
        "hmac_algo": hmac_algo,
        "signature_header": signature_header,
        "secret": plain,
        "message": "Copiez le secret maintenant — il ne sera plus affiché."
    })))
}

pub async fn get_for_flow(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, flow_id) = path.into_inner();
    let (folder_id, env_of_flow) = flow_folder_env(&state, flow_id).await?;
    if env_of_flow != environment_id {
        return Err(AppError::NotFound("flux introuvable".into()));
    }
    require_read(
        &state,
        environment_id,
        user.id,
        ResourceKind::Folder,
        folder_id,
    )
    .await?;
    let row = sqlx::query_as::<
        _,
        (
            Uuid,
            bool,
            chrono::DateTime<chrono::Utc>,
            String,
            String,
            String,
        ),
    >(
        r#"
        SELECT id, enabled, created_at, COALESCE(auth_mode, 'secret'),
               COALESCE(hmac_algo, 'sha256'),
               COALESCE(signature_header, 'X-BorderFlow-Signature')
        FROM flow_webhooks
        WHERE flow_id = $1 AND environment_id = $2
        "#,
    )
    .bind(flow_id)
    .bind(environment_id)
    .fetch_optional(&state.pool)
    .await?;
    Ok(HttpResponse::Ok().json(json!({
        "webhook": row.map(|(id, enabled, created_at, auth_mode, hmac_algo, signature_header)| json!({
            "id": id,
            "enabled": enabled,
            "created_at": created_at,
            "auth_mode": auth_mode,
            "hmac_algo": hmac_algo,
            "signature_header": signature_header,
            "url_path": format!("/api/hooks/{id}"),
        })),
    })))
}

/// GET /api/environments/{id}/webhook-events — journal ingest (FT-53).
pub async fn list_ingest_events(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<ListWebhookEventsQuery>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    require_member(&state, environment_id, user.id).await?;
    let limit = query.limit.unwrap_or(100).clamp(1, 500);

    let rows = sqlx::query_as::<
        _,
        (
            Uuid,
            Uuid,
            bool,
            String,
            chrono::DateTime<chrono::Utc>,
            String,
        ),
    >(
        r#"
        SELECT e.id, e.hook_id, e.ok, e.reason, e.created_at, f.name
        FROM webhook_ingest_events e
        JOIN flow_webhooks w ON w.id = e.hook_id
        JOIN flows f ON f.id = w.flow_id
        WHERE e.environment_id = $1
          AND ($2::bool IS NULL OR e.ok = $2)
          AND ($3::uuid IS NULL OR e.hook_id = $3)
        ORDER BY e.created_at DESC
        LIMIT $4
        "#,
    )
    .bind(environment_id)
    .bind(query.ok)
    .bind(query.hook_id)
    .bind(limit)
    .fetch_all(&state.pool)
    .await?;

    let events: Vec<Value> = rows
        .into_iter()
        .map(|(id, hook_id, ok, reason, created_at, flow_name)| {
            json!({
                "id": id,
                "hook_id": hook_id,
                "ok": ok,
                "reason": reason,
                "created_at": created_at,
                "flow_name": flow_name,
            })
        })
        .collect();

    Ok(HttpResponse::Ok().json(json!({ "events": events })))
}

pub async fn revoke(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let (environment_id, flow_id) = path.into_inner();
    let (folder_id, env_of_flow) = flow_folder_env(&state, flow_id).await?;
    if env_of_flow != environment_id {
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
    sqlx::query("DELETE FROM flow_webhooks WHERE flow_id = $1 AND environment_id = $2")
        .bind(flow_id)
        .bind(environment_id)
        .execute(&state.pool)
        .await?;
    Ok(HttpResponse::Ok().json(json!({ "ok": true })))
}
