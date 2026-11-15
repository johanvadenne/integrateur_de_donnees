//! Connecteur Athena (FT-61 Source + FT-67 CTAS cible).

use aws_config::BehaviorVersion;
use aws_sdk_athena::types::{QueryExecutionContext, ResultConfiguration};
use aws_sdk_athena::Client;
use serde_json::Value;
use tokio::time::{sleep, Duration};

use super::tabular_json::{cfg_str, docs_to_tabular};
use crate::error::AppError;

async fn client(merged: &Value) -> Result<Client, AppError> {
    let region = cfg_str(merged, "region").unwrap_or_else(|| "us-east-1".into());
    let mut loader =
        aws_config::defaults(BehaviorVersion::latest()).region(aws_config::Region::new(region));
    if let (Some(ak), Some(sk)) = (
        cfg_str(merged, "access_key").or_else(|| cfg_str(merged, "access_key_id")),
        cfg_str(merged, "secret_key").or_else(|| cfg_str(merged, "secret_access_key")),
    ) {
        let creds = aws_credential_types::Credentials::new(ak, sk, None, None, "borderflow");
        loader = loader.credentials_provider(creds);
    }
    Ok(Client::new(&loader.load().await))
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let client = client(merged).await?;
    client
        .list_work_groups()
        .max_results(1)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Athena : {e}")))?;
    Ok("Athena OK".into())
}

pub async fn read_tabular(
    merged: &Value,
    query: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let q = query
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("query Athena requise".into()))?;
    let lower = q.to_ascii_lowercase();
    if !(lower.starts_with("select") || lower.starts_with("with") || lower.starts_with("show")) {
        return Err(AppError::BadRequest(
            "Athena Source : SELECT/WITH uniquement".into(),
        ));
    }
    let output = cfg_str(merged, "output_location")
        .or_else(|| cfg_str(merged, "s3_output"))
        .ok_or_else(|| AppError::BadRequest("output_location S3 Athena requis".into()))?;
    let database = cfg_str(merged, "database").unwrap_or_else(|| "default".into());
    let lim = limit.unwrap_or(1000).min(5000);
    let sql = if lower.contains(" limit ") {
        q.to_string()
    } else {
        format!("{q} LIMIT {lim}")
    };

    let client = client(merged).await?;
    let started = client
        .start_query_execution()
        .query_string(&sql)
        .query_execution_context(
            QueryExecutionContext::builder()
                .database(database)
                .build(),
        )
        .result_configuration(
            ResultConfiguration::builder()
                .output_location(output)
                .build(),
        )
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Athena start : {e}")))?;
    let qid = started
        .query_execution_id()
        .ok_or_else(|| AppError::BadRequest("Athena : pas d’execution id".into()))?
        .to_string();

    for _ in 0..60 {
        let st = client
            .get_query_execution()
            .query_execution_id(&qid)
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("Athena status : {e}")))?;
        let state = st
            .query_execution()
            .and_then(|q| q.status())
            .and_then(|s| s.state())
            .map(|s| s.as_str().to_string())
            .unwrap_or_default();
        match state.as_str() {
            "SUCCEEDED" => break,
            "FAILED" | "CANCELLED" => {
                return Err(AppError::BadRequest(format!("Athena {state}")));
            }
            _ => sleep(Duration::from_secs(1)).await,
        }
    }

    let results = client
        .get_query_results()
        .query_execution_id(&qid)
        .max_results(lim as i32)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Athena results : {e}")))?;

    let rows_raw: Vec<_> = results
        .result_set()
        .map(|r| r.rows().to_vec())
        .unwrap_or_default();
    if rows_raw.is_empty() {
        return Ok(vec![]);
    }
    let headers: Vec<String> = rows_raw[0]
        .data()
        .iter()
        .map(|c| c.var_char_value().unwrap_or("").to_string())
        .collect();
    let mut docs = Vec::new();
    for row in rows_raw.iter().skip(1) {
        let mut obj = serde_json::Map::new();
        let cells = row.data();
        for (i, h) in headers.iter().enumerate() {
            let v = cells
                .get(i)
                .and_then(|c| c.var_char_value())
                .unwrap_or("")
                .to_string();
            obj.insert(h.clone(), Value::String(v));
        }
        docs.push(Value::Object(obj));
    }
    Ok(docs_to_tabular(&docs))
}

