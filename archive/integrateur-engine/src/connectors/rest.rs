//! Connecteurs REST / no-code (lot 3B) : GraphQL, Airtable, Supabase, Baserow,
//! NocoDB, Snowflake. Uniquement HTTP (reqwest) — aucune dépendance nouvelle.
//! Chaque connecteur fusionne sa connexion (`resolve_connection`) puis appelle
//! l'API du service ; les secrets (jeton/clé) viennent des credentials chiffrés.

use std::collections::HashMap;
use std::time::Duration;

use reqwest::RequestBuilder;
use serde_json::{json, Value};

use super::{resolve_connection, single};
use crate::nodes::{Batch, Outputs};

pub(crate) fn client() -> anyhow::Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| anyhow::anyhow!("client HTTP : {e}"))
}

/// Envoie et parse la réponse JSON (erreur si statut non 2xx).
pub(crate) async fn send(req: RequestBuilder) -> anyhow::Result<Value> {
    let (status, text) = raw(req).await?;
    if !status.is_success() {
        anyhow::bail!(
            "HTTP {status} : {}",
            text.chars().take(300).collect::<String>()
        );
    }
    if text.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&text).map_err(|e| anyhow::anyhow!("réponse JSON invalide : {e}"))
}

/// Envoie sans exiger de corps JSON (écritures qui répondent vide).
async fn send_ok(req: RequestBuilder) -> anyhow::Result<()> {
    let (status, text) = raw(req).await?;
    if !status.is_success() {
        anyhow::bail!(
            "HTTP {status} : {}",
            text.chars().take(300).collect::<String>()
        );
    }
    Ok(())
}

pub(crate) async fn raw(req: RequestBuilder) -> anyhow::Result<(reqwest::StatusCode, String)> {
    let resp = req
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("requête : {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    Ok((status, text))
}

fn req_str<'a>(params: &'a Value, key: &str) -> anyhow::Result<&'a str> {
    params
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("config.{key} requis"))
}

fn operation(params: &Value) -> &str {
    params
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("read")
}

fn as_array(value: &Value) -> Vec<Value> {
    value.as_array().cloned().unwrap_or_default()
}

// ---------------------------------------------------------------------------
// GraphQL
// ---------------------------------------------------------------------------

/// `connector/graphql` : POST { query, variables } → data (aplati en lignes).
/// Config : `{ "url", "query", "variables": {…}, "token"|"headers" }`.
pub async fn graphql(
    config: &Value,
    _rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let url = req_str(&p, "url")?;
    crate::ssrf::validate_outbound_url(url)?;
    let query = req_str(&p, "query")?;
    let variables = p.get("variables").cloned().unwrap_or_else(|| json!({}));

    let req =
        auth(client()?.post(url), &p).json(&json!({ "query": query, "variables": variables }));
    let resp = send(req).await?;
    if let Some(errors) = resp.get("errors") {
        if !errors.is_null() && !as_array(errors).is_empty() {
            anyhow::bail!("GraphQL : {errors}");
        }
    }
    let data = resp.get("data").cloned().unwrap_or(Value::Null);
    Ok(single(flatten(data)))
}

/// data → lignes : si un seul champ tableau, on le prend ; sinon on encapsule.
fn flatten(data: Value) -> Batch {
    match data {
        Value::Array(items) => items,
        Value::Object(ref o) => {
            let arrays: Vec<&Value> = o.values().filter(|v| v.is_array()).collect();
            if arrays.len() == 1 {
                arrays[0].as_array().cloned().unwrap_or_default()
            } else {
                vec![data]
            }
        }
        Value::Null => Vec::new(),
        other => vec![other],
    }
}

/// Auth commune : `token` (bearer) + `headers` optionnels.
pub(crate) fn auth(mut req: RequestBuilder, p: &Value) -> RequestBuilder {
    if let Some(token) = p.get("token").and_then(Value::as_str) {
        req = req.bearer_auth(token);
    }
    if let Some(headers) = p.get("headers").and_then(Value::as_object) {
        for (k, v) in headers {
            if let Some(v) = v.as_str() {
                req = req.header(k, v);
            }
        }
    }
    req
}

