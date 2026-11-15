//! OAuth2 authorization code + PKCE (FT-40) pour connexions HTTP.

use actix_web::{web, HttpResponse};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use uuid::Uuid;

use crate::access::require_write;
use crate::auth::AuthUser;
use crate::crypto;
use crate::egress;
use crate::error::AppError;
use crate::orgs::require_member;
use crate::state::{AppState, ResourceKind};

struct PendingPkce {
    connection_id: Uuid,
    environment_id: Uuid,
    user_id: Uuid,
    code_verifier: String,
    expires: Instant,
}

fn pending() -> &'static Mutex<HashMap<String, PendingPkce>> {
    static P: OnceLock<Mutex<HashMap<String, PendingPkce>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(HashMap::new()))
}

fn random_urlsafe(n: usize) -> String {
    let mut buf = vec![0u8; n];
    rand::rngs::OsRng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

fn challenge_s256(verifier: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(hasher.finalize())
}

#[cfg(test)]
mod pkce_tests {
    use super::*;

    #[test]
    fn challenge_s256_stable() {
        let c1 = challenge_s256("verifier-test-abc");
        let c2 = challenge_s256("verifier-test-abc");
        assert_eq!(c1, c2);
        assert!(!c1.contains('+') && !c1.contains('/'));
    }
}

#[derive(Deserialize)]
pub struct StartQuery {
    pub connection_id: Uuid,
}

/// GET /api/environments/{id}/oauth/start?connection_id=
pub async fn start(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<StartQuery>,
) -> Result<HttpResponse, AppError> {
    let environment_id = path.into_inner();
    let _ = require_member(&state, environment_id, user.id).await?;
    require_write(
        &state,
        environment_id,
        user.id,
        ResourceKind::Connection,
        query.connection_id,
    )
    .await?;

    let row = sqlx::query_as::<_, (String, Value, Option<Vec<u8>>)>(
        r#"
        SELECT connector_type, config, credentials_encrypted
        FROM connections
        WHERE id = $1 AND environment_id = $2
        "#,
    )
    .bind(query.connection_id)
    .bind(environment_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("connexion introuvable".into()))?;

    if row.0 != "http" {
        return Err(AppError::BadRequest(
            "OAuth PKCE réservé aux connexions http".into(),
        ));
    }
    let config = row.1;
    let auth = config
        .get("auth")
        .and_then(Value::as_str)
        .unwrap_or("");
    if auth != "oauth2_authorization_code" {
        return Err(AppError::BadRequest(
            "auth doit être oauth2_authorization_code".into(),
        ));
    }
    let authorize_url = config
        .get("authorize_url")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest("authorize_url requis".into()))?;
    egress::validate_outbound_url(authorize_url)?;
    let client_id = config
        .get("client_id")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest("client_id requis".into()))?;
    let redirect_uri = config
        .get("redirect_uri")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest("redirect_uri requis".into()))?;
    let scope = config
        .get("scope")
        .and_then(Value::as_str)
        .unwrap_or("");

    let verifier = random_urlsafe(32);
    let challenge = challenge_s256(&verifier);
    let state_token = random_urlsafe(24);
    if let Ok(mut map) = pending().lock() {
        map.retain(|_, v| v.expires > Instant::now());
        map.insert(
            state_token.clone(),
            PendingPkce {
                connection_id: query.connection_id,
                environment_id,
                user_id: user.id,
                code_verifier: verifier,
                expires: Instant::now() + Duration::from_secs(600),
            },
        );
    }

    let mut url = url::Url::parse(authorize_url)
        .map_err(|e| AppError::BadRequest(format!("authorize_url : {e}")))?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("response_type", "code");
        q.append_pair("client_id", client_id);
        q.append_pair("redirect_uri", redirect_uri);
        q.append_pair("state", &state_token);
        q.append_pair("code_challenge", &challenge);
        q.append_pair("code_challenge_method", "S256");
        if !scope.is_empty() {
            q.append_pair("scope", scope);
        }
    }

    Ok(HttpResponse::Ok().json(json!({
        "authorize_url": url.to_string(),
        "state": state_token,
    })))
}

#[derive(Deserialize)]
pub struct CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

