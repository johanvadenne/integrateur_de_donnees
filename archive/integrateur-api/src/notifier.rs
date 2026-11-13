//! Dispatch des notifications (T-104/T-105/T-106), appelé en fin d'exécution.
//!
//! Best-effort : chaque canal est indépendant, les échecs sont tracés sans
//! bloquer les autres. Les canaux Slack/Discord/SMS sont post-MVP (T-125+).

use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha256;
use sqlx::PgPool;
use uuid::Uuid;

use crate::AppState;

/// Point d'entrée, lancé en tâche de fond après la fin d'une exécution.
pub async fn dispatch(state: AppState, execution_id: Uuid, status: &str) {
    let Some(pool) = state.db.clone() else { return };
    let event = match status {
        "success" => "execution.success",
        "error" => "execution.failure",
        _ => return, // cancelled : pas de notification en v1
    };

    // Contexte : template, workspace, erreur éventuelle
    type ExecutionContext = (Uuid, String, Uuid, Option<String>, Option<i64>);
    let context: Option<ExecutionContext> = sqlx::query_as(
        "SELECT t.id, t.name, p.workspace_id, e.error_message, e.duration_ms
         FROM executions e
         JOIN templates t ON t.id = e.template_id
         JOIN projects p ON p.id = t.project_id
         WHERE e.id = $1",
    )
    .bind(execution_id)
    .fetch_optional(&pool)
    .await
    .ok()
    .flatten();
    let Some((template_id, template_name, ws_id, error_message, duration_ms)) = context else {
        return;
    };

    let configs: Vec<(Uuid, Value, Value)> = sqlx::query_as(
        "SELECT id, channels, config FROM notifications_config
         WHERE template_id = $1 AND enabled AND event_type = $2",
    )
    .bind(template_id)
    .bind(event)
    .fetch_all(&pool)
    .await
    .unwrap_or_default();
    if configs.is_empty() {
        return;
    }

    let (title, message) = if event == "execution.success" {
        (
            format!("✓ {template_name}"),
            format!(
                "Exécution réussie en {} ms.",
                duration_ms.unwrap_or_default()
            ),
        )
    } else {
        (
            format!("✗ {template_name}"),
            format!(
                "Exécution en échec : {}",
                error_message.as_deref().unwrap_or("erreur inconnue")
            ),
        )
    };
    let payload = json!({
        "event": event,
        "execution_id": execution_id,
        "template_id": template_id,
        "template_name": template_name,
        "status": status,
        "duration_ms": duration_ms,
        "error_message": error_message,
    });

    for (config_id, channels, config) in configs {
        let channel_list: Vec<String> = serde_json::from_value(channels).unwrap_or_default();
        for channel in channel_list {
            let result = match channel.as_str() {
                "in_app" => in_app(&pool, ws_id, event, &title, &message, template_id).await,
                "email" => email(&state, &config, &title, &message).await,
                "webhook" => webhook(&config, &payload).await,
                other => Err(format!("canal inconnu : {other}")),
            };
            if let Err(e) = result {
                tracing::warn!("notification {config_id} canal {channel} : {e}");
            }
        }
    }
}

/// T-104 : une entrée d'inbox pour chaque membre du workspace.
async fn in_app(
    pool: &PgPool,
    ws_id: Uuid,
    kind: &str,
    title: &str,
    message: &str,
    template_id: Uuid,
) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO notifications_inbox (user_id, kind, title, message, link)
         SELECT user_id, $2, $3, $4, $5 FROM user_workspaces WHERE workspace_id = $1",
    )
    .bind(ws_id)
    .bind(kind)
    .bind(title)
    .bind(message)
    .bind(format!("/templates/{template_id}"))
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// T-105 : email via le SMTP configuré au niveau instance
/// (settings_instance : smtp_host, smtp_port, smtp_user, smtp_password, smtp_from).
async fn email(state: &AppState, config: &Value, title: &str, message: &str) -> Result<(), String> {
    let recipients: Vec<String> = config
        .pointer("/email/to")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    if recipients.is_empty() {
        return Err("email : aucun destinataire (config.email.to)".into());
    }
    send_mail(state, &recipients, title, message).await
}

