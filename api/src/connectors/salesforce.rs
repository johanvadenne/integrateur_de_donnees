//! Connecteur Salesforce (FT-63 v0) — REST query / sobjects upsert.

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

fn instance(merged: &Value) -> Result<String, AppError> {
    let url = cfg_str(merged, "instance_url")
        .or_else(|| cfg_str(merged, "base_url"))
        .ok_or_else(|| AppError::BadRequest("instance_url Salesforce requis".into()))?;
    egress::validate_outbound_url(&url)?;
    Ok(url.trim_end_matches('/').to_string())
}

fn token(merged: &Value) -> Result<String, AppError> {
    cfg_str(merged, "access_token")
        .or_else(|| cfg_str(merged, "token"))
        .ok_or_else(|| AppError::BadRequest("access_token Salesforce requis".into()))
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let base = instance(merged)?;
    let tok = token(merged)?;
    let client = http_client()?;
    let resp = client
        .get(format!("{base}/services/data/v59.0/sobjects"))
        .bearer_auth(&tok)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Salesforce : {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "Salesforce HTTP {}",
            resp.status()
        )));
    }
    Ok("Salesforce OK".into())
}

pub async fn read_tabular(
    merged: &Value,
    soql: Option<&str>,
    object: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let mode = cfg_str(merged, "mode")
        .or_else(|| cfg_str(merged, "api_mode"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    if mode == "cdc" || mode == "getupdated" {
        return cdc_get_updated(merged, object, limit).await;
    }
    if mode == "bulk" || mode == "bulk2" {
        return bulk_query(merged, soql, object, limit).await;
    }
    let lim = limit.unwrap_or(200).min(2000);
    let q = if let Some(s) = soql.map(str::trim).filter(|s| !s.is_empty()) {
        if s.to_ascii_lowercase().contains(" limit ") {
            s.to_string()
        } else {
            format!("{s} LIMIT {lim}")
        }
    } else {
        let obj = object
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| cfg_str(merged, "object"))
            .ok_or_else(|| AppError::BadRequest("SOQL ou object Salesforce requis".into()))?;
        format!("SELECT Id, Name FROM {obj} LIMIT {lim}")
    };
    let base = instance(merged)?;
    let tok = token(merged)?;
    let client = http_client()?;
    let url = format!(
        "{base}/services/data/v59.0/query?q={}",
        urlencoding_query(&q)
    );
    egress::validate_outbound_url(&url)?;
    let resp = client
        .get(&url)
        .bearer_auth(&tok)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Salesforce query : {e}")))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("Salesforce JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "Salesforce HTTP {status} : {val}"
        )));
    }
    let records = val
        .get("records")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let docs: Vec<Value> = records
        .into_iter()
        .map(|mut r| {
            if let Some(obj) = r.as_object_mut() {
                obj.remove("attributes");
            }
            r
        })
        .collect();
    Ok(docs_to_tabular(&docs))
}

fn urlencoding_query(q: &str) -> String {
    q.chars()
        .map(|c| match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
            ' ' => "+".into(),
            _ => format!("%{:02X}", c as u8),
        })
        .collect()
}

/// FT-84 — CDC incrémental via getUpdated + retrieve (pas Platform Events).
pub async fn cdc_get_updated(
    merged: &Value,
    object: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let object = object
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| cfg_str(merged, "object"))
        .ok_or_else(|| AppError::BadRequest("object Salesforce CDC requis".into()))?;
    let start = cfg_str(merged, "start")
        .or_else(|| cfg_str(merged, "startDate"))
        .ok_or_else(|| {
            AppError::BadRequest("start (ISO datetime) Salesforce CDC requis".into())
        })?;
    let end = cfg_str(merged, "end")
        .or_else(|| cfg_str(merged, "endDate"))
        .unwrap_or_else(|| chrono::Utc::now().to_rfc3339());
    let base = instance(merged)?;
    let tok = token(merged)?;
    let client = http_client()?;
    let url = format!(
        "{base}/services/data/v59.0/sobjects/{object}/updated/?start={}&end={}",
        urlencoding_query(&start),
        urlencoding_query(&end)
    );
    egress::validate_outbound_url(&url)?;
    let resp = client
        .get(&url)
        .bearer_auth(&tok)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("SF getUpdated : {e}")))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("SF getUpdated JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "SF getUpdated HTTP {status} : {val}"
        )));
    }
    let ids: Vec<String> = val
        .get("ids")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let lim = limit.unwrap_or(200).min(2000) as usize;
    let ids: Vec<_> = ids.into_iter().take(lim).collect();
    if ids.is_empty() {
        return Ok(vec![vec!["Id".into(), "cdc".into()]]);
    }
    let soql = format!(
        "SELECT Id, Name, LastModifiedDate FROM {object} WHERE Id IN ('{}')",
        ids.join("','")
    );
    let url = format!(
        "{base}/services/data/v59.0/query?q={}",
        urlencoding_query(&soql)
    );
    egress::validate_outbound_url(&url)?;
    let resp = client
        .get(&url)
        .bearer_auth(&tok)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("SF CDC retrieve : {e}")))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("SF CDC JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "SF CDC retrieve HTTP {status} : {val}"
        )));
    }
    let records = val
        .get("records")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let docs: Vec<Value> = records
        .into_iter()
        .map(|mut r| {
            if let Some(obj) = r.as_object_mut() {
                obj.remove("attributes");
                obj.insert("cdc".into(), Value::String("updated".into()));
            }
            r
        })
        .collect();
    Ok(docs_to_tabular(&docs))
}

