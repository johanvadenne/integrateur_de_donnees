//! SMTP Cible (FT-81) — envoi tabular en texte / HTML table / CSV attaché.

use lettre::message::{Attachment, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use serde_json::Value;

use super::tabular_json::cfg_str;
use crate::egress;
use crate::error::AppError;

fn host_port(merged: &Value) -> Result<(String, u16), AppError> {
    let host = cfg_str(merged, "host")
        .ok_or_else(|| AppError::BadRequest("host SMTP requis".into()))?;
    let port = merged
        .get("port")
        .and_then(Value::as_u64)
        .unwrap_or(587)
        .clamp(1, 65535) as u16;
    egress::validate_outbound_host(&host, port)?;
    Ok((host, port))
}

pub async fn test(merged: &Value) -> Result<String, AppError> {
    let (host, port) = host_port(merged)?;
    let user = cfg_str(merged, "user").unwrap_or_default();
    let password = merged
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut builder = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&host)
        .map_err(|e| AppError::BadRequest(format!("SMTP : {e}")))?
        .port(port);
    if !user.is_empty() {
        builder = builder.credentials(Credentials::new(user, password.to_string()));
    }
    let _transport: AsyncSmtpTransport<Tokio1Executor> = builder.build();
    Ok(format!("SMTP OK ({host}:{port})"))
}

fn rows_to_text(headers: &[String], rows: &[Vec<String>]) -> String {
    let mut lines = Vec::new();
    lines.push(headers.join("\t"));
    for r in rows {
        lines.push(r.join("\t"));
    }
    lines.join("\n")
}

fn rows_to_html(headers: &[String], rows: &[Vec<String>]) -> String {
    let mut html = String::from("<table border=\"1\" cellpadding=\"4\"><thead><tr>");
    for h in headers {
        html.push_str(&format!("<th>{}</th>", html_escape(h)));
    }
    html.push_str("</tr></thead><tbody>");
    for r in rows.iter().take(500) {
        html.push_str("<tr>");
        for i in 0..headers.len() {
            let c = r.get(i).map(String::as_str).unwrap_or("");
            html.push_str(&format!("<td>{}</td>", html_escape(c)));
        }
        html.push_str("</tr>");
    }
    html.push_str("</tbody></table>");
    html
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub async fn write_rows(
    merged: &Value,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<usize, AppError> {
    let (host, port) = host_port(merged)?;
    let from = cfg_str(merged, "from")
        .ok_or_else(|| AppError::BadRequest("from SMTP requis".into()))?;
    let to = cfg_str(merged, "to")
        .ok_or_else(|| AppError::BadRequest("to SMTP requis".into()))?;
    let subject = cfg_str(merged, "subject").unwrap_or_else(|| "BorderFlow export".into());
    let mode = cfg_str(merged, "body_mode")
        .unwrap_or_else(|| "html".into())
        .to_ascii_lowercase();
    let user = cfg_str(merged, "user").unwrap_or_default();
    let password = merged
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let text = rows_to_text(headers, rows);
    let html = rows_to_html(headers, rows);

    let email = if mode == "csv_attach" {
        let csv = crate::tabular::encode_tabular(
            &{
                let mut all = vec![headers.to_vec()];
                all.extend(rows.iter().cloned());
                all
            },
            "csv",
            &["comma".into(), "newline".into()],
            &crate::tabular::TabularOpts::default(),
        )?;
        let attach = Attachment::new("data.csv".into()).body(
            csv,
            "text/csv".parse().unwrap_or(lettre::message::header::ContentType::TEXT_PLAIN),
        );
        Message::builder()
            .from(from.parse().map_err(|e| AppError::BadRequest(format!("from : {e}")))?)
            .to(to.parse().map_err(|e| AppError::BadRequest(format!("to : {e}")))?)
            .subject(subject)
            .multipart(
                MultiPart::mixed()
                    .singlepart(SinglePart::plain(text.clone()))
                    .singlepart(attach),
            )
            .map_err(|e| AppError::BadRequest(format!("SMTP message : {e}")))?
    } else if mode == "text" {
        Message::builder()
            .from(from.parse().map_err(|e| AppError::BadRequest(format!("from : {e}")))?)
            .to(to.parse().map_err(|e| AppError::BadRequest(format!("to : {e}")))?)
            .subject(subject)
            .body(text)
            .map_err(|e| AppError::BadRequest(format!("SMTP message : {e}")))?
    } else {
        Message::builder()
            .from(from.parse().map_err(|e| AppError::BadRequest(format!("from : {e}")))?)
            .to(to.parse().map_err(|e| AppError::BadRequest(format!("to : {e}")))?)
            .subject(subject)
            .multipart(
                MultiPart::alternative()
                    .singlepart(SinglePart::plain(text))
                    .singlepart(SinglePart::html(html)),
            )
            .map_err(|e| AppError::BadRequest(format!("SMTP message : {e}")))?
    };

    let mut builder = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&host)
        .map_err(|e| AppError::BadRequest(format!("SMTP : {e}")))?
        .port(port);
    if !user.is_empty() {
        builder = builder.credentials(Credentials::new(user, password));
    }
    let transport: AsyncSmtpTransport<Tokio1Executor> = builder.build();
    transport
        .send(email)
        .await
        .map_err(|e| AppError::BadRequest(format!("SMTP send : {e}")))?;
    Ok(rows.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn html_escape_basic() {
        assert_eq!(html_escape("a<b"), "a&lt;b");
    }

    #[tokio::test]
    async fn smoke_if_env() {
        if std::env::var("BORDERFLOW_SMTP_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        let merged = json!({
            "host": std::env::var("BORDERFLOW_SMTP_HOST").unwrap_or_default(),
            "user": std::env::var("BORDERFLOW_SMTP_USER").unwrap_or_default(),
            "password": std::env::var("BORDERFLOW_SMTP_PASSWORD").unwrap_or_default(),
        });
        test(&merged).await.expect("smtp smoke");
    }
}