// ---------------------------------------------------------------------------
// Airtable
// ---------------------------------------------------------------------------

/// `connector/airtable` : lecture (pagination offset) / création (lots de 10).
/// Config : `{ "base_id", "table", "api_key"|"token", "operation", "view" }`.
pub async fn airtable(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let base = req_str(&p, "base_id")?;
    let table = req_str(&p, "table")?;
    let key = p
        .get("api_key")
        .or_else(|| p.get("token"))
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("config.api_key requis"))?;
    let url = format!("https://api.airtable.com/v0/{base}/{}", urlencode(table));

    match operation(&p) {
        "read" => {
            let mut out = Vec::new();
            let mut offset: Option<String> = None;
            loop {
                let mut req = client()?.get(&url).bearer_auth(key);
                if let Some(view) = p.get("view").and_then(Value::as_str) {
                    req = req.query(&[("view", view)]);
                }
                if let Some(o) = &offset {
                    req = req.query(&[("offset", o.as_str())]);
                }
                let resp = send(req).await?;
                for rec in as_array(resp.get("records").unwrap_or(&Value::Null)) {
                    let mut fields = rec.get("fields").cloned().unwrap_or_else(|| json!({}));
                    if let (Some(obj), Some(id)) = (fields.as_object_mut(), rec.get("id")) {
                        obj.insert("id".into(), id.clone());
                    }
                    out.push(fields);
                }
                offset = resp.get("offset").and_then(Value::as_str).map(String::from);
                if offset.is_none() {
                    break;
                }
            }
            Ok(single(out))
        }
        "write" => {
            for chunk in rows.chunks(10) {
                let records: Vec<Value> = chunk.iter().map(|r| json!({ "fields": r })).collect();
                let req = client()?
                    .post(&url)
                    .bearer_auth(key)
                    .json(&json!({ "records": records }));
                send_ok(req).await?;
            }
            Ok(single(rows))
        }
        other => anyhow::bail!("connector/airtable : operation « {other} »"),
    }
}

// ---------------------------------------------------------------------------
// Supabase (PostgREST)
// ---------------------------------------------------------------------------

/// `connector/supabase` : lecture (select) / écriture (insert|upsert).
/// Config : `{ "url", "api_key"|"token", "table", "operation", "select",
/// "mode": "insert|upsert" }`.
pub async fn supabase(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let base = req_str(&p, "url")?.trim_end_matches('/');
    let table = req_str(&p, "table")?;
    let key = p
        .get("api_key")
        .or_else(|| p.get("token"))
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("config.api_key requis"))?;
    let endpoint = format!("{base}/rest/v1/{table}");

    match operation(&p) {
        "read" => {
            let select = p.get("select").and_then(Value::as_str).unwrap_or("*");
            let req = client()?
                .get(&endpoint)
                .query(&[("select", select)])
                .header("apikey", key)
                .bearer_auth(key);
            let resp = send(req).await?;
            Ok(single(as_array(&resp)))
        }
        "write" => {
            let upsert = p.get("mode").and_then(Value::as_str) == Some("upsert");
            let prefer = if upsert {
                "resolution=merge-duplicates,return=minimal"
            } else {
                "return=minimal"
            };
            let req = client()?
                .post(&endpoint)
                .header("apikey", key)
                .bearer_auth(key)
                .header("Prefer", prefer)
                .json(&Value::Array(rows.clone()));
            send_ok(req).await?;
            Ok(single(rows))
        }
        other => anyhow::bail!("connector/supabase : operation « {other} »"),
    }
}

// ---------------------------------------------------------------------------
// Baserow
// ---------------------------------------------------------------------------