/// FT-69 — Bulk 2.0 query job (async poll → CSV → tabular).
pub async fn bulk_query(
    merged: &Value,
    soql: Option<&str>,
    object: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let lim = limit.unwrap_or(10_000).min(100_000);
    let q = if let Some(s) = soql.map(str::trim).filter(|s| !s.is_empty()) {
        if s.to_ascii_lowercase().contains(" limit ") {
            s.to_string()
        } else {
            format!("{s} LIMIT {lim}")
        }
    } else {
        let obj = object
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| cfg_str(merged, "object"))
            .ok_or_else(|| AppError::BadRequest("SOQL ou object Salesforce Bulk requis".into()))?;
        format!("SELECT Id, Name FROM {obj} LIMIT {lim}")
    };
    let base = instance(merged)?;
    let tok = token(merged)?;
    let client = http_client()?;
    let create = client
        .post(format!("{base}/services/data/v59.0/jobs/query"))
        .bearer_auth(&tok)
        .json(&json!({
            "operation": "query",
            "query": q,
            "contentType": "CSV",
            "columnDelimiter": "COMMA",
            "lineEnding": "LF"
        }))
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("SF Bulk create : {e}")))?;
    let st = create.status();
    let created: Value = create
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("SF Bulk JSON : {e}")))?;
    if !st.is_success() {
        return Err(AppError::BadRequest(format!(
            "SF Bulk create HTTP {st} : {created}"
        )));
    }
    let job_id = created
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest("SF Bulk : job id manquant".into()))?
        .to_string();

    for _ in 0..60 {
        let resp = client
            .get(format!("{base}/services/data/v59.0/jobs/query/{job_id}"))
            .bearer_auth(&tok)
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("SF Bulk status : {e}")))?;
        let val: Value = resp
            .json()
            .await
            .map_err(|e| AppError::BadRequest(format!("SF Bulk status JSON : {e}")))?;
        let state = val
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        match state.as_str() {
            "JobComplete" => break,
            "Failed" | "Aborted" => {
                return Err(AppError::BadRequest(format!("SF Bulk {state} : {val}")));
            }
            _ => tokio::time::sleep(std::time::Duration::from_secs(2)).await,
        }
    }

    let results = client
        .get(format!(
            "{base}/services/data/v59.0/jobs/query/{job_id}/results"
        ))
        .bearer_auth(&tok)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("SF Bulk results : {e}")))?;
    if !results.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "SF Bulk results HTTP {}",
            results.status()
        )));
    }
    let csv = results
        .bytes()
        .await
        .map_err(|e| AppError::BadRequest(format!("SF Bulk body : {e}")))?;
    crate::tabular::parse_tabular(
        &csv,
        "csv",
        &["comma".into(), "newline".into()],
        &crate::tabular::TabularOpts::default(),
    )
}