async fn wait_query(client: &Client, qid: &str) -> Result<(), AppError> {
    for _ in 0..90 {
        let st = client
            .get_query_execution()
            .query_execution_id(qid)
            .send()
            .await
            .map_err(|e| AppError::BadRequest(format!("Athena status : {e}")))?;
        let state = st
            .query_execution()
            .and_then(|q| q.status())
            .and_then(|s| s.state())
            .map(|s| s.as_str().to_string())
            .unwrap_or_default();
        match state.as_str() {
            "SUCCEEDED" => return Ok(()),
            "FAILED" | "CANCELLED" => {
                return Err(AppError::BadRequest(format!("Athena {state}")));
            }
            _ => sleep(Duration::from_secs(1)).await,
        }
    }
    Err(AppError::BadRequest("Athena timeout".into()))
}

fn safe_ident(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Cible FT-67 : `CREATE TABLE … AS SELECT` (CTAS) vers Parquet S3.
pub async fn write_ctas(
    merged: &Value,
    table: &str,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    let table = table.trim();
    if table.is_empty()
        || !table
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
    {
        return Err(AppError::BadRequest("table Athena CTAS invalide".into()));
    }
    if headers.is_empty() {
        return Err(AppError::BadRequest("Athena CTAS : colonnes requises".into()));
    }
    if rows.len() > 500 {
        return Err(AppError::BadRequest(
            "Athena CTAS v0 : max 500 lignes (sinon staging externe)".into(),
        ));
    }
    let output = cfg_str(merged, "output_location")
        .or_else(|| cfg_str(merged, "s3_output"))
        .ok_or_else(|| AppError::BadRequest("output_location S3 Athena requis".into()))?;
    let database = cfg_str(merged, "database").unwrap_or_else(|| "default".into());
    let staging = cfg_str(merged, "staging_s3")
        .or_else(|| cfg_str(merged, "ctas_location"))
        .unwrap_or_else(|| format!("{}/ctas/{table}/", output.trim_end_matches('/')));

    let sql = if let Some(custom) = cfg_str(merged, "ctas_select") {
        format!(
            "CREATE TABLE {database}.{table} WITH (format='PARQUET', external_location='{staging}') AS {custom}"
        )
    } else {
        let unions: Vec<String> = rows
            .iter()
            .map(|row| {
                let cells: Vec<String> = headers
                    .iter()
                    .enumerate()
                    .map(|(i, h)| {
                        let v = row.get(i).cloned().unwrap_or_default().replace('\'', "''");
                        format!("'{v}' AS {}", safe_ident(h))
                    })
                    .collect();
                format!("SELECT {}", cells.join(", "))
            })
            .collect();
        if unions.is_empty() {
            let cells: Vec<String> = headers
                .iter()
                .map(|h| format!("CAST(NULL AS varchar) AS {}", safe_ident(h)))
                .collect();
            format!(
                "CREATE TABLE {database}.{table} WITH (format='PARQUET', external_location='{staging}') AS SELECT {} WHERE 1=0",
                cells.join(", ")
            )
        } else {
            format!(
                "CREATE TABLE {database}.{table} WITH (format='PARQUET', external_location='{staging}') AS {}",
                unions.join(" UNION ALL ")
            )
        }
    };

    let client = client(merged).await?;
    let started = client
        .start_query_execution()
        .query_string(&sql)
        .query_execution_context(
            QueryExecutionContext::builder()
                .database(&database)
                .build(),
        )
        .result_configuration(
            ResultConfiguration::builder()
                .output_location(&output)
                .build(),
        )
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("Athena CTAS start : {e}")))?;
    let qid = started
        .query_execution_id()
        .ok_or_else(|| AppError::BadRequest("Athena : pas d’execution id".into()))?
        .to_string();
    wait_query(&client, &qid).await?;
    Ok(rows.len())
}