/// `connector/baserow` : lecture (pagination) / création.
/// Config : `{ "url"?, "table_id", "token", "operation" }`.
pub async fn baserow(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let base = p
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("https://api.baserow.io")
        .trim_end_matches('/');
    let table = req_str(&p, "table_id")?;
    let token = req_str(&p, "token")?;
    let auth_header = format!("Token {token}");
    let endpoint = format!("{base}/api/database/rows/table/{table}/");

    match operation(&p) {
        "read" => {
            let mut out = Vec::new();
            let mut page = 1u64;
            loop {
                let req = client()?
                    .get(&endpoint)
                    .header("Authorization", &auth_header)
                    .query(&[("user_field_names", "true"), ("size", "200")])
                    .query(&[("page", page.to_string())]);
                let resp = send(req).await?;
                let batch = as_array(resp.get("results").unwrap_or(&Value::Null));
                let count = batch.len();
                out.extend(batch);
                if resp.get("next").and_then(Value::as_str).is_none() || count == 0 {
                    break;
                }
                page += 1;
            }
            Ok(single(out))
        }
        "write" => {
            for row in &rows {
                let req = client()?
                    .post(&endpoint)
                    .header("Authorization", &auth_header)
                    .query(&[("user_field_names", "true")])
                    .json(row);
                send_ok(req).await?;
            }
            Ok(single(rows))
        }
        other => anyhow::bail!("connector/baserow : operation « {other} »"),
    }
}

// ---------------------------------------------------------------------------
// NocoDB
// ---------------------------------------------------------------------------

/// `connector/nocodb` : lecture (liste) / création. API v2.
/// Config : `{ "url", "table", "token", "operation" }`.
pub async fn nocodb(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let base = req_str(&p, "url")?.trim_end_matches('/');
    let table = req_str(&p, "table")?;
    let token = req_str(&p, "token")?;
    let endpoint = format!("{base}/api/v2/tables/{table}/records");

    match operation(&p) {
        "read" => {
            let req = client()?
                .get(&endpoint)
                .header("xc-token", token)
                .query(&[("limit", "1000")]);
            let resp = send(req).await?;
            Ok(single(as_array(resp.get("list").unwrap_or(&resp))))
        }
        "write" => {
            let req = client()?
                .post(&endpoint)
                .header("xc-token", token)
                .json(&Value::Array(rows.clone()));
            send_ok(req).await?;
            Ok(single(rows))
        }
        other => anyhow::bail!("connector/nocodb : operation « {other} »"),
    }
}

// ---------------------------------------------------------------------------
// Snowflake (SQL REST API v2)
// ---------------------------------------------------------------------------

/// `connector/snowflake` : exécute un `statement` SQL via l'API REST v2
/// (auth par jeton bearer : OAuth ou Programmatic Access Token). SELECT →
/// lignes ; autres statements → exécution.
/// Config : `{ "account"|"url", "token", "statement", "database", "schema",
/// "warehouse", "role" }`.
pub async fn snowflake(
    config: &Value,
    _rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let base = match p.get("url").and_then(Value::as_str) {
        Some(u) => u.trim_end_matches('/').to_string(),
        None => format!("https://{}.snowflakecomputing.com", req_str(&p, "account")?),
    };
    let token = req_str(&p, "token")?;
    let statement = req_str(&p, "statement")?;

    let mut body = json!({ "statement": statement, "timeout": 60 });
    for field in ["database", "schema", "warehouse", "role"] {
        if let Some(v) = p.get(field).and_then(Value::as_str) {
            body[field] = json!(v);
        }
    }
    let req = client()?
        .post(format!("{base}/api/v2/statements"))
        .bearer_auth(token)
        .header("X-Snowflake-Authorization-Token-Type", "OAUTH")
        .header("Accept", "application/json")
        .json(&body);
    let resp = send(req).await?;

    // Colonnes depuis resultSetMetaData.rowType, données depuis data (tableau de tableaux)
    let columns: Vec<String> = resp
        .get("resultSetMetaData")
        .and_then(|m| m.get("rowType"))
        .and_then(Value::as_array)
        .map(|cols| {
            cols.iter()
                .map(|c| {
                    c.get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string()
                })
                .collect()
        })
        .unwrap_or_default();
    let out: Batch = as_array(resp.get("data").unwrap_or(&Value::Null))
        .into_iter()
        .map(|row| {
            let cells = as_array(&row);
            let mut obj = serde_json::Map::new();
            for (i, cell) in cells.into_iter().enumerate() {
                let name = columns
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| format!("col_{i}"));
                obj.insert(name, cell);
            }
            Value::Object(obj)
        })
        .collect();
    Ok(single(out))
}

