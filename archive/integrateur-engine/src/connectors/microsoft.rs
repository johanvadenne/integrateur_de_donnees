//! Connecteurs Microsoft Graph (lot 3E-2) : Excel (en ligne), Outlook, Teams.
//! HTTP avec `Authorization: Bearer {access_token}` (jeton rafraîchi par l'API,
//! injecté via la connexion OAuth `microsoft`).

use std::collections::HashMap;

use serde_json::{json, Value};

use super::{resolve_connection, single};
use crate::nodes::{Batch, Outputs};

const GRAPH: &str = "https://graph.microsoft.com/v1.0";

fn token(params: &Value) -> anyhow::Result<String> {
    params
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .ok_or_else(|| anyhow::anyhow!("connexion Microsoft requise (jeton OAuth absent)"))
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
        .map_err(|e| anyhow::anyhow!("requête Graph : {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        anyhow::bail!(
            "Graph {status} : {}",
            text.chars().take(300).collect::<String>()
        );
    }
    if text.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&text).map_err(|e| anyhow::anyhow!("réponse Graph illisible : {e}"))
}

fn required<'a>(params: &'a Value, key: &str) -> anyhow::Result<&'a str> {
    params
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("config.{key} requis"))
}

// ---------------------------------------------------------------------------
// Excel (en ligne)
// ---------------------------------------------------------------------------

/// `connector/ms_excel` : lecture/écriture d'une plage d'un classeur OneDrive.
/// Config : `{ connection_id, item_id, worksheet, range, operation }`.
pub async fn excel(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let token = token(&p)?;
    let item = required(&p, "item_id")?;
    let sheet = p
        .get("worksheet")
        .and_then(Value::as_str)
        .unwrap_or("Sheet1");
    let range = p.get("range").and_then(Value::as_str).unwrap_or("A1:Z1000");
    let url = format!(
        "{GRAPH}/me/drive/items/{item}/workbook/worksheets('{sheet}')/range(address='{range}')"
    );

    match p.get("operation").and_then(Value::as_str).unwrap_or("read") {
        "read" => {
            let resp = send(http()?.get(&url).bearer_auth(&token)).await?;
            let grid = resp
                .get("values")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            Ok(single(grid_to_rows(&grid)))
        }
        "write" => {
            let grid = rows_to_grid(&rows);
            send(
                http()?
                    .patch(&url)
                    .bearer_auth(&token)
                    .json(&json!({ "values": grid })),
            )
            .await?;
            Ok(single(rows))
        }
        other => anyhow::bail!("connector/ms_excel : operation « {other} »"),
    }
}

// ---------------------------------------------------------------------------
// Outlook (mail)
// ---------------------------------------------------------------------------

/// `connector/ms_outlook` : lister des messages ou envoyer un mail.
/// Config : `{ connection_id, operation, query, limit, to, subject, body }`.
pub async fn outlook(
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
                .get(format!("{GRAPH}/me/messages"))
                .bearer_auth(&token)
                .query(&[
                    ("$top", limit.as_str()),
                    ("$select", "id,subject,from,receivedDateTime,bodyPreview"),
                ]);
            if let Some(q) = p.get("query").and_then(Value::as_str) {
                req = req.query(&[("$search", format!("\"{q}\""))]);
            }
            let resp = send(req).await?;
            let out: Batch = resp
                .get("value")
                .and_then(Value::as_array)
                .map(|msgs| msgs.iter().map(outlook_summary).collect())
                .unwrap_or_default();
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
                        .and_then(Value::as_str)
                        .map(String::from)
                })
                .unwrap_or_default();
            send(
                http()?
                    .post(format!("{GRAPH}/me/sendMail"))
                    .bearer_auth(&token)
                    .json(&json!({
                        "message": {
                            "subject": subject,
                            "body": { "contentType": "Text", "content": body },
                            "toRecipients": [{ "emailAddress": { "address": to } }]
                        },
                        "saveToSentItems": true
                    })),
            )
            .await?;
            Ok(single(rows))
        }
        other => anyhow::bail!("connector/ms_outlook : operation « {other} »"),
    }
}

fn outlook_summary(message: &Value) -> Value {
    json!({
        "id": message.get("id").and_then(Value::as_str).unwrap_or(""),
        "from": message.get("from").and_then(|f| f.get("emailAddress")).and_then(|a| a.get("address")).and_then(Value::as_str).unwrap_or(""),
        "subject": message.get("subject").and_then(Value::as_str).unwrap_or(""),
        "date": message.get("receivedDateTime").and_then(Value::as_str).unwrap_or(""),
        "preview": message.get("bodyPreview").and_then(Value::as_str).unwrap_or(""),
    })
}

// ---------------------------------------------------------------------------
// Teams (messages de canal)
// ---------------------------------------------------------------------------

/// `connector/ms_teams` : lire/envoyer des messages d'un canal.
/// Config : `{ connection_id, team_id, channel_id, operation, content, limit }`.
pub async fn teams(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let token = token(&p)?;
    let team = required(&p, "team_id")?;
    let channel = required(&p, "channel_id")?;
    let base = format!("{GRAPH}/teams/{team}/channels/{channel}/messages");

    match p.get("operation").and_then(Value::as_str).unwrap_or("read") {
        "read" => {
            let limit = p
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(20)
                .to_string();
            let resp = send(
                http()?
                    .get(&base)
                    .bearer_auth(&token)
                    .query(&[("$top", limit.as_str())]),
            )
            .await?;
            let out: Batch = resp
                .get("value")
                .and_then(Value::as_array)
                .map(|msgs| msgs.iter().map(teams_summary).collect())
                .unwrap_or_default();
            Ok(single(out))
        }
        "send" => {
            let content = p
                .get("content")
                .and_then(Value::as_str)
                .map(String::from)
                .or_else(|| {
                    rows.first()
                        .and_then(|r| r.get("content"))
                        .and_then(Value::as_str)
                        .map(String::from)
                })
                .ok_or_else(|| anyhow::anyhow!("send : config.content requis"))?;
            send(
                http()?
                    .post(&base)
                    .bearer_auth(&token)
                    .json(&json!({ "body": { "content": content } })),
            )
            .await?;
            Ok(single(rows))
        }
        other => anyhow::bail!("connector/ms_teams : operation « {other} »"),
    }
}

fn teams_summary(message: &Value) -> Value {
    json!({
        "id": message.get("id").and_then(Value::as_str).unwrap_or(""),
        "from": message.get("from").and_then(|f| f.get("user")).and_then(|u| u.get("displayName")).and_then(Value::as_str).unwrap_or(""),
        "content": message.get("body").and_then(|b| b.get("content")).and_then(Value::as_str).unwrap_or(""),
        "date": message.get("createdDateTime").and_then(Value::as_str).unwrap_or(""),
    })
}

// --- Grille ↔ lignes (partagé avec Sheets, formats identiques) -------------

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
