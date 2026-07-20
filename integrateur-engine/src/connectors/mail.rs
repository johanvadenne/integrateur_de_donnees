//! Connecteur IMAP (lot 3D) : lecture des derniers courriels d'une boîte.
//! La crate `imap` est synchrone (+ native-tls = schannel sur Windows, pas de
//! lib C) → exécutée dans un `spawn_blocking`. Config (fusionnée) :
//! `{ "host", "port", "user", "password", "mailbox", "limit" }`.

use std::collections::HashMap;

use serde_json::{json, Value};

use super::{resolve_connection, single};
use crate::nodes::{Batch, Outputs};

fn require(p: &Value, key: &str) -> anyhow::Result<String> {
    p.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .ok_or_else(|| anyhow::anyhow!("connector/imap : config.{key} requis"))
}

pub async fn imap(
    config: &Value,
    _rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let p = resolve_connection(config, connections)?;
    let host = require(&p, "host")?;
    let port = p.get("port").and_then(Value::as_u64).unwrap_or(993) as u16;
    let user = require(&p, "user")?;
    let password = require(&p, "password")?;
    let mailbox = p
        .get("mailbox")
        .and_then(Value::as_str)
        .unwrap_or("INBOX")
        .to_string();
    let limit = p.get("limit").and_then(Value::as_u64).unwrap_or(20).max(1) as u32;

    let out = tokio::task::spawn_blocking(move || -> anyhow::Result<Batch> {
        let tls = native_tls::TlsConnector::builder()
            .build()
            .map_err(|e| anyhow::anyhow!("TLS : {e}"))?;
        let client = imap::connect((host.as_str(), port), host.as_str(), &tls)
            .map_err(|e| anyhow::anyhow!("connexion IMAP : {e}"))?;
        let mut session = client
            .login(&user, &password)
            .map_err(|(e, _)| anyhow::anyhow!("login IMAP : {e}"))?;

        let info = session
            .select(&mailbox)
            .map_err(|e| anyhow::anyhow!("sélection {mailbox} : {e}"))?;
        let total = info.exists;
        if total == 0 {
            let _ = session.logout();
            return Ok(Vec::new());
        }
        let start = total.saturating_sub(limit.saturating_sub(1)).max(1);
        let messages = session
            .fetch(format!("{start}:{total}"), "(ENVELOPE BODY.PEEK[TEXT])")
            .map_err(|e| anyhow::anyhow!("fetch IMAP : {e}"))?;

        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        let mut out = Vec::new();
        for message in messages.iter() {
            let env = message.envelope();
            let subject = env.and_then(|e| e.subject).map(text).unwrap_or_default();
            let date = env.and_then(|e| e.date).map(text).unwrap_or_default();
            let from = env
                .and_then(|e| e.from.as_ref())
                .and_then(|list| list.first())
                .map(|addr| {
                    let mailbox = addr.mailbox.map(text).unwrap_or_default();
                    let host = addr.host.map(text).unwrap_or_default();
                    if host.is_empty() {
                        mailbox
                    } else {
                        format!("{mailbox}@{host}")
                    }
                })
                .unwrap_or_default();
            let body = message.text().map(text).unwrap_or_default();
            out.push(json!({ "from": from, "subject": subject, "date": date, "body": body }));
        }
        let _ = session.logout();
        Ok(out)
    })
    .await??;

    Ok(single(out))
}