/// GET /api/oauth/callback — public redirect target.
pub async fn callback(
    state: web::Data<AppState>,
    query: web::Query<CallbackQuery>,
) -> Result<HttpResponse, AppError> {
    if let Some(err) = &query.error {
        return Err(AppError::BadRequest(format!("OAuth error : {err}")));
    }
    let code = query
        .code
        .as_deref()
        .ok_or_else(|| AppError::BadRequest("code OAuth manquant".into()))?;
    let state_token = query
        .state
        .as_deref()
        .ok_or_else(|| AppError::BadRequest("state OAuth manquant".into()))?;

    let pending_entry = {
        let mut map = pending().lock().map_err(|_| AppError::Internal)?;
        map.remove(state_token)
            .ok_or_else(|| AppError::BadRequest("state OAuth invalide ou expiré".into()))?
    };
    if pending_entry.expires < Instant::now() {
        return Err(AppError::BadRequest("state OAuth expiré".into()));
    }

    let row = sqlx::query_as::<_, (Value, Option<Vec<u8>>)>(
        r#"
        SELECT config, credentials_encrypted
        FROM connections
        WHERE id = $1 AND environment_id = $2
        "#,
    )
    .bind(pending_entry.connection_id)
    .bind(pending_entry.environment_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("connexion introuvable".into()))?;

    let config = row.0;
    let token_url = config
        .get("token_url")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest("token_url requis".into()))?;
    egress::validate_outbound_url(token_url)?;
    let client_id = config
        .get("client_id")
        .and_then(Value::as_str)
        .unwrap_or("");
    let redirect_uri = config
        .get("redirect_uri")
        .and_then(Value::as_str)
        .unwrap_or("");

    let mut existing = if let Some(enc) = row.1 {
        let cipher = crypto::cipher(&state.encryption_key)?;
        let plain = crypto::decrypt(&cipher, &enc)?;
        serde_json::from_slice::<Value>(&plain).unwrap_or(json!({}))
    } else {
        json!({})
    };
    let client_secret = existing
        .get("client_secret")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| AppError::Internal)?;
    let mut form = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code.to_string()),
        ("redirect_uri", redirect_uri.to_string()),
        ("client_id", client_id.to_string()),
        ("code_verifier", pending_entry.code_verifier.clone()),
    ];
    if !client_secret.is_empty() {
        form.push(("client_secret", client_secret));
    }
    let resp = client
        .post(token_url)
        .form(&form)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("token OAuth : {e}")))?;
    let status = resp.status();
    let body: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("token OAuth JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "token OAuth HTTP {status} : {body}"
        )));
    }

    if let Some(map) = existing.as_object_mut() {
        if let Some(at) = body.get("access_token").and_then(Value::as_str) {
            map.insert("token".into(), json!(at));
            map.insert("access_token".into(), json!(at));
        }
        if let Some(rt) = body.get("refresh_token").and_then(Value::as_str) {
            map.insert("refresh_token".into(), json!(rt));
        }
        if let Some(exp) = body.get("expires_in").and_then(Value::as_u64) {
            map.insert(
                "expires_at".into(),
                json!(chrono::Utc::now().timestamp() + exp as i64),
            );
        }
    }

    let cipher = crypto::cipher(&state.encryption_key)?;
    let enc = crypto::encrypt(&cipher, existing.to_string().as_bytes())?;
    sqlx::query(
        r#"
        UPDATE connections SET credentials_encrypted = $2, updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(pending_entry.connection_id)
    .bind(enc)
    .execute(&state.pool)
    .await?;

    // Page minimale pour fermer la fenêtre popup.
    Ok(HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .body(
            "<!doctype html><html><body><p>OAuth OK — vous pouvez fermer cet onglet.</p>\
             <script>window.close&&window.close()</script></body></html>",
        ))
}

/// Refresh access_token si refresh_token présent (utilisé par http connector).
pub async fn refresh_if_needed(merged: &mut Value) -> Result<(), AppError> {
    let auth = merged
        .get("auth")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    if auth != "oauth2_authorization_code" {
        return Ok(());
    }
    let refresh = merged
        .get("refresh_token")
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.is_empty());
    let Some(refresh) = refresh else {
        return Ok(());
    };
    let expires_at = merged.get("expires_at").and_then(Value::as_i64).unwrap_or(0);
    let now = chrono::Utc::now().timestamp();
    if expires_at > now + 30 {
        if let Some(at) = merged
            .get("access_token")
            .and_then(Value::as_str)
            .map(str::to_string)
        {
            if let Some(map) = merged.as_object_mut() {
                map.insert("token".into(), json!(at));
            }
        }
        return Ok(());
    }
    let token_url = merged
        .get("token_url")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest("token_url requis".into()))?;
    egress::validate_outbound_url(token_url)?;
    let client_id = merged
        .get("client_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let client_secret = merged
        .get("client_secret")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| AppError::Internal)?;
    let mut form = vec![
        ("grant_type", "refresh_token".to_string()),
        ("refresh_token", refresh),
        ("client_id", client_id),
    ];
    if !client_secret.is_empty() {
        form.push(("client_secret", client_secret));
    }
    let resp = client
        .post(token_url)
        .form(&form)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("refresh OAuth : {e}")))?;
    let status = resp.status();
    let body: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("refresh JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "refresh OAuth HTTP {status}"
        )));
    }
    if let Some(map) = merged.as_object_mut() {
        if let Some(at) = body.get("access_token").and_then(Value::as_str) {
            map.insert("token".into(), json!(at));
            map.insert("access_token".into(), json!(at));
        }
        if let Some(rt) = body.get("refresh_token").and_then(Value::as_str) {
            map.insert("refresh_token".into(), json!(rt));
        }
        if let Some(exp) = body.get("expires_in").and_then(Value::as_u64) {
            map.insert(
                "expires_at".into(),
                json!(chrono::Utc::now().timestamp() + exp as i64),
            );
        }
    }
    Ok(())
}
