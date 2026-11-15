//! Connecteur HTTP / REST générique (FT-30 / FT-33) — test, GET JSON, POST/PUT/PATCH array + OAuth2 CC.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::tabular_json::{cfg_str, docs_to_tabular, tabular_to_docs};
use crate::egress;
use crate::error::AppError;

/// Cache process-local access_token OAuth2 (clé = hash token_url+client_id).
fn oauth_cache() -> &'static Mutex<HashMap<String, (String, Instant)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (String, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn join_url(base: &str, path: &str) -> Result<String, AppError> {
    let base = base.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err(AppError::BadRequest("base_url requise".into()));
    }
    let path = path.trim();
    if path.is_empty() || path == "/" {
        return Ok(format!("{base}/"));
    }
    if path.starts_with("http://") || path.starts_with("https://") {
        return Err(AppError::BadRequest(
            "path HTTP : URL absolue interdite (utiliser un chemin relatif)".into(),
        ));
    }
    let path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    Ok(format!("{base}{path}"))
}

pub fn extract_docs(body: &Value, items_path: Option<&str>) -> Result<Vec<Value>, AppError> {
    if let Some(key) = items_path.map(str::trim).filter(|s| !s.is_empty()) {
        let arr = body
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| {
                AppError::BadRequest(format!(
                    "items_path « {key} » : tableau JSON attendu"
                ))
            })?;
        return Ok(arr.clone());
    }
    match body {
        Value::Array(items) => Ok(items.clone()),
        Value::Object(_) => Ok(vec![body.clone()]),
        Value::Null => Ok(Vec::new()),
        other => Ok(vec![other.clone()]),
    }
}

fn http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .danger_accept_invalid_certs(false)
        .build()
        .map_err(|_| AppError::Internal)
}

pub fn apply_auth(
    req: reqwest::RequestBuilder,
    merged: &Value,
    oauth_token: Option<&str>,
) -> reqwest::RequestBuilder {
    let auth = cfg_str(merged, "auth")
        .unwrap_or_else(|| "none".into())
        .to_ascii_lowercase();
    match auth.as_str() {
        "bearer" => {
            let token = cfg_str(merged, "token").unwrap_or_default();
            if token.is_empty() {
                req
            } else {
                req.bearer_auth(token)
            }
        }
        "oauth2_client_credentials" | "oauth2_authorization_code" => {
            if let Some(tok) = oauth_token.filter(|s| !s.is_empty()) {
                req.bearer_auth(tok)
            } else {
                let token = cfg_str(merged, "token")
                    .or_else(|| cfg_str(merged, "access_token"))
                    .unwrap_or_default();
                if token.is_empty() {
                    req
                } else {
                    req.bearer_auth(token)
                }
            }
        }
        "basic" => {
            let user = cfg_str(merged, "user").unwrap_or_default();
            let password = merged
                .get("password")
                .and_then(Value::as_str)
                .unwrap_or("");
            req.basic_auth(user, Some(password))
        }
        "api_key" => {
            let header = cfg_str(merged, "api_key_header").unwrap_or_else(|| "X-Api-Key".into());
            let key = cfg_str(merged, "api_key").unwrap_or_default();
            if key.is_empty() {
                req
            } else {
                req.header(header, key)
            }
        }
        _ => req,
    }
}

fn oauth_cache_key(merged: &Value) -> String {
    let token_url = cfg_str(merged, "token_url").unwrap_or_default();
    let client_id = cfg_str(merged, "client_id").unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(token_url.as_bytes());
    hasher.update(b"|");
    hasher.update(client_id.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Échange client_credentials ; met en cache jusqu’à expires_in − 30s.
pub async fn ensure_oauth_token(merged: &Value) -> Result<Option<String>, AppError> {
    let auth = cfg_str(merged, "auth")
        .unwrap_or_else(|| "none".into())
        .to_ascii_lowercase();
    if auth != "oauth2_client_credentials" {
        return Ok(None);
    }
    let key = oauth_cache_key(merged);
    if let Ok(guard) = oauth_cache().lock() {
        if let Some((tok, exp)) = guard.get(&key) {
            if *exp > Instant::now() {
                return Ok(Some(tok.clone()));
            }
        }
    }
    let token_url = cfg_str(merged, "token_url")
        .ok_or_else(|| AppError::BadRequest("token_url OAuth2 requis".into()))?;
    egress::validate_outbound_url(&token_url)?;
    let client_id = cfg_str(merged, "client_id")
        .ok_or_else(|| AppError::BadRequest("client_id OAuth2 requis".into()))?;
    let client_secret = cfg_str(merged, "client_secret").unwrap_or_default();
    let mut form = vec![
        ("grant_type", "client_credentials".to_string()),
        ("client_id", client_id),
        ("client_secret", client_secret),
    ];
    if let Some(scope) = cfg_str(merged, "scope") {
        form.push(("scope", scope));
    }
    let client = http_client()?;
    let resp = client
        .post(&token_url)
        .form(&form)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("token OAuth2 : {e}")))?;
    let status = resp.status();
    let body: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("token OAuth2 JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "token OAuth2 HTTP {status} : {body}"
        )));
    }
    let access = body
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest("access_token manquant".into()))?
        .to_string();
    let expires_in = body
        .get("expires_in")
        .and_then(Value::as_u64)
        .unwrap_or(3600)
        .saturating_sub(30)
        .max(60);
    if let Ok(mut guard) = oauth_cache().lock() {
        guard.insert(
            key,
            (access.clone(), Instant::now() + Duration::from_secs(expires_in)),
        );
    }
    Ok(Some(access))
}

