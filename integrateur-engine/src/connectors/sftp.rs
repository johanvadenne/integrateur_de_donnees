//! Connecteur SFTP (lot 3C) via russh (pur Rust, pas de dépendance C).
//! Lit/écrit un fichier distant via SSH, (dé)sérialisé selon son format.
//! Config (fusionnée) : `{ "host", "port", "user", "password", "path",
//! "operation": "read|write", "format", "delimiter" }`.

use std::collections::HashMap;
use std::sync::Arc;

use russh::client;
use russh_sftp::client::SftpSession;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::{decode_rows, encode_rows, resolve_connection, single};
use crate::nodes::{Batch, Outputs};

/// Handler client : vérifie l'empreinte SHA256 de la clé hôte (S12).
struct Client {
    /// Empreinte attendue (`SHA256:…` ou hex/base64), si fournie.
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

/// Ouvre une session SFTP (SSH + sous-système) depuis les paramètres fusionnés.
pub(crate) async fn session(p: &Value) -> anyhow::Result<SftpSession> {
    let host = p
        .get("host")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("connector/sftp : config.host requis"))?;
    let port = p.get("port").and_then(Value::as_u64).unwrap_or(22) as u16;
    let user = p.get("user").and_then(Value::as_str).unwrap_or("root");
    let password = p.get("password").and_then(Value::as_str).unwrap_or("");
    let allow_insecure = p
        .get("allow_insecure_host_key")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let expected_fingerprint = p
        .get("host_fingerprint")
        .and_then(Value::as_str)
        .map(str::to_string);
    if !allow_insecure && expected_fingerprint.is_none() {
        anyhow::bail!(
            "connector/sftp : configurez host_fingerprint (SHA256) ou \
             allow_insecure_host_key=true"
        );
    }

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
    .map_err(|e| anyhow::anyhow!("connexion SFTP (clé hôte ?) : {e}"))?;
    let authenticated = session
        .authenticate_password(user, password)
        .await
        .map_err(|e| anyhow::anyhow!("authentification SFTP : {e}"))?;
    if !authenticated {
        anyhow::bail!("authentification SFTP refusée (utilisateur / mot de passe)");
    }
    let channel = session
        .channel_open_session()
        .await
        .map_err(|e| anyhow::anyhow!("canal SSH : {e}"))?;
    channel
        .request_subsystem(true, "sftp")
        .await
        .map_err(|e| anyhow::anyhow!("sous-système SFTP : {e}"))?;
    SftpSession::new(channel.into_stream())
        .await
        .map_err(|e| anyhow::anyhow!("session SFTP : {e}"))
}

pub async fn sftp(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let path = p
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("connector/sftp : config.path requis"))?;
    let sftp = session(&p).await?;

    match p.get("operation").and_then(Value::as_str).unwrap_or("read") {
        "read" => {
            let mut file = sftp
                .open(path)
                .await
                .map_err(|e| anyhow::anyhow!("ouverture SFTP {path} : {e}"))?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)
                .await
                .map_err(|e| anyhow::anyhow!("lecture SFTP : {e}"))?;
            Ok(single(decode_rows(&p, &bytes, path)?))
        }
        "write" => {
            let bytes = encode_rows(&p, &rows, path)?;
            let mut file = sftp
                .create(path)
                .await
                .map_err(|e| anyhow::anyhow!("création SFTP {path} : {e}"))?;
            file.write_all(&bytes)
                .await
                .map_err(|e| anyhow::anyhow!("écriture SFTP : {e}"))?;
            file.flush().await.ok();
            Ok(single(rows))
        }
        other => anyhow::bail!("connector/sftp : operation « {other} » (read ou write)"),
    }
}
