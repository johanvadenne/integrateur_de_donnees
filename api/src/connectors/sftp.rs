//! Connecteur SFTP via russh (empreinte hôte ou allow_insecure).

use std::sync::Arc;

use russh::client;
use russh_sftp::client::SftpSession;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::error::AppError;

struct Client {
    expected_fingerprint: Option<String>,
    allow_insecure: bool,
}

#[async_trait::async_trait]
impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &russh::keys::key::PublicKey,
    ) -> Result<bool, Self::Error> {
        if self.allow_insecure {
            return Ok(true);
        }
        let Some(expected) = self.expected_fingerprint.as_deref() else {
            return Ok(false);
        };
        let actual = server_public_key.fingerprint();
        let expected_norm = expected.trim().trim_start_matches("SHA256:");
        let actual_norm = actual.trim().trim_start_matches("SHA256:");
        Ok(actual_norm.eq_ignore_ascii_case(expected_norm))
    }
}

async fn session(p: &Value) -> Result<SftpSession, AppError> {
    let host = p
        .get("host")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("host requis".into()))?;
    let port = p.get("port").and_then(Value::as_u64).unwrap_or(22) as u16;
    let user = p
        .get("user")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("utilisateur requis".into()))?;
    let password = p.get("password").and_then(Value::as_str).unwrap_or("");
    let allow_insecure = p
        .get("allow_insecure_host_key")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let expected_fingerprint = p
        .get("host_fingerprint")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if !allow_insecure && expected_fingerprint.is_none() {
        return Err(AppError::BadRequest(
            "configurez host_fingerprint (SHA256) ou allow_insecure_host_key=true".into(),
        ));
    }

    crate::egress::validate_outbound_host(host, port)?;

    let ssh_config = Arc::new(client::Config::default());
    let mut session = client::connect(
        ssh_config,
        (host, port),
        Client {
            expected_fingerprint,
            allow_insecure,
        },
    )
    .await
    .map_err(|e| AppError::BadRequest(format!("connexion SFTP : {e}")))?;

    let authenticated = session
        .authenticate_password(user, password)
        .await
        .map_err(|e| AppError::BadRequest(format!("authentification SFTP : {e}")))?;
    if !authenticated {
        return Err(AppError::BadRequest(
            "authentification SFTP refusée (utilisateur / mot de passe)".into(),
        ));
    }

    let channel = session
        .channel_open_session()
        .await
        .map_err(|e| AppError::BadRequest(format!("canal SSH : {e}")))?;
    channel
        .request_subsystem(true, "sftp")
        .await
        .map_err(|e| AppError::BadRequest(format!("sous-système SFTP : {e}")))?;
    SftpSession::new(channel.into_stream())
        .await
        .map_err(|e| AppError::BadRequest(format!("session SFTP : {e}")))
}

pub async fn test(p: &Value) -> Result<String, AppError> {
    let sftp = session(p).await?;
    let _ = sftp
        .read_dir(".")
        .await
        .map_err(|e| AppError::BadRequest(format!("listage SFTP : {e}")))?;
    Ok("SFTP authentifié".into())
}

pub async fn read(p: &Value, path: &str) -> Result<Vec<u8>, AppError> {
    if path.trim().is_empty() {
        return Err(AppError::BadRequest("chemin distant requis".into()));
    }
    let sftp = session(p).await?;
    let mut file = sftp
        .open(path)
        .await
        .map_err(|e| AppError::BadRequest(format!("ouverture SFTP {path} : {e}")))?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)
        .await
        .map_err(|e| AppError::BadRequest(format!("lecture SFTP : {e}")))?;
    Ok(buf)
}

pub async fn write(p: &Value, path: &str, bytes: &[u8]) -> Result<(), AppError> {
    if path.trim().is_empty() {
        return Err(AppError::BadRequest("chemin distant requis".into()));
    }
    let sftp = session(p).await?;
    let mut file = sftp
        .create(path)
        .await
        .map_err(|e| AppError::BadRequest(format!("création SFTP {path} : {e}")))?;
    file.write_all(bytes)
        .await
        .map_err(|e| AppError::BadRequest(format!("écriture SFTP : {e}")))?;
    file.flush()
        .await
        .map_err(|e| AppError::BadRequest(format!("flush SFTP : {e}")))?;
    Ok(())
}

pub async fn list(p: &Value, path: &str) -> Result<Vec<super::file::DirEntry>, AppError> {
    let remote = if path.trim().is_empty() { "." } else { path.trim() };
    let sftp = session(p).await?;
    let dir = sftp
        .read_dir(remote)
        .await
        .map_err(|e| AppError::BadRequest(format!("listage SFTP : {e}")))?;

    let base = if remote == "." {
        String::new()
    } else {
        remote.trim_end_matches('/').to_string()
    };

    let mut entries = Vec::new();
    for item in dir {
        let name = item.file_name();
        if name == "." || name == ".." || name.starts_with('.') {
            continue;
        }
        let is_dir = item.file_type().is_dir();
        let full = if base.is_empty() {
            name.clone()
        } else {
            format!("{base}/{name}")
        };
        entries.push(super::file::DirEntry {
            name,
            path: full,
            is_dir,
        });
    }
    entries.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });
    Ok(entries)
}
