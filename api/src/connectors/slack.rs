//! Connecteur Slack (FT-64 v0) — conversations.history / chat.postMessage.

use serde_json::{json, Value};

use super::tabular_json::{cfg_str, docs_to_tabular};
use crate::egress;
use crate::error::AppError;

fn http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| AppError::Internal)
}

fn token(merged: &Value) -> Result<String, AppError> {
    cfg_str(merged, "bot_token")
        .or_else(|| cfg_str(merged, "token"))
        .or_else(|| cfg_str(merged, "access_token"))
        .ok_or_else(|| AppError::BadRequest("bot_token Slack requis".into()))
}

const BASE: &str = "https://slack.com/api";

pub async fn test(merged: &Value) -> Result<String, AppError> {
    egress::validate_outbound_url(BASE)?;
    let tok = token(merged)?;
    let client = http_client()?;
    let resp = client
        .post(format!("{BASE}/auth.test"))
        .bearer_auth(&tok)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Slack : {e}")))?;
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("Slack JSON : {e}")))?;
    if val.get("ok").and_then(Value::as_bool) != Some(true) {
        return Err(AppError::BadRequest(format!("Slack auth.test : {val}")));
    }
    Ok("Slack OK".into())
}

pub async fn read_tabular(
    merged: &Value,
    channel: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    egress::validate_outbound_url(BASE)?;
    let channel = channel
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| cfg_str(merged, "channel"))
        .ok_or_else(|| AppError::BadRequest("channel Slack requis".into()))?;
    let lim = limit.unwrap_or(100).min(200);
    let tok = token(merged)?;
    let client = http_client()?;
    let resp = client
        .get(format!(
            "{BASE}/conversations.history?channel={channel}&limit={lim}"
        ))
        .bearer_auth(&tok)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Slack : {e}")))?;
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("Slack JSON : {e}")))?;
    if val.get("ok").and_then(Value::as_bool) != Some(true) {
        return Err(AppError::BadRequest(format!("Slack history : {val}")));
    }
    let msgs = val
        .get("messages")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(docs_to_tabular(&msgs))
}

pub async fn write_rows(
    merged: &Value,
    channel: Option<&str>,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    egress::validate_outbound_url(BASE)?;
    let channel = channel
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| cfg_str(merged, "channel"))
        .ok_or_else(|| AppError::BadRequest("channel Slack requis".into()))?;
    let text_idx = headers
        .iter()
        .position(|h| h.eq_ignore_ascii_case("text") || h.eq_ignore_ascii_case("message"));
    let tok = token(merged)?;
    let client = http_client()?;
    let mut n = 0usize;
    for row in rows {
        let text = if let Some(i) = text_idx {
            row.get(i).cloned().unwrap_or_default()
        } else {
            row.join(" | ")
        };
        let body = json!({ "channel": channel, "text": text });
        let resp = client
            .post(format!("{BASE}/chat.postMessage"))
            .bearer_auth(&tok)
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("Slack post : {e}")))?;
        let val: Value = resp
            .json()
            .await
            .map_err(|e| AppError::BadRequest(format!("Slack JSON : {e}")))?;
        if val.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(AppError::BadRequest(format!("Slack postMessage : {val}")));
        }
        n += 1;
    }
    Ok(n)
}