/// Envoi SMTP brut, partagé par les notifications et les emails transactionnels
/// (réinitialisation de mot de passe). Erreur si le SMTP n'est pas configuré.
pub async fn send_mail(
    state: &AppState,
    recipients: &[String],
    title: &str,
    message: &str,
) -> Result<(), String> {
    use lettre::message::header::ContentType;
    use lettre::transport::smtp::authentication::Credentials;
    use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

    let pool = state.db.as_ref().ok_or("pas de base")?;
    let rows: Vec<(String, Value)> = sqlx::query_as(
        "SELECT key, value FROM settings_instance
         WHERE key IN ('smtp_host', 'smtp_port', 'smtp_user', 'smtp_password', 'smtp_from')",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    let setting = |key: &str| -> Option<String> {
        rows.iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| v.as_str().map(String::from))
    };

    let host = setting("smtp_host").ok_or("SMTP non configuré (settings d'instance)")?;
    let port: u16 = setting("smtp_port")
        .and_then(|p| p.parse().ok())
        .unwrap_or(587);
    let from = setting("smtp_from").unwrap_or_else(|| "integrateur@localhost".into());

    let mut builder =
        AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&host).map_err(|e| e.to_string())?;
    builder = builder.port(port);
    if let (Some(user), Some(password)) = (setting("smtp_user"), setting("smtp_password")) {
        builder = builder.credentials(Credentials::new(user, password));
    }
    let transport = builder.build();

    for to in recipients {
        let email = Message::builder()
            .from(from.parse().map_err(|_| "smtp_from invalide")?)
            .to(to
                .parse()
                .map_err(|_| format!("destinataire invalide : {to}"))?)
            .subject(title)
            .header(ContentType::TEXT_PLAIN)
            .body(message.to_string())
            .map_err(|e| e.to_string())?;
        transport.send(email).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// T-106 : POST signé HMAC-SHA256, 3 tentatives avec backoff.
async fn webhook(config: &Value, payload: &Value) -> Result<(), String> {
    let url = config
        .pointer("/webhook/url")
        .and_then(Value::as_str)
        .ok_or("webhook : config.webhook.url requise")?;
    crate::ssrf::validate_outbound_url(url).map_err(|e| e.to_string())?;
    let body = payload.to_string();

    let mut request = reqwest::Client::new()
        .post(url)
        .header("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(15));
    if let Some(secret) = config.pointer("/webhook/secret").and_then(Value::as_str) {
        request = request.header("X-Integrateur-Signature", sign(secret, &body));
    }
    let request = request.body(body);

    let mut last_error = String::new();
    for attempt in 0..3u32 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_secs(2u64.pow(attempt))).await;
        }
        match request
            .try_clone()
            .ok_or("requête non clonable")?
            .send()
            .await
        {
            Ok(response) if response.status().is_success() => return Ok(()),
            Ok(response) => last_error = format!("HTTP {}", response.status()),
            Err(e) => last_error = e.to_string(),
        }
    }
    Err(format!("après 3 tentatives : {last_error}"))
}

/// Signature `sha256=<hex>` du corps (vérifiable par le destinataire).
pub fn sign(secret: &str, body: &str) -> String {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepte toute taille");
    mac.update(body.as_bytes());
    let digest = mac.finalize().into_bytes();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("sha256={hex}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_is_stable_and_prefixed() {
        let s1 = sign("secret", r#"{"a":1}"#);
        let s2 = sign("secret", r#"{"a":1}"#);
        assert_eq!(s1, s2);
        assert!(s1.starts_with("sha256="));
        assert_eq!(s1.len(), 7 + 64);
        assert_ne!(sign("autre", r#"{"a":1}"#), s1, "dépend du secret");
        assert_ne!(sign("secret", r#"{"a":2}"#), s1, "dépend du corps");
    }
}
