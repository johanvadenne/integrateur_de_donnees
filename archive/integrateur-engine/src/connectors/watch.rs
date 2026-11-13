//! Triggers connecteurs : détection par polling des nouveaux éléments —
//! fichiers (FTP/SFTP/Google Drive), courriels (IMAP/Gmail), messages
//! (Telegram/Discord). Chaque poll reçoit un **curseur opaque** (position du
//! poll précédent) et renvoie (nouveau curseur, nouveaux éléments). Un curseur
//! vide = premier poll : on initialise le curseur sur l'état courant SANS
//! émettre d'éléments (pas de déclenchement rétroactif).

use serde_json::{json, Value};

use super::{rest, sftp};

fn str_of<'a>(p: &'a Value, key: &str) -> Option<&'a str> {
    p.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn required<'a>(p: &'a Value, key: &str) -> anyhow::Result<&'a str> {
    str_of(p, key).ok_or_else(|| anyhow::anyhow!("config.{key} requis"))
}

/// Sonde une source. `params` = config connexion + credentials + config du
/// trigger fusionnés. Renvoie `(curseur, éléments)`.
pub async fn poll(source: &str, params: &Value, cursor: &str) -> anyhow::Result<(String, Vec<Value>)> {
    match source {
        "ftp" => ftp_poll(params, cursor).await,
        "sftp" => sftp_poll(params, cursor).await,
        "imap" => imap_poll(params, cursor).await,
        "gmail" => gmail_poll(params, cursor).await,
        "google_drive" => drive_poll(params, cursor).await,
        "telegram" => telegram_poll(params, cursor).await,
        "discord" => discord_poll(params, cursor).await,
        other => anyhow::bail!(
            "source de trigger inconnue : {other} (ftp, sftp, imap, gmail, google_drive, telegram, discord)"
        ),
    }
}

/// Matching glob minimal (`*` = n'importe quoi) — même sémantique que les
/// file watchers locaux de l'API.
fn glob_match(pattern: &str, name: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == name;
    }
    let mut rest = name;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        match rest.find(part) {
            Some(pos) => {
                if i == 0 && pos != 0 {
                    return false;
                }
                rest = &rest[pos + part.len()..];
            }
            None => return false,
        }
    }
    parts
        .last()
        .is_none_or(|last| last.is_empty() || name.ends_with(last))
}

// ---------------------------------------------------------------------------
// Fichiers distants
// ---------------------------------------------------------------------------

/// FTP : curseur = mtime maximal vu, format `%Y-%m-%dT%H:%M:%S` (comparaison
/// lexicographique = chronologique). Répertoire vide au premier poll → epoch
/// (tout fichier ultérieur déclenche, sans dépendre de l'horloge locale).
async fn ftp_poll(p: &Value, cursor: &str) -> anyhow::Result<(String, Vec<Value>)> {
    // Aligné sur connectors/ftp.rs (S13).
    if !p
        .get("allow_plaintext")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        anyhow::bail!(
            "connector/ftp : FTP en clair interdit — utilisez SFTP, ou allow_plaintext=true"
        );
    }
    let host = required(p, "host")?.to_string();
    let port = p.get("port").and_then(Value::as_u64).unwrap_or(21);
    let user = str_of(p, "user").unwrap_or("anonymous").to_string();
    let password = str_of(p, "password").unwrap_or("").to_string();
    let dir = str_of(p, "path").unwrap_or("/").to_string();
    let pattern = str_of(p, "pattern").unwrap_or("*").to_string();
    let cursor = cursor.to_string();

    tokio::task::spawn_blocking(move || -> anyhow::Result<(String, Vec<Value>)> {
        let mut ftp = suppaftp::FtpStream::connect(format!("{host}:{port}"))
            .map_err(|e| anyhow::anyhow!("connexion FTP : {e}"))?;
        ftp.login(&user, &password)
            .map_err(|e| anyhow::anyhow!("login FTP : {e}"))?;
        if !dir.is_empty() && dir != "." {
            ftp.cwd(&dir)
                .map_err(|e| anyhow::anyhow!("répertoire FTP {dir} : {e}"))?;
        }
        let names = ftp
            .nlst(None)
            .map_err(|e| anyhow::anyhow!("listing FTP : {e}"))?;

        let mut max_seen = cursor.clone();
        let mut items = Vec::new();
        for name in names.into_iter().take(500) {
            let base = name.rsplit(['/', '\\']).next().unwrap_or(&name).to_string();
            if !glob_match(&pattern, &base) {
                continue;
            }
            // mdtm échoue sur les répertoires → ignorés naturellement
            let Ok(modified) = ftp.mdtm(&name) else { continue };
            let stamp = modified.format("%Y-%m-%dT%H:%M:%S").to_string();
            if !cursor.is_empty() && stamp > cursor {
                items.push(json!({
                    "name": base, "path": format!("{dir}/{base}"), "modified": stamp
                }));
            }
            if stamp > max_seen {
                max_seen = stamp;
            }
        }
        let _ = ftp.quit();
        if max_seen.is_empty() {
            max_seen = "1970-01-01T00:00:00".to_string();
        }
        Ok((max_seen, items))
    })
    .await?
}