fn base_url(merged: &Value) -> Result<String, AppError> {
    cfg_str(merged, "base_url").ok_or_else(|| AppError::BadRequest("base_url requise".into()))
}

async fn send_json_raw(
    method: &str,
    url: &str,
    merged: &Value,
    body: Option<&Value>,
) -> Result<(Value, Option<String>), AppError> {
    egress::validate_outbound_url(url)?;
    let mut merged = merged.clone();
    crate::oauth::refresh_if_needed(&mut merged).await?;
    let oauth = ensure_oauth_token(&merged).await?;
    let client = http_client()?;
    let builder = match method.to_ascii_uppercase().as_str() {
        "GET" => client.get(url),
        "POST" => client.post(url),
        "PUT" => client.put(url),
        "PATCH" => client.patch(url),
        other => {
            return Err(AppError::BadRequest(format!(
                "méthode HTTP non supportée : {other}"
            )));
        }
    };
    let mut builder = apply_auth(builder, &merged, oauth.as_deref());
    if let Some(b) = body {
        builder = builder
            .header("Content-Type", "application/json")
            .json(b);
    }
    let resp = builder
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("requête HTTP : {e}")))?;
    let status = resp.status();
    let link = resp
        .headers()
        .get(reqwest::header::LINK)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "HTTP {status} : {}",
            text.chars().take(300).collect::<String>()
        )));
    }
    if text.trim().is_empty() {
        return Ok((Value::Null, link));
    }
    let val = serde_json::from_str(&text)
        .map_err(|e| AppError::BadRequest(format!("réponse JSON invalide : {e}")))?;
    Ok((val, link))
}

async fn send_json(
    method: &str,
    url: &str,
    merged: &Value,
    body: Option<&Value>,
) -> Result<Value, AppError> {
    Ok(send_json_raw(method, url, merged, body).await?.0)
}

fn parse_link_next(link_header: &str) -> Option<String> {
    for part in link_header.split(',') {
        let part = part.trim();
        if !part.contains("rel=\"next\"") && !part.contains("rel='next'") {
            continue;
        }
        let start = part.find('<')?;
        let end = part.find('>')?;
        if end > start + 1 {
            return Some(part[start + 1..end].to_string());
        }
    }
    None
}

