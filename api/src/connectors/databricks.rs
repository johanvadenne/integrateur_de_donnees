//! Connecteur Databricks SQL (FT-60 v0) — Statement Execution API.

use serde_json::{json, Value};

use super::tabular_json::{cfg_str, docs_to_tabular};
use crate::egress;
use crate::error::AppError;

fn http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| AppError::Internal)
}

fn base(merged: &Value) -> Result<String, AppError> {
    let host = cfg_str(merged, "host")
        .ok_or_else(|| AppError::BadRequest("host Databricks requis".into()))?;
    let host = host.trim_start_matches("https://").trim_start_matches("http://");
    let url = format!("https://{host}");
    egress::validate_outbound_url(&url)?;
    Ok(url)
}

fn token(merged: &Value) -> Result<String, AppError> {
    cfg_str(merged, "token")
        .or_else(|| cfg_str(merged, "access_token"))
        .ok_or_else(|| AppError::BadRequest("token Databricks requis".into()))
}

fn warehouse_id(merged: &Value) -> Option<String> {
    cfg_str(merged, "warehouse_id").or_else(|| cfg_str(merged, "http_path").and_then(|p| {
        p.split('/').last().map(str::to_string)
    }))
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let base = base(merged)?;
    let tok = token(merged)?;
    let client = http_client()?;
    let resp = client
        .get(format!("{base}/api/2.0/sql/warehouses"))
        .bearer_auth(&tok)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Databricks : {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "Databricks HTTP {}",
            resp.status()
        )));
    }
    Ok("Databricks OK".into())
}

pub async fn read_tabular(
    merged: &Value,
    query: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let q = query
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("query SQL Databricks requise".into()))?;
    let lower = q.to_ascii_lowercase();
    if !(lower.starts_with("select") || lower.starts_with("with") || lower.starts_with("show") || lower.starts_with("describe")) {
        return Err(AppError::BadRequest(
            "Databricks Source : SELECT/WITH uniquement".into(),
        ));
    }
    let lim = limit.unwrap_or(1000).min(10_000);
    let sql = if lower.contains(" limit ") {
        q.to_string()
    } else {
        format!("{q} LIMIT {lim}")
    };
    let base = base(merged)?;
    let tok = token(merged)?;
    let wid = warehouse_id(merged)
        .ok_or_else(|| AppError::BadRequest("warehouse_id Databricks requis".into()))?;
    let client = http_client()?;
    let body = json!({
        "warehouse_id": wid,
        "statement": sql,
        "wait_timeout": "50s",
        "disposition": "INLINE",
        "format": "JSON_ARRAY",
    });
    let resp = client
        .post(format!("{base}/api/2.0/sql/statements"))
        .bearer_auth(&tok)
        .json(&body)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Databricks : {e}")))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("Databricks JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "Databricks HTTP {status} : {val}"
        )));
    }
    let colnames: Vec<String> = val
        .pointer("/manifest/schema/columns")
        .and_then(Value::as_array)
        .map(|cols| {
            cols.iter()
                .filter_map(|c| c.get("name").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let data_arr = val
        .pointer("/result/data_array")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut docs = Vec::new();
    for row in data_arr {
        let cells = row.as_array().cloned().unwrap_or_default();
        let mut obj = serde_json::Map::new();
        for (i, name) in colnames.iter().enumerate() {
            let cell = cells
                .get(i)
                .map(|v| match v {
                    Value::Null => String::new(),
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                })
                .unwrap_or_default();
            obj.insert(name.clone(), Value::String(cell));
        }
        docs.push(Value::Object(obj));
    }
    Ok(docs_to_tabular(&docs))
}

/// FT-68 — Unity Catalog HTTP browse (list catalogs / schemas / tables).
pub async fn list_unity(
    merged: &Value,
    catalog: Option<&str>,
    schema: Option<&str>,
) -> Result<Value, AppError> {
    let base = base(merged)?;
    let tok = token(merged)?;
    let client = http_client()?;
    if let (Some(cat), Some(sch)) = (
        catalog.map(str::trim).filter(|s| !s.is_empty()),
        schema.map(str::trim).filter(|s| !s.is_empty()),
    ) {
        let url = format!("{base}/api/2.1/unity-catalog/tables?catalog_name={cat}&schema_name={sch}");
        egress::validate_outbound_url(&url)?;
        let resp = client
            .get(&url)
            .bearer_auth(&tok)
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("Unity tables : {e}")))?;
        let status = resp.status();
        let val: Value = resp
            .json()
            .await
            .map_err(|e| AppError::BadRequest(format!("Unity JSON : {e}")))?;
        if !status.is_success() {
            return Err(AppError::BadRequest(format!(
                "Unity tables HTTP {status} : {val}"
            )));
        }
        return Ok(val);
    }
    if let Some(cat) = catalog.map(str::trim).filter(|s| !s.is_empty()) {
        let url = format!("{base}/api/2.1/unity-catalog/schemas?catalog_name={cat}");
        egress::validate_outbound_url(&url)?;
        let resp = client
            .get(&url)
            .bearer_auth(&tok)
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("Unity schemas : {e}")))?;
        let status = resp.status();
        let val: Value = resp
            .json()
            .await
            .map_err(|e| AppError::BadRequest(format!("Unity JSON : {e}")))?;
        if !status.is_success() {
            return Err(AppError::BadRequest(format!(
                "Unity schemas HTTP {status} : {val}"
            )));
        }
        return Ok(val);
    }
    let url = format!("{base}/api/2.1/unity-catalog/catalogs");
    egress::validate_outbound_url(&url)?;
    let resp = client
        .get(&url)
        .bearer_auth(&tok)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Unity catalogs : {e}")))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("Unity JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "Unity catalogs HTTP {status} : {val}"
        )));
    }
    Ok(val)
}

pub async fn describe_table(
    merged: &Value,
    full_name: &str,
) -> Result<Value, AppError> {
    let base = base(merged)?;
    let tok = token(merged)?;
    let client = http_client()?;
    let url = format!("{base}/api/2.1/unity-catalog/tables/{full_name}");
    egress::validate_outbound_url(&url)?;
    let resp = client
        .get(&url)
        .bearer_auth(&tok)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Unity describe : {e}")))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("Unity JSON : {e}")))?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "Unity describe HTTP {status} : {val}"
        )));
    }
    Ok(val)
}

pub async fn write_rows(
    merged: &Value,
    table: Option<&str>,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    let table = table
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("table Databricks requise".into()))?;
    let cols = headers.join(", ");
    let mut n = 0usize;
    for row in rows {
        let vals: Vec<String> = (0..headers.len())
            .map(|i| {
                let v = row.get(i).cloned().unwrap_or_default().replace('\'', "''");
                format!("'{v}'")
            })
            .collect();
        let sql = format!(
            "INSERT INTO {table} ({cols}) VALUES ({})",
            vals.join(", ")
        );
        let base = base(merged)?;
        let tok = token(merged)?;
        let wid = warehouse_id(merged)
            .ok_or_else(|| AppError::BadRequest("warehouse_id Databricks requis".into()))?;
        let client = http_client()?;
        let body = json!({
            "warehouse_id": wid,
            "statement": sql,
            "wait_timeout": "50s",
        });
        let resp = client
            .post(format!("{base}/api/2.0/sql/statements"))
            .bearer_auth(&tok)
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("Databricks INSERT : {e}")))?;
        if !resp.status().is_success() {
            return Err(AppError::BadRequest(format!(
                "Databricks INSERT HTTP {}",
                resp.status()
            )));
        }
        n += 1;
    }
    Ok(n)
}