/// SFTP : curseur = mtime maximal (epoch secondes, comparaison numérique).
async fn sftp_poll(p: &Value, cursor: &str) -> anyhow::Result<(String, Vec<Value>)> {
    let dir = str_of(p, "path").unwrap_or(".").to_string();
    let pattern = str_of(p, "pattern").unwrap_or("*").to_string();
    let last: u64 = cursor.parse().unwrap_or(0);
    let baseline = cursor.is_empty();

    let session = sftp::session(p).await?;
    let entries = session
        .read_dir(&dir)
        .await
        .map_err(|e| anyhow::anyhow!("listing SFTP {dir} : {e}"))?;

    let mut max_seen = last;
    let mut items = Vec::new();
    for entry in entries {
        let meta = entry.metadata();
        if meta.is_dir() {
            continue;
        }
        let name = entry.file_name();
        if !glob_match(&pattern, &name) {
            continue;
        }
        let mtime = u64::from(meta.mtime.unwrap_or(0));
        if !baseline && mtime > last {
            items.push(json!({
                "name": name, "path": format!("{dir}/{name}"), "modified_epoch": mtime
            }));
        }
        if mtime > max_seen {
            max_seen = mtime;
        }
    }
    Ok((max_seen.to_string(), items))
}

/// Google Drive : curseur = `modifiedTime` maximal (RFC3339 UTC renvoyé par
/// l'API, comparaison lexicographique valide à format constant).
async fn drive_poll(p: &Value, cursor: &str) -> anyhow::Result<(String, Vec<Value>)> {
    let token = required(p, "access_token")?;
    if cursor.is_empty() {
        let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string();
        return Ok((now, Vec::new()));
    }
    let mut q = format!("modifiedTime > '{cursor}' and trashed = false");
    if let Some(folder) = str_of(p, "folder_id") {
        q.push_str(&format!(" and '{folder}' in parents"));
    }
    let req = rest::client()?
        .get("https://www.googleapis.com/drive/v3/files")
        .bearer_auth(token)
        .query(&[
            ("q", q.as_str()),
            ("orderBy", "modifiedTime"),
            ("pageSize", "50"),
            ("fields", "files(id,name,mimeType,modifiedTime,size)"),
        ]);
    let resp = rest::send(req).await?;
    Ok(drive_parse(&resp, cursor))
}

fn drive_parse(resp: &Value, cursor: &str) -> (String, Vec<Value>) {
    let files = resp
        .get("files")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let max = files
        .iter()
        .filter_map(|f| f.get("modifiedTime").and_then(Value::as_str))
        .max()
        .unwrap_or(cursor)
        .to_string();
    (max, files)
}

// ---------------------------------------------------------------------------
// Courriels
// ---------------------------------------------------------------------------

