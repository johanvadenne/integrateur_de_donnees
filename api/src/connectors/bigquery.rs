//! Connecteur BigQuery (FT-42 v0) — jobs.query REST + SA JWT.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::tabular_json::cfg_str;
use crate::egress;
use crate::error::AppError;

fn token_cache() -> &'static Mutex<HashMap<String, (String, Instant)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (String, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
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

async fn sa_token(sa_json: &str) -> Result<String, AppError> {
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
        .map_err(|e| AppError::BadRequest(format!("SA JSON : {e}")))?;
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
        scope: "https://www.googleapis.com/auth/bigquery".into(),
        aud: token_uri.to_string(),
        exp: now + 3600,
        iat: now,
    };
    let mut header = Header::new(Algorithm::RS256);
    header.typ = Some("JWT".into());
    let encoding = EncodingKey::from_rsa_pem(private_key.as_bytes())
        .map_err(|e| AppError::BadRequest(format!("clé RSA : {e}")))?;
    let assertion = encode(&header, &claims, &encoding)
        .map_err(|e| AppError::BadRequest(format!("JWT : {e}")))?;
    let client = http_client()?;
    let resp = client
        .post(token_uri)
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
            ("assertion", assertion.as_str()),
        ])
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("token BQ : {e}")))?;
    let status = resp.status();
    let body: TokenResp = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("token BQ JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!("token BQ HTTP {status}")));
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
    let sa = merged
        .get("service_account_json")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("service_account_json requis".into()))?;
    sa_token(sa).await
}

fn project_id(merged: &Value) -> Result<String, AppError> {
    cfg_str(merged, "project_id").ok_or_else(|| AppError::BadRequest("project_id requis".into()))
}

pub fn assert_read_query(sql: &str) -> Result<(), AppError> {
    let lower = sql.trim().to_ascii_lowercase();
    if !(lower.starts_with("select") || lower.starts_with("with")) {
        return Err(AppError::BadRequest(
            "lecture BigQuery : SELECT/WITH uniquement".into(),
        ));
    }
    Ok(())
}

pub fn quote_ident(raw: &str) -> Result<String, AppError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(AppError::BadRequest("identifiant SQL vide".into()));
    }
    Ok(format!("`{}`", raw.replace('`', "``")))
}

pub fn build_read_sql(
    table: Option<&str>,
    query: Option<&str>,
    limit: Option<u64>,
    dataset: Option<&str>,
) -> Result<String, AppError> {
    if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
        assert_read_query(q)?;
        return Ok(q.trim_end_matches(';').to_string());
    }
    let table = table
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("table ou query requis".into()))?;
    let fq = if table.contains('.') {
        quote_ident(table)?
    } else {
        let ds = dataset
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("dataset requis avec table simple".into()))?;
        format!("{}.{}", quote_ident(ds)?, quote_ident(table)?)
    };
    Ok(match limit {
        Some(n) => format!("SELECT * FROM {fq} LIMIT {n}"),
        None => format!("SELECT * FROM {fq}"),
    })
}

async fn run_query(merged: &Value, sql: &str) -> Result<Value, AppError> {
    let project = project_id(merged)?;
    let token = bearer(merged).await?;
    let url = format!("https://bigquery.googleapis.com/bigquery/v2/projects/{project}/queries");
    egress::validate_outbound_url(&url)?;
    let body = json!({
        "query": sql,
        "useLegacySql": false,
        "timeoutMs": 60000,
    });
    let client = http_client()?;
    let resp = client
        .post(&url)
        .bearer_auth(token)
        .json(&body)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("BigQuery : {e}")))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("BigQuery JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "BigQuery HTTP {status} : {val}"
        )));
    }
    Ok(val)
}

fn result_to_tabular(body: &Value) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    if let Some(fields) = body
        .pointer("/schema/fields")
        .and_then(Value::as_array)
    {
        rows.push(
            fields
                .iter()
                .filter_map(|f| f.get("name").and_then(Value::as_str).map(str::to_string))
                .collect(),
        );
    }
    if let Some(data) = body.get("rows").and_then(Value::as_array) {
        for row in data {
            if let Some(f) = row.get("f").and_then(Value::as_array) {
                rows.push(
                    f.iter()
                        .map(|c| {
                            c.get("v")
                                .map(|v| match v {
                                    Value::Null => String::new(),
                                    Value::String(s) => s.clone(),
                                    other => other.to_string(),
                                })
                                .unwrap_or_default()
                        })
                        .collect(),
                );
            }
        }
    }
    rows
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let _ = run_query(merged, "SELECT 1 AS ok").await?;
    Ok("BigQuery OK".into())
}

pub async fn read_tabular(
    merged: &Value,
    table: Option<&str>,
    query: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let dataset = cfg_str(merged, "dataset");
    let sql = build_read_sql(table, query, limit, dataset.as_deref())?;
    let body = run_query(merged, &sql).await?;
    Ok(result_to_tabular(&body))
}

pub async fn write_rows(
    merged: &Value,
    table: &str,
    headers: &[String],
    rows: &[Vec<String>],
    truncate: bool,
) -> Result<usize, AppError> {
    let dataset = cfg_str(merged, "dataset");
    let fq = if table.contains('.') {
        quote_ident(table)?
    } else {
        let ds = dataset
            .as_deref()
            .ok_or_else(|| AppError::BadRequest("dataset requis".into()))?;
        format!("{}.{}", quote_ident(ds)?, quote_ident(table)?)
    };
    if truncate {
        let _ = run_query(merged, &format!("TRUNCATE TABLE {fq}")).await?;
    }
    if headers.is_empty() || rows.is_empty() {
        return Ok(0);
    }
    let cols: Result<Vec<_>, _> = headers.iter().map(|h| quote_ident(h)).collect();
    let cols = cols?.join(", ");
    let mut written = 0usize;
    for row in rows {
        let vals: Vec<String> = row
            .iter()
            .map(|v| format!("'{}'", v.replace('\'', "\\'")))
            .collect();
        let sql = format!("INSERT INTO {fq} ({cols}) VALUES ({})", vals.join(", "));
        let _ = run_query(merged, &sql).await?;
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_and_gate() {
        assert!(quote_ident("t").is_ok());
        assert!(assert_read_query("SELECT 1").is_ok());
        assert!(assert_read_query("DROP TABLE t").is_err());
    }

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_BIGQUERY_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let merged: Value = serde_json::from_str(
            &std::env::var("BORDERFLOW_BIGQUERY_JSON").expect("BORDERFLOW_BIGQUERY_JSON"),
        )
        .expect("json");
        test(&merged).await.expect("bigquery test");
    }
}