// ---------------------------------------------------------------------------
// Telegram (Bot API)
// ---------------------------------------------------------------------------

/// `connector/telegram` : send (sendMessage) / read (getUpdates).
/// Config : `{ "token", "chat_id", "text", "operation": "send|read" }`.
pub async fn telegram(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let token = req_str(&p, "token")?;
    let base = format!("https://api.telegram.org/bot{token}");

    match p.get("operation").and_then(Value::as_str).unwrap_or("send") {
        "send" => {
            let chat_id = req_str(&p, "chat_id")?;
            for text in messages(&p, &rows, "text") {
                let req = client()?
                    .post(format!("{base}/sendMessage"))
                    .json(&json!({ "chat_id": chat_id, "text": text }));
                send_ok(req).await?;
            }
            Ok(single(rows))
        }
        "read" => {
            let resp = send(client()?.get(format!("{base}/getUpdates"))).await?;
            Ok(single(as_array(resp.get("result").unwrap_or(&Value::Null))))
        }
        other => anyhow::bail!("connector/telegram : operation « {other} » (send ou read)"),
    }
}

// ---------------------------------------------------------------------------
// Discord (webhook ou bot)
// ---------------------------------------------------------------------------

/// `connector/discord` : send (webhook ou bot) / read (messages du canal, bot).
/// Config : `{ "webhook_url"? | "token"+"channel_id", "content",
/// "operation": "send|read" }`.
pub async fn discord(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;

    match p.get("operation").and_then(Value::as_str).unwrap_or("send") {
        "send" => {
            let contents = messages(&p, &rows, "content");
            if let Some(webhook) = p.get("webhook_url").and_then(Value::as_str) {
                crate::ssrf::validate_outbound_url(webhook)?;
                for content in contents {
                    send_ok(client()?.post(webhook).json(&json!({ "content": content }))).await?;
                }
            } else {
                let token = req_str(&p, "token")?;
                let channel = req_str(&p, "channel_id")?;
                let url = format!("https://discord.com/api/v10/channels/{channel}/messages");
                for content in contents {
                    let req = client()?
                        .post(&url)
                        .header("Authorization", format!("Bot {token}"))
                        .json(&json!({ "content": content }));
                    send_ok(req).await?;
                }
            }
            Ok(single(rows))
        }
        "read" => {
            let token = req_str(&p, "token")?;
            let channel = req_str(&p, "channel_id")?;
            let url = format!("https://discord.com/api/v10/channels/{channel}/messages");
            let req = client()?
                .get(&url)
                .header("Authorization", format!("Bot {token}"))
                .query(&[("limit", "50")]);
            Ok(single(as_array(&send(req).await?)))
        }
        other => anyhow::bail!("connector/discord : operation « {other} » (send ou read)"),
    }
}

// ---------------------------------------------------------------------------
// OAuth : Reddit + requête authentifiée générique (LinkedIn, Messenger, …)
// ---------------------------------------------------------------------------

fn access_token(p: &Value) -> anyhow::Result<&str> {
    p.get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("connexion OAuth requise (jeton absent)"))
}