/// IMAP : curseur = dernier UID vu (les UID croissent dans une boîte).
async fn imap_poll(p: &Value, cursor: &str) -> anyhow::Result<(String, Vec<Value>)> {
    let host = required(p, "host")?.to_string();
    let port = p.get("port").and_then(Value::as_u64).unwrap_or(993) as u16;
    let user = required(p, "user")?.to_string();
    let password = required(p, "password")?.to_string();
    let mailbox = str_of(p, "mailbox").unwrap_or("INBOX").to_string();
    let cursor = cursor.to_string();

    tokio::task::spawn_blocking(move || -> anyhow::Result<(String, Vec<Value>)> {
        let tls = native_tls::TlsConnector::builder()
            .build()
            .map_err(|e| anyhow::anyhow!("TLS : {e}"))?;
        let client = imap::connect((host.as_str(), port), host.as_str(), &tls)
            .map_err(|e| anyhow::anyhow!("connexion IMAP : {e}"))?;
        let mut session = client
            .login(&user, &password)
            .map_err(|(e, _)| anyhow::anyhow!("login IMAP : {e}"))?;
        let info = session
            .examine(&mailbox)
            .map_err(|e| anyhow::anyhow!("sélection {mailbox} : {e}"))?;

        // Premier poll : se placer après le dernier message existant.
        if cursor.is_empty() {
            let baseline = match info.uid_next {
                Some(next) => next.saturating_sub(1),
                None => session
                    .uid_search("ALL")
                    .map_err(|e| anyhow::anyhow!("recherche IMAP : {e}"))?
                    .into_iter()
                    .max()
                    .unwrap_or(0),
            };
            let _ = session.logout();
            return Ok((baseline.to_string(), Vec::new()));
        }

        let last: u32 = cursor
            .parse()
            .map_err(|_| anyhow::anyhow!("curseur IMAP invalide : {cursor}"))?;
        // ⚠️ « UID n:* » renvoie TOUJOURS au moins le dernier message, même si
        // son UID < n → re-filtrer strictement.
        let uids = session
            .uid_search(format!("UID {}:*", last.saturating_add(1)))
            .map_err(|e| anyhow::anyhow!("recherche IMAP : {e}"))?;
        let mut new: Vec<u32> = uids.into_iter().filter(|u| *u > last).collect();
        new.sort_unstable();
        new.truncate(50);
        if new.is_empty() {
            let _ = session.logout();
            return Ok((last.to_string(), Vec::new()));
        }

        let set = new
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let messages = session
            .uid_fetch(&set, "ENVELOPE")
            .map_err(|e| anyhow::anyhow!("fetch IMAP : {e}"))?;

        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        let mut items = Vec::new();
        for message in messages.iter() {
            let env = message.envelope();
            let subject = env.and_then(|e| e.subject).map(text).unwrap_or_default();
            let date = env.and_then(|e| e.date).map(text).unwrap_or_default();
            let from = env
                .and_then(|e| e.from.as_ref())
                .and_then(|list| list.first())
                .map(|addr| {
                    let mbox = addr.mailbox.map(text).unwrap_or_default();
                    let host = addr.host.map(text).unwrap_or_default();
                    if host.is_empty() {
                        mbox
                    } else {
                        format!("{mbox}@{host}")
                    }
                })
                .unwrap_or_default();
            items.push(json!({
                "uid": message.uid.unwrap_or(0),
                "from": from, "subject": subject, "date": date,
            }));
        }
        let max = new.last().copied().unwrap_or(last);
        let _ = session.logout();
        Ok((max.to_string(), items))
    })
    .await?
}

