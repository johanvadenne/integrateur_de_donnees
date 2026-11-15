//! Connecteur S3 / MinIO / R2 (FT-32 v0) — HeadBucket, list, get, put.

use aws_credential_types::Credentials;
use aws_sdk_s3::config::{BehaviorVersion, Region};
use aws_sdk_s3::primitives::ByteStream;
use aws_sdk_s3::Client;
use serde_json::Value;

use super::file::DirEntry;
use super::tabular_json::cfg_str;
use crate::egress;
use crate::error::AppError;

fn bucket(merged: &Value) -> Result<String, AppError> {
    cfg_str(merged, "bucket").ok_or_else(|| AppError::BadRequest("bucket requis".into()))
}

fn region(merged: &Value) -> String {
    cfg_str(merged, "region").unwrap_or_else(|| "us-east-1".into())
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

async fn client(merged: &Value) -> Result<(Client, String), AppError> {
    let bucket = bucket(merged)?;
    let region = region(merged);
    let access_key = cfg_str(merged, "access_key")
        .ok_or_else(|| AppError::BadRequest("access_key requis".into()))?;
    let secret_key = merged
        .get("secret_key")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if secret_key.is_empty() {
        return Err(AppError::BadRequest("secret_key requis".into()));
    }

    let creds = Credentials::new(access_key, secret_key, None, None, "borderflow");
    let mut loader = aws_config::defaults(BehaviorVersion::latest())
        .region(Region::new(region.clone()))
        .credentials_provider(creds);

    if let Some(endpoint) = cfg_str(merged, "endpoint") {
        let parsed = url::Url::parse(&endpoint)
            .map_err(|e| AppError::BadRequest(format!("endpoint S3 invalide : {e}")))?;
        let host = parsed
            .host_str()
            .ok_or_else(|| AppError::BadRequest("endpoint S3 sans hôte".into()))?;
        let port = parsed
            .port_or_known_default()
            .unwrap_or(if parsed.scheme() == "https" { 443 } else { 80 });
        egress::validate_outbound_host(host, port)?;
        loader = loader.endpoint_url(endpoint);
    }

    let shared = loader.load().await;
    let mut conf = aws_sdk_s3::config::Builder::from(&shared);
    if merged
        .get("force_path_style")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        conf = conf.force_path_style(true);
    }
    Ok((Client::from_conf(conf.build()), bucket))
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let (client, bucket) = client(merged).await?;
    client
        .head_bucket()
        .bucket(&bucket)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("HeadBucket S3 : {e}")))?;
    Ok(format!("S3 OK (bucket {bucket})"))
}

pub async fn list(merged: &Value, path: &str) -> Result<Vec<DirEntry>, AppError> {
    let (client, bucket) = client(merged).await?;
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
    let resp = client
        .list_objects_v2()
        .bucket(&bucket)
        .prefix(&prefix)
        .delimiter("/")
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("ListObjects S3 : {e}")))?;

    let mut out = Vec::new();
    for cp in resp.common_prefixes() {
        if let Some(p) = cp.prefix() {
            let name = p
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or(p)
                .to_string();
            out.push(DirEntry {
                name,
                path: p.to_string(),
                is_dir: true,
            });
        }
    }
    for obj in resp.contents() {
        if let Some(key) = obj.key() {
            if key == prefix {
                continue;
            }
            let name = key.rsplit('/').next().unwrap_or(key).to_string();
            out.push(DirEntry {
                name,
                path: key.to_string(),
                is_dir: false,
            });
        }
    }
    Ok(out)
}

pub async fn read(merged: &Value, path: &str) -> Result<Vec<u8>, AppError> {
    let key = object_key(path)?;
    let (client, bucket) = client(merged).await?;
    let resp = client
        .get_object()
        .bucket(&bucket)
        .key(&key)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("GetObject S3 : {e}")))?;
    let bytes = resp
        .body
        .collect()
        .await
        .map_err(|e| AppError::BadRequest(format!("lecture corps S3 : {e}")))?
        .into_bytes()
        .to_vec();
    Ok(bytes)
}

pub async fn write(merged: &Value, path: &str, bytes: &[u8]) -> Result<(), AppError> {
    let key = object_key(path)?;
    let (client, bucket) = client(merged).await?;
    client
        .put_object()
        .bucket(&bucket)
        .key(&key)
        .body(ByteStream::from(bytes.to_vec()))
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("PutObject S3 : {e}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_key_rejects_empty_and_dotdot() {
        assert!(object_key("").is_err());
        assert!(object_key("../x").is_err());
        assert_eq!(object_key("/a/b.csv").unwrap(), "a/b.csv");
    }
}
