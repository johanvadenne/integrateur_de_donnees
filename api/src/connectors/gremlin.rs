//! Connecteur Gremlin (FT-57 v0) — HTTP TinkerPop / Neptune-style.

use serde_json::{json, Value};

use super::tabular_json::{cfg_str, docs_to_tabular};
use crate::egress;
use crate::error::AppError;

fn endpoint(merged: &Value) -> Result<String, AppError> {
    let ep = cfg_str(merged, "endpoint")
        .or_else(|| cfg_str(merged, "base_url"))
        .ok_or_else(|| AppError::BadRequest("endpoint Gremlin requis".into()))?;
    egress::validate_outbound_url(&ep)?;
    Ok(ep.trim_end_matches('/').to_string())
}

fn http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| AppError::Internal)
}

fn gate_read(script: &str) -> Result<(), AppError> {
    let lower = script.to_ascii_lowercase();
    for f in ["addv", "addedge", "drop()", "property(", "mergev", "mergee"] {
        if lower.contains(f) {
            return Err(AppError::BadRequest(format!(
                "Gremlin Source : écriture interdite (« {f} »)"
            )));
        }
    }
    Ok(())
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let ep = endpoint(merged)?;
    let client = http_client()?;
    let body = json!({ "gremlin": "g.V().limit(1).count()" });
    let resp = client
        .post(format!("{ep}/gremlin"))
        .json(&body)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Gremlin : {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "Gremlin HTTP {}",
            resp.status()
        )));
    }
    Ok("Gremlin OK".into())
}

pub async fn read_tabular(
    merged: &Value,
    script: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let script = script
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("script Gremlin requis".into()))?;
    gate_read(script)?;
    let lim = limit.unwrap_or(100).min(5000);
    let q = if script.contains("limit(") {
        script.to_string()
    } else {
        format!("{script}.limit({lim})")
    };
    let ep = endpoint(merged)?;
    let client = http_client()?;
    let resp = client
        .post(format!("{ep}/gremlin"))
        .json(&json!({ "gremlin": q }))
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Gremlin : {e}")))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("Gremlin JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!("Gremlin HTTP {status} : {val}")));
    }
    let data = val
        .pointer("/result/data")
        .or_else(|| val.get("result"))
        .cloned()
        .unwrap_or(val);
    let docs = match data {
        Value::Array(a) => a
            .into_iter()
            .map(|x| match x {
                Value::Object(_) => x,
                other => json!({ "value": other }),
            })
            .collect(),
        Value::Object(o) => vec![Value::Object(o)],
        other => vec![json!({ "value": other })],
    };
    Ok(docs_to_tabular(&docs))
}

pub async fn write_rows(
    merged: &Value,
    script: Option<&str>,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    let template = script
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("g.addV('BorderFlowRow')");
    let ep = endpoint(merged)?;
    let client = http_client()?;
    let mut n = 0usize;
    for row in rows {
        let mut props = String::new();
        for (i, h) in headers.iter().enumerate() {
            let v = row.get(i).cloned().unwrap_or_default().replace('\'', "\\'");
            props.push_str(&format!(".property('{h}','{v}')"));
        }
        let q = format!("{template}{props}");
        let resp = client
            .post(format!("{ep}/gremlin"))
            .json(&json!({ "gremlin": q }))
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("Gremlin write : {e}")))?;
        if !resp.status().is_success() {
            return Err(AppError::BadRequest(format!(
                "Gremlin write HTTP {}",
                resp.status()
            )));
        }
        n += 1;
    }
    Ok(n)
}
