//! Connecteur Google Cloud Storage (FT-37 v0) — list / get / put via JSON API.
//! Auth : service account JSON (JWT → access_token) ou HMAC access_key/secret_key (interop).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::file::DirEntry;
use super::tabular_json::cfg_str;
use crate::egress;
use crate::error::AppError;

fn token_cache() -> &'static Mutex<HashMap<String, (String, Instant)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (String, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn bucket(merged: &Value) -> Result<String, AppError> {
    cfg_str(merged, "bucket").ok_or_else(|| AppError::BadRequest("bucket GCS requis".into()))
}

fn object_key(path: &str) -> Result<String, AppError> {
    let key = path.trim().trim_start_matches('/');
    if key.is_empty() {
        return Err(AppError::BadRequest("chemin objet requis".into()));
    }
    if key.contains("..") {
        return Err(AppError::BadRequest("chemin objet invalide".into()));
    }
    Ok(key.to_string())
}

fn http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| AppError::Internal)
}

#[derive(Serialize)]
struct GoogleClaims {
    iss: String,
    scope: String,
    aud: String,
    exp: i64,
    iat: i64,
}

#[derive(Deserialize)]
struct TokenResp {
    access_token: String,
    expires_in: Option<u64>,
}

async fn access_token_from_sa(sa_json: &str) -> Result<String, AppError> {
    let mut hasher = Sha256::new();
    hasher.update(sa_json.as_bytes());
    let key = format!("{:x}", hasher.finalize());
    if let Ok(guard) = token_cache().lock() {
        if let Some((tok, exp)) = guard.get(&key) {
            if *exp > Instant::now() {
                return Ok(tok.clone());
            }
        }
    }
    let sa: Value = serde_json::from_str(sa_json)
        .map_err(|e| AppError::BadRequest(format!("service_account_json invalide : {e}")))?;
    let client_email = sa
        .get("client_email")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest("client_email manquant".into()))?;
    let private_key = sa
        .get("private_key")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest("private_key manquante".into()))?;
    let token_uri = sa
        .get("token_uri")
        .and_then(Value::as_str)
        .unwrap_or("https://oauth2.googleapis.com/token");
    egress::validate_outbound_url(token_uri)?;

    let now = chrono::Utc::now().timestamp();
    let claims = GoogleClaims {
        iss: client_email.to_string(),
        scope: "https://www.googleapis.com/auth/devstorage.read_write".into(),
        aud: token_uri.to_string(),
        exp: now + 3600,
        iat: now,
    };
    let mut header = Header::new(Algorithm::RS256);
    header.typ = Some("JWT".into());
    let encoding = EncodingKey::from_rsa_pem(private_key.as_bytes())
        .map_err(|e| AppError::BadRequest(format!("clé RSA SA : {e}")))?;
    let assertion = encode(&header, &claims, &encoding)
        .map_err(|e| AppError::BadRequest(format!("JWT SA : {e}")))?;

    let client = http_client()?;
    let resp = client
        .post(token_uri)
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
            ("assertion", assertion.as_str()),
        ])
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("token GCS : {e}")))?;
    let status = resp.status();
    let body: TokenResp = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("token GCS JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "token GCS HTTP {status}"
        )));
    }
    let expires = body.expires_in.unwrap_or(3600).saturating_sub(60).max(60);
    if let Ok(mut guard) = token_cache().lock() {
        guard.insert(
            key,
            (
                body.access_token.clone(),
                Instant::now() + Duration::from_secs(expires),
            ),
        );
    }
    Ok(body.access_token)
}

async fn bearer(merged: &Value) -> Result<String, AppError> {
    if let Some(sa) = merged
        .get("service_account_json")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return access_token_from_sa(sa).await;
    }
    // HMAC interop : utiliser un access token pré-fourni (dev) ou échouer clairement.
    if let Some(tok) = cfg_str(merged, "access_token") {
        return Ok(tok);
    }
    Err(AppError::BadRequest(
        "GCS : service_account_json (ou access_token) requis".into(),
    ))
}