/// Gmail : curseur = `internalDate` maximal (millisecondes epoch). La requête
/// `after:` est à la seconde → re-filtrage exact sur internalDate.
async fn gmail_poll(p: &Value, cursor: &str) -> anyhow::Result<(String, Vec<Value>)> {
    let token = required(p, "access_token")?;
    if cursor.is_empty() {
        return Ok((chrono::Utc::now().timestamp_millis().to_string(), Vec::new()));
    }
    let last_ms: i64 = cursor
        .parse()
        .map_err(|_| anyhow::anyhow!("curseur Gmail invalide : {cursor}"))?;
    let query = format!("after:{}", last_ms / 1000);
    let req = rest::client()?
        .get("https://gmail.googleapis.com/gmail/v1/users/me/messages")
        .bearer_auth(token)
        .query(&[("q", query.as_str()), ("maxResults", "25")]);
    let resp = rest::send(req).await?;
    let ids: Vec<String> = resp
        .get("messages")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|m| m.get("id").and_then(Value::as_str))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();

    let mut max_ms = last_ms;
    let mut items = Vec::new();
    for id in ids.iter().take(10) {
        let req = rest::client()?
            .get(format!(
                "https://gmail.googleapis.com/gmail/v1/users/me/messages/{id}"
            ))
            .bearer_auth(token)
            .query(&[
                ("format", "metadata"),
                ("metadataHeaders", "From"),
                ("metadataHeaders", "Subject"),
                ("metadataHeaders", "Date"),
            ]);
        let detail = rest::send(req).await?;
        let internal_ms: i64 = detail
            .get("internalDate")
            .and_then(Value::as_str)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if internal_ms <= last_ms {
            continue;
        }
        let header = |name: &str| -> String {
            detail
                .pointer("/payload/headers")
                .and_then(Value::as_array)
                .and_then(|list| {
                    list.iter().find(|h| {
                        h.get("name").and_then(Value::as_str) == Some(name)
                    })
                })
                .and_then(|h| h.get("value").and_then(Value::as_str))
                .unwrap_or_default()
                .to_string()
        };
        items.push(json!({
            "id": id, "from": header("From"), "subject": header("Subject"),
            "date": header("Date"), "snippet": detail.get("snippet").cloned().unwrap_or(json!("")),
        }));
        max_ms = max_ms.max(internal_ms);
    }
    Ok((max_ms.to_string(), items))
}

// ---------------------------------------------------------------------------
// Messages
// ---------------------------------------------------------------------------

/// Telegram : curseur = dernier `update_id` (getUpdates + offset).
async fn telegram_poll(p: &Value, cursor: &str) -> anyhow::Result<(String, Vec<Value>)> {
    let token = required(p, "token")?;
    let mut req = rest::client()?
        .get(format!("https://api.telegram.org/bot{token}/getUpdates"))
        .query(&[("timeout", "0"), ("limit", "100")]);
    if let Ok(last) = cursor.parse::<i64>() {
        req = req.query(&[("offset", (last + 1).to_string())]);
    }
    let resp = rest::send(req).await?;
    let (max, items) = telegram_parse(&resp, cursor.parse().unwrap_or(0));
    // Premier poll : positionne le curseur, sans émettre.
    if cursor.is_empty() {
        return Ok((max.to_string(), Vec::new()));
    }
    Ok((max.to_string(), items))
}

fn telegram_parse(resp: &Value, last: i64) -> (i64, Vec<Value>) {
    let updates = resp
        .get("result")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut max = last;
    let mut items = Vec::new();
    for update in &updates {
        let id = update
            .get("update_id")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        max = max.max(id);
        let Some(message) = update.get("message") else { continue };
        items.push(json!({
            "update_id": id,
            "chat_id": message.pointer("/chat/id").cloned().unwrap_or(Value::Null),
            "chat": message.pointer("/chat/title")
                .or_else(|| message.pointer("/chat/username"))
                .cloned().unwrap_or(Value::Null),
            "from": message.pointer("/from/username").cloned().unwrap_or(Value::Null),
            "text": message.get("text").cloned().unwrap_or(Value::Null),
            "date": message.get("date").cloned().unwrap_or(Value::Null),
        }));
    }
    (max, items)
}

