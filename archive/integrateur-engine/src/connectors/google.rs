//! Connecteurs Google (lot 3E) : Sheets, Drive, Gmail. HTTP avec un
//! `Authorization: Bearer {access_token}` — le jeton est déjà rafraîchi par
//! l'API (voir `oauth::ensure_fresh`) et injecté via la connexion OAuth.

use std::collections::HashMap;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::{json, Value};

use super::{decode_rows, resolve_connection, single};
use crate::nodes::{Batch, Outputs};

fn token(params: &Value) -> anyhow::Result<String> {
    params
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .ok_or_else(|| anyhow::anyhow!("connexion Google requise (jeton OAuth absent)"))
}

fn http() -> anyhow::Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| anyhow::anyhow!("client HTTP : {e}"))
}

async fn send(req: reqwest::RequestBuilder) -> anyhow::Result<Value> {
    let resp = req
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("requête Google : {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        anyhow::bail!(
            "Google {status} : {}",
            text.chars().take(300).collect::<String>()
        );
    }
    if text.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&text).map_err(|e| anyhow::anyhow!("réponse Google illisible : {e}"))
}

fn required<'a>(params: &'a Value, key: &str) -> anyhow::Result<&'a str> {
    params
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("config.{key} requis"))
}

// ---------------------------------------------------------------------------
// Google Sheets
// ---------------------------------------------------------------------------

/// `connector/google_sheets` : lecture/écriture d'une plage. 1re ligne = entêtes.
/// Config : `{ connection_id, spreadsheet_id, range, operation }`.
pub async fn sheets(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let token = token(&p)?;
    let id = required(&p, "spreadsheet_id")?;
    let range = p.get("range").and_then(Value::as_str).unwrap_or("A1:Z1000");
    let base = format!("https://sheets.googleapis.com/v4/spreadsheets/{id}/values/{range}");

    match p.get("operation").and_then(Value::as_str).unwrap_or("read") {
        "read" => {
            let resp = send(http()?.get(&base).bearer_auth(&token)).await?;
            let grid = resp
                .get("values")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            Ok(single(grid_to_rows(&grid)))
        }
        "write" => {
            let grid = rows_to_grid(&rows);
            let req = http()?
                .put(&base)
                .query(&[("valueInputOption", "RAW")])
                .bearer_auth(&token)
                .json(&json!({ "values": grid }));
            send(req).await?;
            Ok(single(rows))
        }
        other => anyhow::bail!("connector/google_sheets : operation « {other} »"),
    }
}

