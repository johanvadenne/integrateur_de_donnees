//! Connecteur FTP (suppaftp synchrone → spawn_blocking).
//! FTP en clair interdit sauf allow_plaintext=true.

use serde_json::Value;
use suppaftp::FtpStream;

use crate::error::AppError;

fn require_plaintext_opt_in(p: &Value) -> Result<(), AppError> {
    if p.get("allow_plaintext")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Ok(());
    }
    Err(AppError::BadRequest(
        "FTP en clair interdit — utilisez SFTP, ou allow_plaintext=true sur un réseau de confiance"
            .into(),
    ))
}

fn connect(p: &Value) -> Result<FtpStream, AppError> {
    require_plaintext_opt_in(p)?;
    let host = p
        .get("host")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("host requis".into()))?;
    let port = p.get("port").and_then(Value::as_u64).unwrap_or(21);
    crate::egress::validate_outbound_host(host, port as u16)?;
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

    let mut ftp = FtpStream::connect(&addr)
        .map_err(|e| AppError::BadRequest(format!("connexion FTP : {e}")))?;
    ftp.login(&user, &password)
        .map_err(|e| AppError::BadRequest(format!("authentification FTP : {e}")))?;
    Ok(ftp)
}

pub async fn test(p: &Value) -> Result<String, AppError> {
    let params = p.clone();
    tokio::task::spawn_blocking(move || {
        let mut ftp = connect(&params)?;
        let _ = ftp
            .pwd()
            .map_err(|e| AppError::BadRequest(format!("FTP pwd : {e}")))?;
        let _ = ftp.quit();
        Ok::<_, AppError>("FTP authentifié".into())
    })
    .await
    .map_err(|_| AppError::Internal)?
}

pub async fn read(p: &Value, path: &str) -> Result<Vec<u8>, AppError> {
    if path.trim().is_empty() {
        return Err(AppError::BadRequest("chemin distant requis".into()));
    }
    let params = p.clone();
    let remote = path.to_string();
    tokio::task::spawn_blocking(move || {
        let mut ftp = connect(&params)?;
        let cursor = ftp
            .retr_as_buffer(&remote)
            .map_err(|e| AppError::BadRequest(format!("lecture FTP {remote} : {e}")))?;
        let _ = ftp.quit();
        Ok::<_, AppError>(cursor.into_inner())
    })
    .await
    .map_err(|_| AppError::Internal)?
}

pub async fn write(p: &Value, path: &str, bytes: &[u8]) -> Result<(), AppError> {
    if path.trim().is_empty() {
        return Err(AppError::BadRequest("chemin distant requis".into()));
    }
    let params = p.clone();
    let remote = path.to_string();
    let payload = bytes.to_vec();
    tokio::task::spawn_blocking(move || {
        let mut ftp = connect(&params)?;
        let mut cursor = std::io::Cursor::new(payload);
        ftp.put_file(&remote, &mut cursor)
            .map_err(|e| AppError::BadRequest(format!("écriture FTP {remote} : {e}")))?;
        let _ = ftp.quit();
        Ok::<_, AppError>(())
    })
    .await
    .map_err(|_| AppError::Internal)?
}

pub async fn list(p: &Value, path: &str) -> Result<Vec<super::file::DirEntry>, AppError> {
    let params = p.clone();
    let remote = if path.trim().is_empty() {
        ".".to_string()
    } else {
        path.trim().to_string()
    };
    tokio::task::spawn_blocking(move || {
        let mut ftp = connect(&params)?;
        if remote != "." {
            ftp.cwd(&remote)
                .map_err(|e| AppError::BadRequest(format!("FTP cwd {remote} : {e}")))?;
        }
        let names = ftp
            .nlst(None)
            .map_err(|e| AppError::BadRequest(format!("listage FTP : {e}")))?;
        let _ = ftp.quit();

        let base = if remote == "." {
            String::new()
        } else {
            remote.trim_end_matches('/').to_string()
        };

        let mut entries = Vec::new();
        for raw in names {
            let name = raw.rsplit('/').next().unwrap_or(&raw).trim().to_string();
            if name.is_empty() || name == "." || name == ".." || name.starts_with('.') {
                continue;
            }
            // NLST ne distingue pas toujours fichiers/dossiers : on traite
            // sans extension courte comme dossier potentiel via / à la fin.
            let is_dir = raw.ends_with('/');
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
        Ok::<_, AppError>(entries)
    })
    .await
    .map_err(|_| AppError::Internal)?
}