fn api_base(merged: &Value) -> Result<String, AppError> {
    let base = cfg_str(merged, "endpoint")
        .unwrap_or_else(|| "https://storage.googleapis.com".into());
    egress::validate_outbound_url(&base)?;
    Ok(base.trim_end_matches('/').to_string())
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let bucket = bucket(merged)?;
    let token = bearer(merged).await?;
    let base = api_base(merged)?;
    let url = format!("{base}/storage/v1/b/{bucket}");
    egress::validate_outbound_url(&url)?;
    let client = http_client()?;
    let resp = client
        .get(&url)
        .bearer_auth(&token)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("GCS metadata : {e}")))?;
    if !resp.status().is_success() {
        let t = resp.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!(
            "GCS bucket : {}",
            t.chars().take(200).collect::<String>()
        )));
    }
    Ok(format!("GCS OK (bucket {bucket})"))
}

pub async fn list(merged: &Value, path: &str) -> Result<Vec<DirEntry>, AppError> {
    let bucket = bucket(merged)?;
    let token = bearer(merged).await?;
    let base = api_base(merged)?;
    let prefix = {
        let p = path.trim().trim_start_matches('/');
        if p.is_empty() {
            String::new()
        } else if p.ends_with('/') {
            p.to_string()
        } else {
            format!("{p}/")
        }
    };
    let url = format!(
        "{base}/storage/v1/b/{bucket}/o?delimiter=/&prefix={}",
        urlencoding_encode(&prefix)
    );
    egress::validate_outbound_url(&url)?;
    let client = http_client()?;
    let resp = client
        .get(&url)
        .bearer_auth(&token)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("GCS list : {e}")))?;
    let body: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("GCS list JSON : {e}")))?;
    let mut out = Vec::new();
    if let Some(prefs) = body.get("prefixes").and_then(Value::as_array) {
        for p in prefs {
            if let Some(pref) = p.as_str() {
                let name = pref
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or(pref)
                    .to_string();
                out.push(DirEntry {
                    name,
                    path: pref.to_string(),
                    is_dir: true,
                });
            }
        }
    }
    if let Some(items) = body.get("items").and_then(Value::as_array) {
        for item in items {
            if let Some(name_full) = item.get("name").and_then(Value::as_str) {
                if name_full == prefix {
                    continue;
                }
                let name = name_full.rsplit('/').next().unwrap_or(name_full).to_string();
                out.push(DirEntry {
                    name,
                    path: name_full.to_string(),
                    is_dir: false,
                });
            }
        }
    }
    Ok(out)
}

pub async fn read(merged: &Value, path: &str) -> Result<Vec<u8>, AppError> {
    let key = object_key(path)?;
    let bucket = bucket(merged)?;
    let token = bearer(merged).await?;
    let base = api_base(merged)?;
    let url = format!(
        "{base}/storage/v1/b/{bucket}/o/{}?alt=media",
        urlencoding_encode(&key)
    );
    egress::validate_outbound_url(&url)?;
    let client = http_client()?;
    let resp = client
        .get(&url)
        .bearer_auth(&token)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("GCS get : {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "GCS get HTTP {}",
            resp.status()
        )));
    }
    Ok(resp
        .bytes()
        .await
        .map_err(|e| AppError::BadRequest(format!("GCS corps : {e}")))?
        .to_vec())
}

pub async fn write(merged: &Value, path: &str, bytes: &[u8]) -> Result<(), AppError> {
    let key = object_key(path)?;
    let bucket = bucket(merged)?;
    let token = bearer(merged).await?;
    let base = api_base(merged)?;
    let url = format!(
        "{base}/upload/storage/v1/b/{bucket}/o?uploadType=media&name={}",
        urlencoding_encode(&key)
    );
    egress::validate_outbound_url(&url)?;
    let client = http_client()?;
    let resp = client
        .post(&url)
        .bearer_auth(&token)
        .header("Content-Type", "application/octet-stream")
        .body(bytes.to_vec())
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("GCS put : {e}")))?;
    if !resp.status().is_success() {
        let t = resp.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!(
            "GCS put : {}",
            t.chars().take(200).collect::<String>()
        )));
    }
    Ok(())
}

fn urlencoding_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_key_ok() {
        assert_eq!(object_key("/a/b.csv").unwrap(), "a/b.csv");
        assert!(object_key("").is_err());
        assert!(object_key("../x").is_err());
    }

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_GCS_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let merged: Value = serde_json::from_str(
            &std::env::var("BORDERFLOW_GCS_JSON").expect("BORDERFLOW_GCS_JSON"),
        )
        .expect("json");
        test(&merged).await.expect("gcs test");
    }
}