fn json_path_str(body: &Value, path: &str) -> Option<String> {
    let mut cur = body;
    for seg in path.split('.').filter(|s| !s.is_empty()) {
        cur = cur.get(seg)?;
    }
    match cur {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn append_query(url: &str, key: &str, value: &str) -> Result<String, AppError> {
    let mut u =
        url::Url::parse(url).map_err(|e| AppError::BadRequest(format!("URL pagination : {e}")))?;
    u.query_pairs_mut().append_pair(key, value);
    Ok(u.to_string())
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let base = base_url(merged)?;
    let test_path = cfg_str(merged, "test_path").unwrap_or_else(|| "/".into());
    let url = join_url(&base, &test_path)?;
    let _ = send_json("GET", &url, merged, None).await?;
    Ok(format!("HTTP OK ({url})"))
}

pub async fn read_tabular(
    merged: &Value,
    path: Option<&str>,
    items_path: Option<&str>,
    limit: Option<u64>,
    pagination: Option<&Value>,
) -> Result<Vec<Vec<String>>, AppError> {
    let base = base_url(merged)?;
    let path = path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("path HTTP requis".into()))?;
    let mode = pagination
        .and_then(|p| p.get("mode").or_else(|| p.get("pagination")))
        .and_then(Value::as_str)
        .unwrap_or("none")
        .to_ascii_lowercase();
    let max_pages = pagination
        .and_then(|p| p.get("max_pages"))
        .and_then(Value::as_u64)
        .unwrap_or(10)
        .clamp(1, 100) as usize;

    let mut all_docs = Vec::new();
    let mut url = join_url(&base, path)?;
    let mut page_idx = 0usize;

    loop {
        page_idx += 1;
        if page_idx > max_pages {
            break;
        }
        let (body, link_hdr) = send_json_raw("GET", &url, merged, None).await?;
        let page_docs = extract_docs(&body, items_path)?;
        let page_len = page_docs.len();
        all_docs.extend(page_docs);

        if let Some(n) = limit {
            if all_docs.len() >= n as usize {
                all_docs.truncate(n as usize);
                break;
            }
        }

        let next = match mode.as_str() {
            "none" | "" => None,
            "offset" => {
                let param = pagination
                    .and_then(|p| p.get("page_param"))
                    .and_then(Value::as_str)
                    .unwrap_or("offset");
                let page_size = pagination
                    .and_then(|p| p.get("page_size"))
                    .and_then(Value::as_u64)
                    .unwrap_or(100);
                if page_len == 0 {
                    None
                } else {
                    let offset = (page_idx as u64) * page_size;
                    Some(append_query(
                        &join_url(&base, path)?,
                        param,
                        &offset.to_string(),
                    )?)
                }
            }
            "cursor" => {
                let cursor_path = pagination
                    .and_then(|p| p.get("cursor_path"))
                    .and_then(Value::as_str)
                    .unwrap_or("next_cursor");
                let param = pagination
                    .and_then(|p| p.get("page_param"))
                    .and_then(Value::as_str)
                    .unwrap_or("cursor");
                json_path_str(&body, cursor_path)
                    .filter(|s| !s.is_empty())
                    .map(|c| append_query(&join_url(&base, path)?, param, &c))
                    .transpose()?
            }
            "link_header" => link_hdr.as_deref().and_then(parse_link_next),
            other => {
                return Err(AppError::BadRequest(format!(
                    "pagination mode invalide : {other}"
                )));
            }
        };

        let Some(next_url) = next else {
            break;
        };
        if next_url.starts_with("http://") || next_url.starts_with("https://") {
            egress::validate_outbound_url(&next_url)?;
            url = next_url;
        } else {
            url = join_url(&base, &next_url)?;
        }
        if mode == "none" {
            break;
        }
    }

    Ok(docs_to_tabular(&all_docs))
}

pub async fn write_rows(
    merged: &Value,
    method: &str,
    path: &str,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    let method = method.trim().to_ascii_uppercase();
    if !matches!(method.as_str(), "POST" | "PUT" | "PATCH") {
        return Err(AppError::BadRequest(
            "écriture HTTP : method POST, PUT ou PATCH requis".into(),
        ));
    }
    let base = base_url(merged)?;
    let url = join_url(&base, path)?;
    let docs = tabular_to_docs(headers, rows)?;
    if docs.is_empty() {
        return Ok(0);
    }
    let body = Value::Array(docs.clone());
    let _ = send_json(&method, &url, merged, Some(&body)).await?;
    Ok(docs.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_relative() {
        assert_eq!(
            join_url("https://api.example.com", "/v1/items").unwrap(),
            "https://api.example.com/v1/items"
        );
        assert_eq!(
            join_url("https://api.example.com/", "v1/items").unwrap(),
            "https://api.example.com/v1/items"
        );
        assert!(join_url("https://api.example.com", "https://evil/").is_err());
    }

    #[test]
    fn items_path_extract() {
        let body = json!({ "data": [{"a": 1}, {"a": 2}], "meta": {} });
        let docs = extract_docs(&body, Some("data")).unwrap();
        assert_eq!(docs.len(), 2);
        assert!(extract_docs(&body, Some("meta")).is_err());
        let root = extract_docs(&json!([{"x":1}]), None).unwrap();
        assert_eq!(root.len(), 1);
    }

    #[test]
    fn auth_bearer_header_shape() {
        let merged = json!({ "auth": "bearer", "token": "tok" });
        let client = reqwest::Client::new();
        let req = apply_auth(client.get("https://example.com/"), &merged, None);
        let built = req.build().unwrap();
        let auth = built.headers().get("authorization").unwrap();
        assert_eq!(auth.to_str().unwrap(), "Bearer tok");
    }

    #[test]
    fn auth_oauth_bearer_from_token_arg() {
        let merged = json!({ "auth": "oauth2_client_credentials" });
        let client = reqwest::Client::new();
        let req = apply_auth(client.get("https://example.com/"), &merged, Some("abc"));
        let built = req.build().unwrap();
        assert_eq!(
            built.headers().get("authorization").unwrap().to_str().unwrap(),
            "Bearer abc"
        );
    }

    #[test]
    fn auth_api_key_header() {
        let merged = json!({
            "auth": "api_key",
            "api_key_header": "X-Custom",
            "api_key": "secret"
        });
        let client = reqwest::Client::new();
        let req = apply_auth(client.get("https://example.com/"), &merged, None);
        let built = req.build().unwrap();
        assert_eq!(
            built.headers().get("X-Custom").unwrap().to_str().unwrap(),
            "secret"
        );
    }

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_HTTP_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let base = std::env::var("HTTP_SMOKE_BASE_URL")
            .unwrap_or_else(|_| "https://httpbin.org".into());
        if base.contains("127.0.0.1") || base.contains("localhost") {
            std::env::set_var("ALLOW_PRIVATE_EGRESS", "true");
        }
        let merged = json!({
            "base_url": base,
            "auth": "none",
            "test_path": "/get",
        });
        let msg = test(&merged).await.expect("http test");
        assert!(msg.contains("OK"), "{msg}");
    }
}