/// FT-69 — Bulk 2.0 ingest (CSV upload + poll).
pub async fn bulk_ingest(
    merged: &Value,
    object: &str,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    let base = instance(merged)?;
    let tok = token(merged)?;
    let client = http_client()?;
    let operation = cfg_str(merged, "bulk_operation").unwrap_or_else(|| "insert".into());
    let create = client
        .post(format!("{base}/services/data/v59.0/jobs/ingest"))
        .bearer_auth(&tok)
        .json(&json!({
            "object": object,
            "operation": operation,
            "contentType": "CSV",
            "lineEnding": "LF",
            "columnDelimiter": "COMMA"
        }))
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("SF Bulk ingest create : {e}")))?;
    let st = create.status();
    let created: Value = create
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("SF Bulk ingest JSON : {e}")))?;
    if !st.is_success() {
        return Err(AppError::BadRequest(format!(
            "SF Bulk ingest create HTTP {st} : {created}"
        )));
    }
    let job_id = created
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest("SF Bulk ingest : job id manquant".into()))?
        .to_string();

    let mut csv_rows = Vec::with_capacity(rows.len() + 1);
    csv_rows.push(headers.to_vec());
    csv_rows.extend(rows.iter().cloned());
    let csv_bytes = crate::tabular::encode_tabular(
        &csv_rows,
        "csv",
        &["comma".into(), "newline".into()],
        &crate::tabular::TabularOpts::default(),
    )?;

    let put = client
        .put(format!(
            "{base}/services/data/v59.0/jobs/ingest/{job_id}/batches"
        ))
        .bearer_auth(&tok)
        .header("Content-Type", "text/csv")
        .body(csv_bytes)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("SF Bulk upload : {e}")))?;
    if !(put.status().is_success() || put.status().as_u16() == 201) {
        return Err(AppError::BadRequest(format!(
            "SF Bulk upload HTTP {}",
            put.status()
        )));
    }

    let _ = client
        .patch(format!("{base}/services/data/v59.0/jobs/ingest/{job_id}"))
        .bearer_auth(&tok)
        .json(&json!({ "state": "UploadComplete" }))
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("SF Bulk close : {e}")))?;

    for _ in 0..60 {
        let resp = client
            .get(format!("{base}/services/data/v59.0/jobs/ingest/{job_id}"))
            .bearer_auth(&tok)
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("SF Bulk ingest status : {e}")))?;
        let val: Value = resp
            .json()
            .await
            .map_err(|e| AppError::BadRequest(format!("SF Bulk ingest status JSON : {e}")))?;
        let state = val
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        match state.as_str() {
            "JobComplete" => return Ok(rows.len()),
            "Failed" | "Aborted" => {
                return Err(AppError::BadRequest(format!(
                    "SF Bulk ingest {state} : {val}"
                )));
            }
            _ => tokio::time::sleep(std::time::Duration::from_secs(2)).await,
        }
    }
    Err(AppError::BadRequest("SF Bulk ingest timeout".into()))
}

pub async fn write_rows(
    merged: &Value,
    object: Option<&str>,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    let object = object
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| cfg_str(merged, "object"))
        .ok_or_else(|| AppError::BadRequest("object Salesforce requis".into()))?;
    let mode = cfg_str(merged, "mode")
        .or_else(|| cfg_str(merged, "api_mode"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    if mode == "bulk" || mode == "bulk2" {
        return bulk_ingest(merged, &object, headers, rows).await;
    }
    let base = instance(merged)?;
    let tok = token(merged)?;
    let client = http_client()?;
    let mut n = 0usize;
    for row in rows {
        let mut body = serde_json::Map::new();
        for (i, h) in headers.iter().enumerate() {
            if h.eq_ignore_ascii_case("Id") {
                continue;
            }
            body.insert(
                h.clone(),
                Value::String(row.get(i).cloned().unwrap_or_default()),
            );
        }
        let id_idx = headers.iter().position(|h| h.eq_ignore_ascii_case("Id"));
        let id = id_idx.and_then(|i| row.get(i)).cloned().unwrap_or_default();
        let resp = if !id.is_empty() {
            client
                .patch(format!(
                    "{base}/services/data/v59.0/sobjects/{object}/{id}"
                ))
                .bearer_auth(&tok)
                .json(&Value::Object(body))
                .send()
                .await
        } else {
            client
                .post(format!("{base}/services/data/v59.0/sobjects/{object}"))
                .bearer_auth(&tok)
                .json(&Value::Object(body))
                .send()
                .await
        }
        .map_err(|e| AppError::BadRequest(format!("Salesforce write : {e}")))?;
        if !(resp.status().is_success() || resp.status().as_u16() == 204) {
            return Err(AppError::BadRequest(format!(
                "Salesforce write HTTP {}",
                resp.status()
            )));
        }
        n += 1;
    }
    Ok(n)
}
