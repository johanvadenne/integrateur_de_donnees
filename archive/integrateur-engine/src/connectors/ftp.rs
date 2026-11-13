//! Connecteur FTP (lot 3C). suppaftp est synchrone → exécuté dans un
//! `spawn_blocking`. Lit/écrit un fichier distant, (dé)sérialisé selon son
//! format (csv/json/jsonl/xlsx). Config (fusionnée avec la connexion) :
//! `{ "host", "port", "user", "password", "path", "operation": "read|write",
//! "format", "delimiter" }`.

use std::collections::HashMap;
use std::io::Cursor;

use serde_json::Value;
use suppaftp::FtpStream;

use super::{decode_rows, encode_rows, resolve_connection, single};
use crate::nodes::{Batch, Outputs};

pub async fn ftp(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    // S13 : FTP en clair — interdit sauf opt-in explicite (préférer SFTP).
    if !p
        .get("allow_plaintext")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        anyhow::bail!(
            "connector/ftp : FTP en clair interdit — utilisez SFTP, ou \
             allow_plaintext=true sur un réseau de confiance"
        );
    }
    let host = p
        .get("host")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("connector/ftp : config.host requis"))?;
    let port = p.get("port").and_then(Value::as_u64).unwrap_or(21);
    let addr = format!("{host}:{port}");
    let user = p
        .get("user")
        .and_then(Value::as_str)
        .unwrap_or("anonymous")
        .to_string();
    let password = p
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let path = p
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("connector/ftp : config.path requis"))?
        .to_string();

    match p.get("operation").and_then(Value::as_str).unwrap_or("read") {
        "read" => {
            let remote = path.clone();
            let bytes = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
                let mut ftp = FtpStream::connect(&addr)
                    .map_err(|e| anyhow::anyhow!("connexion FTP : {e}"))?;
                ftp.login(&user, &password)
                    .map_err(|e| anyhow::anyhow!("login FTP : {e}"))?;
                let cursor = ftp
                    .retr_as_buffer(&remote)
                    .map_err(|e| anyhow::anyhow!("lecture FTP {remote} : {e}"))?;
                let _ = ftp.quit();
                Ok(cursor.into_inner())
            })
            .await??;
            Ok(single(decode_rows(&p, &bytes, &path)?))
        }
        "write" => {
            let bytes = encode_rows(&p, &rows, &path)?;
            let remote = path.clone();
            tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
                let mut ftp = FtpStream::connect(&addr)
                    .map_err(|e| anyhow::anyhow!("connexion FTP : {e}"))?;
                ftp.login(&user, &password)
                    .map_err(|e| anyhow::anyhow!("login FTP : {e}"))?;
                ftp.put_file(&remote, &mut Cursor::new(bytes))
                    .map_err(|e| anyhow::anyhow!("écriture FTP {remote} : {e}"))?;
                let _ = ftp.quit();
                Ok(())
            })
            .await??;
            Ok(single(rows))
        }
        other => anyhow::bail!("connector/ftp : operation « {other} » (read ou write)"),
    }
}
