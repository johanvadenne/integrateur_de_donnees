//! Connecteur Redshift (FT-59 + FT-66 UNLOAD/COPY via S3).

use serde_json::Value;

use super::postgres;
use super::tabular_json::cfg_str;
use crate::error::AppError;

fn with_defaults(merged: &Value) -> Value {
    let mut m = merged.clone();
    if let Some(obj) = m.as_object_mut() {
        if !obj.contains_key("port") {
            obj.insert("port".into(), Value::from(5439));
        }
        obj.entry("ssl".to_string())
            .or_insert_with(|| Value::String("require".into()));
    }
    m
}

/// Redshift parle le protocole PostgreSQL ; réutilise le connecteur PG.
pub async fn test(merged: &Value) -> Result<String, AppError> {
    let msg = postgres::test(&with_defaults(merged)).await?;
    Ok(msg.replace("PostgreSQL", "Redshift"))
}

pub async fn read_tabular(
    merged: &Value,
    table: Option<&str>,
    query: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let m = with_defaults(merged);
    let mode = cfg_str(merged, "mode")
        .or_else(|| cfg_str(merged, "redshift_mode"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    if mode == "unload" {
        return unload_then_read(&m, table, query, limit).await;
    }
    postgres::read_tabular(&m, table, query, limit).await
}

pub async fn write_rows(
    merged: &Value,
    table: &str,
    headers: &[String],
    rows: &[Vec<String>],
    truncate: bool,
) -> Result<usize, AppError> {
    let m = with_defaults(merged);
    let mode = cfg_str(merged, "mode")
        .or_else(|| cfg_str(merged, "redshift_mode"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    if mode == "copy" {
        return copy_from_s3(&m, table, truncate).await;
    }
    postgres::write_rows(&m, table, headers, rows, truncate).await
}

fn s3_path(merged: &Value) -> Result<String, AppError> {
    cfg_str(merged, "s3_path")
        .or_else(|| cfg_str(merged, "unload_path"))
        .ok_or_else(|| AppError::BadRequest("s3_path Redshift requis (s3://bucket/prefix/)".into()))
}

fn iam_clause(merged: &Value) -> Result<String, AppError> {
    if let Some(role) = cfg_str(merged, "iam_role") {
        return Ok(format!("IAM_ROLE '{role}'"));
    }
    let ak = cfg_str(merged, "access_key")
        .or_else(|| cfg_str(merged, "access_key_id"))
        .ok_or_else(|| {
            AppError::BadRequest("iam_role ou access_key/secret_key Redshift requis".into())
        })?;
    let sk = cfg_str(merged, "secret_key")
        .or_else(|| cfg_str(merged, "secret_access_key"))
        .ok_or_else(|| AppError::BadRequest("secret_key Redshift requis".into()))?;
    Ok(format!("ACCESS_KEY_ID '{ak}' SECRET_ACCESS_KEY '{sk}'"))
}

/// UNLOAD query/table → S3, puis lecture via connecteur s3 (CSV).
async fn unload_then_read(
    merged: &Value,
    table: Option<&str>,
    query: Option<&str>,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let path = s3_path(merged)?;
    if !path.starts_with("s3://") {
        return Err(AppError::BadRequest("s3_path doit commencer par s3://".into()));
    }
    let select = if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
        q.to_string()
    } else {
        let t = table
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("table ou query Redshift UNLOAD requis".into()))?;
        let lim = limit.unwrap_or(1000).min(100_000);
        format!("SELECT * FROM {t} LIMIT {lim}")
    };
    let auth = iam_clause(merged)?;
    let sql = format!(
        "UNLOAD ($${select}$$) TO '{path}' {auth} FORMAT AS CSV HEADER ALLOWOVERWRITE PARALLEL OFF"
    );
    postgres::execute_sql(merged, &sql).await?;

    // Relire le premier objet CSV via config S3 embarquée / dérivée.
    let (bucket, key_prefix) = parse_s3_uri(&path)?;
    let mut s3_cfg = merged.clone();
    if let Some(obj) = s3_cfg.as_object_mut() {
        obj.insert("bucket".into(), Value::String(bucket));
        if !obj.contains_key("region") {
            if let Some(r) = cfg_str(merged, "aws_region").or_else(|| cfg_str(merged, "region")) {
                obj.insert("region".into(), Value::String(r));
            }
        }
    }
    let entries = crate::connectors::s3::list(&s3_cfg, &key_prefix).await?;
    let file = entries
        .into_iter()
        .find(|e| !e.is_dir && (e.name.ends_with(".csv") || e.name.contains("000")))
        .ok_or_else(|| AppError::BadRequest("UNLOAD : aucun fichier CSV sur S3".into()))?;
    let bytes = crate::connectors::s3::read(&s3_cfg, &file.path).await?;
    crate::tabular::parse_tabular(
        &bytes,
        "csv",
        &["comma".into(), "newline".into()],
        &crate::tabular::TabularOpts::default(),
    )
}

/// COPY depuis s3_path vers table (données déjà sur S3).
pub async fn copy_from_s3(merged: &Value, table: &str, truncate: bool) -> Result<usize, AppError> {
    let path = s3_path(merged)?;
    if !path.starts_with("s3://") {
        return Err(AppError::BadRequest("s3_path doit commencer par s3://".into()));
    }
    if truncate {
        let ident = table
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
            .then_some(table)
            .ok_or_else(|| AppError::BadRequest("table Redshift invalide".into()))?;
        postgres::execute_sql(merged, &format!("TRUNCATE TABLE {ident}")).await?;
    }
    let auth = iam_clause(merged)?;
    let sql = format!(
        "COPY {table} FROM '{path}' {auth} FORMAT AS CSV IGNOREHEADER 1 TIMEFORMAT 'auto'"
    );
    postgres::execute_sql(merged, &sql).await?;
    Ok(0) // Redshift COPY ne renvoie pas le count facilement en v0
}

fn parse_s3_uri(uri: &str) -> Result<(String, String), AppError> {
    let rest = uri
        .strip_prefix("s3://")
        .ok_or_else(|| AppError::BadRequest("URI S3 invalide".into()))?;
    let (bucket, key) = rest
        .split_once('/')
        .map(|(b, k)| (b.to_string(), k.to_string()))
        .unwrap_or_else(|| (rest.to_string(), String::new()));
    if bucket.is_empty() {
        return Err(AppError::BadRequest("bucket S3 manquant".into()));
    }
    Ok((bucket, key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_uri() {
        let (b, k) = parse_s3_uri("s3://my-bucket/tmp/out/").unwrap();
        assert_eq!(b, "my-bucket");
        assert_eq!(k, "tmp/out/");
    }

    #[test]
    fn iam_role_clause() {
        let m = json!({ "iam_role": "arn:aws:iam::1:role/r" });
        assert!(iam_clause(&m).unwrap().contains("IAM_ROLE"));
    }
}
