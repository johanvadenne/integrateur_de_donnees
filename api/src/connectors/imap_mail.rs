//! IMAP Source (FT-80) — poll UNSEEN → tabular from/subject/date/body.

use async_imap::Session;
use async_native_tls::TlsConnector;
use serde_json::Value;
use tokio::net::TcpStream;

use super::tabular_json::cfg_str;
use crate::egress;
use crate::error::AppError;

fn host_port(merged: &Value) -> Result<(String, u16), AppError> {
    let host = cfg_str(merged, "host")
        .ok_or_else(|| AppError::BadRequest("host IMAP requis".into()))?;
    let port = merged
        .get("port")
        .and_then(Value::as_u64)
        .unwrap_or(993)
        .clamp(1, 65535) as u16;
    egress::validate_outbound_host(&host, port)?;
    Ok((host, port))
}

async fn session(merged: &Value) -> Result<Session<async_native_tls::TlsStream<TcpStream>>, AppError> {
    let (host, port) = host_port(merged)?;
    let user = cfg_str(merged, "user")
        .or_else(|| cfg_str(merged, "username"))
        .ok_or_else(|| AppError::BadRequest("user IMAP requis".into()))?;
    let password = merged
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("");
    let tcp = TcpStream::connect((host.as_str(), port))
        .await
        .map_err(|e| AppError::BadRequest(format!("IMAP connect : {e}")))?;
    let tls = TlsConnector::new()
        .connect(&host, tcp)
        .await
        .map_err(|e| AppError::BadRequest(format!("IMAP TLS : {e}")))?;
    let client = async_imap::Client::new(tls);
    client
        .login(&user, password)
        .await
        .map_err(|(e, _)| AppError::BadRequest(format!("IMAP login : {e}")))
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let mut s = session(merged).await?;
    let _ = s
        .select("INBOX")
        .await
        .map_err(|e| AppError::BadRequest(format!("IMAP SELECT : {e}")))?;
    let _ = s.logout().await;
    Ok("IMAP OK".into())
}

pub async fn read_tabular(
    merged: &Value,
    limit: Option<u64>,
) -> Result<Vec<Vec<String>>, AppError> {
    let lim = limit.unwrap_or(20).min(100) as usize;
    let mailbox = cfg_str(merged, "mailbox").unwrap_or_else(|| "INBOX".into());
    let mut s = session(merged).await?;
    s.select(&mailbox)
        .await
        .map_err(|e| AppError::BadRequest(format!("IMAP SELECT : {e}")))?;

    let mut out = vec![vec![
        "from".into(),
        "subject".into(),
        "date".into(),
        "body".into(),
        "attachment".into(),
    ]];

    // Search UNSEEN (fallback ALL)
    let seqs = match s.search("UNSEEN").await {
        Ok(set) => set,
        Err(_) => s
            .search("ALL")
            .await
            .map_err(|e| AppError::BadRequest(format!("IMAP SEARCH : {e}")))?,
    };
    let mut ids: Vec<u32> = seqs.into_iter().collect();
    ids.sort_unstable();
    ids.reverse();
    ids.truncate(lim);

    for id in ids {
        let fetch = format!("{id}");
        let msgs = s
            .fetch(&fetch, "RFC822")
            .await
            .map_err(|e| AppError::BadRequest(format!("IMAP FETCH : {e}")))?;
        use futures_util::StreamExt;
        let mut stream = msgs;
        while let Some(msg) = stream.next().await {
            let msg = msg.map_err(|e| AppError::BadRequest(format!("IMAP msg : {e}")))?;
            let Some(body_bytes) = msg.body() else {
                continue;
            };
            let parsed = mailparse::parse_mail(body_bytes)
                .map_err(|e| AppError::BadRequest(format!("mailparse : {e}")))?;
            let headers = &parsed.headers;
            let get_h = |name: &str| {
                headers
                    .iter()
                    .find(|h| h.get_key().eq_ignore_ascii_case(name))
                    .map(|h| h.get_value())
                    .unwrap_or_default()
            };
            let from = get_h("From");
            let subject = get_h("Subject");
            let date = get_h("Date");
            let body = parsed.get_body().unwrap_or_default();
            let body = body.chars().take(4000).collect::<String>();
            let mut attachment = String::new();
            // First CSV-ish attachment name
            for part in &parsed.subparts {
                let ctype = part
                    .ctype
                    .params
                    .get("name")
                    .cloned()
                    .or_else(|| {
                        part.headers
                            .iter()
                            .find(|h| h.get_key().eq_ignore_ascii_case("Content-Disposition"))
                            .and_then(|h| {
                                let v = h.get_value();
                                v.split("filename=")
                                    .nth(1)
                                    .map(|s| s.trim_matches(|c| c == '"' || c == ';').to_string())
                            })
                    })
                    .unwrap_or_default();
                if ctype.to_ascii_lowercase().ends_with(".csv") {
                    attachment = ctype;
                    break;
                }
            }
            out.push(vec![from, subject, date, body, attachment]);
        }
    }
    let _ = s.logout().await;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_IMAP_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let merged = json!({
            "host": std::env::var("BORDERFLOW_IMAP_HOST").unwrap_or_default(),
            "user": std::env::var("BORDERFLOW_IMAP_USER").unwrap_or_default(),
            "password": std::env::var("BORDERFLOW_IMAP_PASSWORD").unwrap_or_default(),
        });
        test(&merged).await.expect("imap smoke");
    }
}