/// Grille (tableau de tableaux) → lignes objets (1re ligne = entêtes).
fn grid_to_rows(grid: &[Value]) -> Batch {
    let Some((header, body)) = grid.split_first() else {
        return Vec::new();
    };
    let columns: Vec<String> = header
        .as_array()
        .map(|h| {
            h.iter()
                .map(|c| c.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();
    body.iter()
        .map(|row| {
            let cells = row.as_array().cloned().unwrap_or_default();
            let mut obj = serde_json::Map::new();
            for (i, name) in columns.iter().enumerate() {
                obj.insert(name.clone(), cells.get(i).cloned().unwrap_or(Value::Null));
            }
            Value::Object(obj)
        })
        .collect()
}

/// Lignes objets → grille (entêtes = union des clés).
fn rows_to_grid(rows: &[Value]) -> Vec<Vec<Value>> {
    let mut columns: Vec<String> = Vec::new();
    for row in rows {
        if let Some(obj) = row.as_object() {
            for key in obj.keys() {
                if !columns.contains(key) {
                    columns.push(key.clone());
                }
            }
        }
    }
    let mut grid = vec![columns.iter().map(|c| json!(c)).collect::<Vec<_>>()];
    for row in rows {
        grid.push(
            columns
                .iter()
                .map(|c| row.get(c).cloned().unwrap_or(Value::Null))
                .collect(),
        );
    }
    grid
}

// ---------------------------------------------------------------------------
// Google Drive
// ---------------------------------------------------------------------------

/// `connector/google_drive` : lister/télécharger, ou créer un fichier.
/// Config : `{ connection_id, operation, file_id, query, name, format }`.
pub async fn drive(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let token = token(&p)?;

    match p.get("operation").and_then(Value::as_str).unwrap_or("read") {
        "read" => {
            if let Some(file_id) = p.get("file_id").and_then(Value::as_str) {
                // Téléchargement du contenu → parse selon le format.
                let resp = http()?
                    .get(format!(
                        "https://www.googleapis.com/drive/v3/files/{file_id}"
                    ))
                    .query(&[("alt", "media")])
                    .bearer_auth(&token)
                    .send()
                    .await
                    .map_err(|e| anyhow::anyhow!("téléchargement Drive : {e}"))?;
                if !resp.status().is_success() {
                    anyhow::bail!("Drive {} au téléchargement", resp.status());
                }
                let bytes = resp
                    .bytes()
                    .await
                    .map_err(|e| anyhow::anyhow!("lecture : {e}"))?;
                let name = p.get("name").and_then(Value::as_str).unwrap_or("file.csv");
                Ok(single(decode_rows(&p, &bytes, name)?))
            } else {
                // Liste des fichiers.
                let mut req = http()?
                    .get("https://www.googleapis.com/drive/v3/files")
                    .bearer_auth(&token)
                    .query(&[("fields", "files(id,name,mimeType,modifiedTime,size)")]);
                if let Some(q) = p.get("query").and_then(Value::as_str) {
                    req = req.query(&[("q", q)]);
                }
                let resp = send(req).await?;
                Ok(single(
                    resp.get("files")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default(),
                ))
            }
        }
        "write" => {
            // 2 étapes (pas de multipart) : métadonnées puis contenu.
            let name = p
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("export.json");
            let created = send(
                http()?
                    .post("https://www.googleapis.com/drive/v3/files")
                    .bearer_auth(&token)
                    .json(&json!({ "name": name })),
            )
            .await?;
            let file_id = created
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("création Drive : id manquant"))?;
            let bytes = super::encode_rows(&p, &rows, name)?;
            let req = http()?
                .patch(format!(
                    "https://www.googleapis.com/upload/drive/v3/files/{file_id}"
                ))
                .query(&[("uploadType", "media")])
                .bearer_auth(&token)
                .body(bytes);
            send(req).await?;
            Ok(single(rows))
        }
        other => anyhow::bail!("connector/google_drive : operation « {other} »"),
    }
}

// ---------------------------------------------------------------------------
// Gmail
// ---------------------------------------------------------------------------

/// `connector/gmail` : lister des messages (métadonnées) ou envoyer un mail.
/// Config : `{ connection_id, operation, query, limit, to, subject, body }`.
pub async fn gmail(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let token = token(&p)?;

    match p.get("operation").and_then(Value::as_str).unwrap_or("read") {
        "read" => {
            let limit = p
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(20)
                .to_string();
            let mut req = http()?
                .get("https://gmail.googleapis.com/gmail/v1/users/me/messages")
                .bearer_auth(&token)
                .query(&[("maxResults", limit.as_str())]);
            if let Some(q) = p.get("query").and_then(Value::as_str) {
                req = req.query(&[("q", q)]);
            }
            let list = send(req).await?;
            let ids = list
                .get("messages")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut out = Vec::new();
            for message in ids {
                let Some(id) = message.get("id").and_then(Value::as_str) else {
                    continue;
                };
                let detail = send(
                    http()?
                        .get(format!(
                            "https://gmail.googleapis.com/gmail/v1/users/me/messages/{id}"
                        ))
                        .bearer_auth(&token)
                        .query(&[("format", "metadata")])
                        .query(&[("metadataHeaders", "From")])
                        .query(&[("metadataHeaders", "Subject")])
                        .query(&[("metadataHeaders", "Date")]),
                )
                .await?;
                out.push(gmail_summary(id, &detail));
            }
            Ok(single(out))
        }
        "send" => {
            let to = required(&p, "to")?;
            let subject = p.get("subject").and_then(Value::as_str).unwrap_or("");
            let body = p
                .get("body")
                .and_then(Value::as_str)
                .map(String::from)
                .or_else(|| {
                    rows.first()
                        .and_then(|r| r.get("body"))
                        .and_then(|v| v.as_str())
                        .map(String::from)
                })
                .unwrap_or_default();
            let raw = format!("To: {to}\r\nSubject: {subject}\r\n\r\n{body}");
            let encoded = URL_SAFE_NO_PAD.encode(raw.as_bytes());
            send(
                http()?
                    .post("https://gmail.googleapis.com/gmail/v1/users/me/messages/send")
                    .bearer_auth(&token)
                    .json(&json!({ "raw": encoded })),
            )
            .await?;
            Ok(single(rows))
        }
        other => anyhow::bail!("connector/gmail : operation « {other} »"),
    }
}

fn gmail_summary(id: &str, detail: &Value) -> Value {
    let header = |name: &str| {
        detail
            .get("payload")
            .and_then(|p| p.get("headers"))
            .and_then(Value::as_array)
            .and_then(|hs| {
                hs.iter()
                    .find(|h| h.get("name").and_then(Value::as_str) == Some(name))
            })
            .and_then(|h| h.get("value").and_then(Value::as_str))
            .unwrap_or("")
            .to_string()
    };
    json!({
        "id": id,
        "from": header("From"),
        "subject": header("Subject"),
        "date": header("Date"),
        "snippet": detail.get("snippet").and_then(Value::as_str).unwrap_or(""),
    })
}
