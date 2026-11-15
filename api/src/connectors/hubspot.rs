//! Connecteur HubSpot (FT-63 v0) — CRM objects list / batch create.

use serde_json::{json, Value};

use super::tabular_json::{cfg_str, docs_to_tabular};
use crate::egress;
use crate::error::AppError;

fn http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| AppError::Internal)
}

fn token(merged: &Value) -> Result<String, AppError> {
    cfg_str(merged, "access_token")
        .or_else(|| cfg_str(merged, "token"))
        .ok_or_else(|| AppError::BadRequest("access_token HubSpot requis".into()))
}

const BASE: &str = "https://api.hubapi.com";

pub async fn test(merged: &Value) -> Result<String, AppError> {
    egress::validate_outbound_url(BASE)?;
    let tok = token(merged)?;
    let client = http_client()?;
    let resp = client
        .get(format!("{BASE}/crm/v3/objects/contacts?limit=1"))
        .bearer_auth(&tok)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("HubSpot : {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "HubSpot HTTP {}",
            resp.status()
        )));
    }
    Ok("HubSpot OK".into())
}

fn flatten_hs_results(results: Vec<Value>) -> Vec<Value> {
    results
        .into_iter()
        .map(|r| {
            let id = r.get("id").cloned().unwrap_or(Value::Null);
            let mut props = r.get("properties").cloned().unwrap_or(json!({}));
            if let Some(obj) = props.as_object_mut() {
                obj.insert("id".into(), id);
            }
            props
        })
        .collect()
}

/// FT-70 — batch/read (max 100 ids).
pub async fn batch_read(
    merged: &Value,
    object: &str,
    ids: &[String],
    properties: &[String],
) -> Result<Vec<Vec<String>>, AppError> {
    egress::validate_outbound_url(BASE)?;
    if ids.is_empty() {
        return Ok(vec![]);
    }
    if ids.len() > 100 {
        return Err(AppError::BadRequest(
            "HubSpot batch/read : max 100 ids".into(),
        ));
    }
    let tok = token(merged)?;
    let client = http_client()?;
    let inputs: Vec<Value> = ids.iter().map(|id| json!({ "id": id })).collect();
    let body = json!({
        "inputs": inputs,
        "properties": properties,
    });
    let resp = client
        .post(format!("{BASE}/crm/v3/objects/{object}/batch/read"))
        .bearer_auth(&tok)
        .json(&body)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("HubSpot batch/read : {e}")))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("HubSpot JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "HubSpot batch/read HTTP {status} : {val}"
        )));
    }
    let results = val
        .get("results")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(docs_to_tabular(&flatten_hs_results(results)))
}

pub async fn read_tabular(
    merged: &Value,
    object: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    egress::validate_outbound_url(BASE)?;
    let object = object
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| cfg_str(merged, "object"))
        .unwrap_or_else(|| "contacts".into());
    let mode = cfg_str(merged, "mode")
        .or_else(|| cfg_str(merged, "api_mode"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    if mode == "batch" {
        let ids: Vec<String> = merged
            .get("ids")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .or_else(|| {
                cfg_str(merged, "ids").map(|s| {
                    s.split(',')
                        .map(str::trim)
                        .filter(|x| !x.is_empty())
                        .map(str::to_string)
                        .collect()
                })
            })
            .unwrap_or_default();
        let props: Vec<String> = merged
            .get("properties")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        return batch_read(merged, &object, &ids, &props).await;
    }
    let lim = limit.unwrap_or(100).min(100);
    let tok = token(merged)?;
    let client = http_client()?;
    let resp = client
        .get(format!("{BASE}/crm/v3/objects/{object}?limit={lim}"))
        .bearer_auth(&tok)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("HubSpot : {e}")))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("HubSpot JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "HubSpot HTTP {status} : {val}"
        )));
    }
    let results = val
        .get("results")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(docs_to_tabular(&flatten_hs_results(results)))
}

/// FT-70 — batch/upsert (chunks de 100).
pub async fn batch_upsert(
    merged: &Value,
    object: &str,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    egress::validate_outbound_url(BASE)?;
    let id_prop = cfg_str(merged, "id_property").unwrap_or_else(|| "email".into());
    let id_idx = headers
        .iter()
        .position(|h| h.eq_ignore_ascii_case(&id_prop) || h.eq_ignore_ascii_case("id"))
        .ok_or_else(|| {
            AppError::BadRequest(format!(
                "HubSpot batch/upsert : colonne id_property `{id_prop}` requise"
            ))
        })?;
    let tok = token(merged)?;
    let client = http_client()?;
    let mut written = 0usize;
    for chunk in rows.chunks(100) {
        let inputs: Vec<Value> = chunk
            .iter()
            .map(|row| {
                let mut props = serde_json::Map::new();
                for (i, h) in headers.iter().enumerate() {
                    if i == id_idx {
                        continue;
                    }
                    props.insert(
                        h.clone(),
                        Value::String(row.get(i).cloned().unwrap_or_default()),
                    );
                }
                let id = row.get(id_idx).cloned().unwrap_or_default();
                json!({
                    "id": id,
                    "idProperty": id_prop,
                    "properties": props,
                })
            })
            .collect();
        let body = json!({ "inputs": inputs });
        let resp = client
            .post(format!(
                "{BASE}/crm/v3/objects/{object}/batch/upsert"
            ))
            .bearer_auth(&tok)
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("HubSpot batch/upsert : {e}")))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let val = resp.text().await.unwrap_or_default();
            return Err(AppError::BadRequest(format!(
                "HubSpot batch/upsert HTTP {status} : {val}"
            )));
        }
        written += chunk.len();
    }
    Ok(written)
}

pub async fn write_rows(
    merged: &Value,
    object: Option<&str>,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    egress::validate_outbound_url(BASE)?;
    let object = object
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| cfg_str(merged, "object"))
        .unwrap_or_else(|| "contacts".into());
    let mode = cfg_str(merged, "mode")
        .or_else(|| cfg_str(merged, "api_mode"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    if mode == "batch" || mode == "upsert" {
        return batch_upsert(merged, &object, headers, rows).await;
    }
    let tok = token(merged)?;
    let client = http_client()?;
    let mut n = 0usize;
    for row in rows {
        let mut props = serde_json::Map::new();
        for (i, h) in headers.iter().enumerate() {
            if h.eq_ignore_ascii_case("id") {
                continue;
            }
            props.insert(
                h.clone(),
                Value::String(row.get(i).cloned().unwrap_or_default()),
            );
        }
        let body = json!({ "properties": props });
        let resp = client
            .post(format!("{BASE}/crm/v3/objects/{object}"))
            .bearer_auth(&tok)
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("HubSpot write : {e}")))?;
        if !resp.status().is_success() {
            return Err(AppError::BadRequest(format!(
                "HubSpot write HTTP {}",
                resp.status()
            )));
        }
        n += 1;
    }
    Ok(n)
}