/// `connector/reddit` : lit les posts d'un subreddit (connexion OAuth `reddit`).
/// Config : `{ connection_id, subreddit, listing: new|hot|top, limit }`.
pub async fn reddit(
    config: &Value,
    _rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let token = access_token(&p)?;
    let subreddit = req_str(&p, "subreddit")?;
    let listing = p.get("listing").and_then(Value::as_str).unwrap_or("new");
    let limit = p
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(25)
        .to_string();

    let req = client()?
        .get(format!("https://oauth.reddit.com/r/{subreddit}/{listing}"))
        .bearer_auth(token)
        .header("User-Agent", "integrateur-de-donnees/0.1")
        .query(&[("limit", limit.as_str())]);
    let resp = send(req).await?;
    let out: Batch = resp
        .get("data")
        .and_then(|d| d.get("children"))
        .and_then(Value::as_array)
        .map(|children| {
            children
                .iter()
                .filter_map(|c| c.get("data").cloned())
                .collect()
        })
        .unwrap_or_default();
    Ok(single(out))
}

/// `connector/oauth_request` : appel HTTP authentifié par le jeton d'une
/// connexion OAuth (couvre LinkedIn, Messenger et toute API bearer).
/// Config : `{ connection_id, url, method, headers, body, json_path }`.
pub async fn oauth_request(
    config: &Value,
    _rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let token = access_token(&p)?;
    let url = req_str(&p, "url")?;
    crate::ssrf::validate_outbound_url(url)?;
    let method = p
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("GET")
        .to_uppercase();
    let c = client()?;
    let mut req = match method.as_str() {
        "GET" => c.get(url),
        "POST" => c.post(url),
        "PUT" => c.put(url),
        "PATCH" => c.patch(url),
        "DELETE" => c.delete(url),
        other => anyhow::bail!("méthode HTTP non supportée : {other}"),
    }
    .bearer_auth(token)
    .header("User-Agent", "integrateur-de-donnees/0.1");
    if let Some(headers) = p.get("headers").and_then(Value::as_object) {
        for (k, v) in headers {
            if let Some(v) = v.as_str() {
                req = req.header(k, v);
            }
        }
    }
    if let Some(body) = p.get("body") {
        if !body.is_null() {
            req = req.json(body);
        }
    }
    let resp = send(req).await?;
    // Extraction optionnelle d'un chemin (ex. "data.children") avant aplatissement.
    let data = match p.get("json_path").and_then(Value::as_str) {
        Some(path) => {
            let pointer = format!("/{}", path.trim_matches('/').replace('.', "/"));
            resp.pointer(&pointer).cloned().unwrap_or(Value::Null)
        }
        None => resp,
    };
    Ok(single(flatten(data)))
}

/// Messages à envoyer : `config[field]` (une fois), sinon le champ de chaque ligne.
fn messages(p: &Value, rows: &Batch, field: &str) -> Vec<String> {
    if let Some(s) = p.get(field).and_then(Value::as_str) {
        return vec![s.to_string()];
    }
    rows.iter()
        .map(|r| match r.get(field) {
            Some(Value::String(s)) => s.clone(),
            Some(other) => other.to_string(),
            None => r.to_string(),
        })
        .collect()
}

/// Encodage minimal pour un segment d'URL (nom de table Airtable).
fn urlencode(raw: &str) -> String {
    raw.chars()
        .map(|c| match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
            ' ' => "%20".to_string(),
            other => other
                .to_string()
                .bytes()
                .map(|b| format!("%{b:02X}"))
                .collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flatten_picks_single_array_field() {
        let data = json!({ "users": [{ "id": 1 }, { "id": 2 }] });
        assert_eq!(flatten(data).len(), 2);
        // objet sans champ tableau → une ligne
        assert_eq!(flatten(json!({ "ok": true })).len(), 1);
        // tableau direct
        assert_eq!(flatten(json!([1, 2, 3])).len(), 3);
    }

    #[test]
    fn urlencode_escapes_spaces() {
        assert_eq!(urlencode("Ma Table"), "Ma%20Table");
        assert_eq!(urlencode("clients"), "clients");
    }
}