/// Discord : curseur = dernier id de message (snowflake, croissant).
async fn discord_poll(p: &Value, cursor: &str) -> anyhow::Result<(String, Vec<Value>)> {
    let token = required(p, "token")?;
    let channel = required(p, "channel_id")?;
    let base = format!("https://discord.com/api/v10/channels/{channel}/messages");
    let auth = format!("Bot {token}");

    if cursor.is_empty() {
        let req = rest::client()?
            .get(&base)
            .header("Authorization", &auth)
            .query(&[("limit", "1")]);
        let resp = rest::send(req).await?;
        let latest = resp
            .as_array()
            .and_then(|list| list.first())
            .and_then(|m| m.get("id").and_then(Value::as_str))
            .unwrap_or("0")
            .to_string();
        return Ok((latest, Vec::new()));
    }

    let req = rest::client()?
        .get(&base)
        .header("Authorization", &auth)
        .query(&[("after", cursor), ("limit", "50")]);
    let resp = rest::send(req).await?;
    Ok(discord_parse(&resp, cursor))
}

fn discord_parse(resp: &Value, cursor: &str) -> (String, Vec<Value>) {
    let mut messages = resp.as_array().cloned().unwrap_or_default();
    // L'API renvoie du plus récent au plus ancien → ordre chronologique.
    messages.reverse();
    let mut max: u64 = cursor.parse().unwrap_or(0);
    let items: Vec<Value> = messages
        .iter()
        .map(|m| {
            if let Some(id) = m.get("id").and_then(Value::as_str).and_then(|s| s.parse().ok()) {
                max = max.max(id);
            }
            json!({
                "id": m.get("id").cloned().unwrap_or(Value::Null),
                "author": m.pointer("/author/username").cloned().unwrap_or(Value::Null),
                "content": m.get("content").cloned().unwrap_or(Value::Null),
                "timestamp": m.get("timestamp").cloned().unwrap_or(Value::Null),
            })
        })
        .collect();
    (max.to_string(), items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_patterns() {
        assert!(glob_match("*.csv", "ventes.csv"));
        assert!(!glob_match("*.csv", "ventes.json"));
        assert!(glob_match("*", "nimporte.quoi"));
        assert!(glob_match("exact.txt", "exact.txt"));
        assert!(!glob_match("exact.txt", "autre.txt"));
    }

    #[test]
    fn telegram_parsing() {
        let resp = json!({ "ok": true, "result": [
            { "update_id": 10, "message": { "chat": { "id": 5, "title": "Equipe" },
              "from": { "username": "ada" }, "text": "bonjour", "date": 1 } },
            { "update_id": 11, "edited_message": {} },
            { "update_id": 12, "message": { "chat": { "id": 5, "username": "ada" },
              "text": "re", "date": 2 } }
        ]});
        let (max, items) = telegram_parse(&resp, 9);
        assert_eq!(max, 12);
        assert_eq!(items.len(), 2, "seuls les updates avec message");
        assert_eq!(items[0]["text"], "bonjour");
        assert_eq!(items[1]["chat"], "ada");
    }

    #[test]
    fn discord_parsing_reverses_and_tracks_max() {
        let resp = json!([
            { "id": "300", "author": { "username": "tim" }, "content": "b", "timestamp": "t2" },
            { "id": "200", "author": { "username": "ada" }, "content": "a", "timestamp": "t1" }
        ]);
        let (max, items) = discord_parse(&resp, "100");
        assert_eq!(max, "300");
        assert_eq!(items[0]["content"], "a", "ordre chronologique");
        assert_eq!(items[1]["content"], "b");
    }

    #[test]
    fn drive_parsing_max_modified() {
        let resp = json!({ "files": [
            { "id": "a", "name": "x.csv", "modifiedTime": "2026-07-14T10:00:00.000Z" },
            { "id": "b", "name": "y.csv", "modifiedTime": "2026-07-14T11:00:00.000Z" }
        ]});
        let (cursor, items) = drive_parse(&resp, "2026-07-14T09:00:00.000Z");
        assert_eq!(cursor, "2026-07-14T11:00:00.000Z");
        assert_eq!(items.len(), 2);

        let (unchanged, empty) = drive_parse(&json!({ "files": [] }), "c0");
        assert_eq!(unchanged, "c0");
        assert!(empty.is_empty());
    }

    #[tokio::test]
    async fn unknown_source_fails_cleanly() {
        let err = poll("pigeon", &json!({}), "").await.unwrap_err();
        assert!(err.to_string().contains("source de trigger inconnue"), "{err}");
    }
}
