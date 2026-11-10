//! Déclencheurs automatiques (T-074/T-076/T-077) : boucle de planification
//! CRON, surveillance de fichiers (polling) et LISTEN/NOTIFY PostgreSQL.
//!
//! Mono-instance en v1 (le déploiement distribué est en Phase 3) : le
//! planificateur tourne dans le process API, tick toutes les 15 secondes.

use std::collections::HashMap;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::executor;
use crate::AppState;

const TICK_SECONDS: u64 = 15;

/// Sources acceptées par les triggers connecteurs (connector_watch).
pub const WATCH_SOURCES: [&str; 7] = [
    "ftp",
    "sftp",
    "imap",
    "gmail",
    "google_drive",
    "telegram",
    "discord",
];

/// Calcule la prochaine échéance d'une expression cron (après `from`).
/// Accepte 5 champs (standard, `min h dom mon dow`) ou 6/7 (avec secondes/année).
pub fn next_cron_occurrence(
    expression: &str,
    from: DateTime<Utc>,
) -> Result<DateTime<Utc>, String> {
    let normalized = normalize_cron(expression);
    let schedule = cron::Schedule::from_str(&normalized)
        .map_err(|e| format!("expression cron invalide « {expression} » : {e}"))?;
    schedule
        .after(&from)
        .next()
        .ok_or_else(|| format!("expression cron sans échéance future : {expression}"))
}

/// La crate `cron` exige le champ secondes : on préfixe les expressions
/// 5 champs classiques par `0` (déclenchement à la seconde 0).
fn normalize_cron(expression: &str) -> String {
    let fields = expression.split_whitespace().count();
    if fields == 5 {
        format!("0 {expression}")
    } else {
        expression.to_string()
    }
}

/// Matching glob minimal pour les file watchers : `*` = n'importe quoi.
pub fn glob_match(pattern: &str, name: &str) -> bool {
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
                // le premier fragment doit ancrer le début
                if i == 0 && pos != 0 {
                    return false;
                }
                rest = &rest[pos + part.len()..];
            }
            None => return false,
        }
    }
    // le dernier fragment doit ancrer la fin
    parts
        .last()
        .is_none_or(|last| last.is_empty() || name.ends_with(last))
}

/// Boucle principale, lancée au démarrage de l'API (si BDD disponible).
pub async fn run(state: AppState) {
    let Some(pool) = state.db.clone() else { return };
    tracing::info!("planificateur de triggers démarré (tick {TICK_SECONDS}s)");

    tokio::spawn(db_listener(state.clone()));

    let mut tick = tokio::time::interval(std::time::Duration::from_secs(TICK_SECONDS));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        if let Err(e) = fire_due_schedules(&state, &pool).await {
            tracing::warn!("planificateur cron : {e}");
        }
        if let Err(e) = scan_file_watchers(&state, &pool).await {
            tracing::warn!("file watchers : {e}");
        }
        if let Err(e) = poll_connector_watchers(&state, &pool).await {
            tracing::warn!("triggers connecteurs : {e}");
        }
    }
}

/// T-074/T-079 : déclenche les planifications arrivées à échéance. Un `cron`
/// recalcule sa prochaine échéance ; un `once` (one-off) se désactive après
/// avoir tiré une seule fois.
async fn fire_due_schedules(state: &AppState, pool: &PgPool) -> anyhow::Result<()> {
    let due: Vec<(Uuid, Uuid, String, serde_json::Value)> = sqlx::query_as(
        "SELECT id, template_id, trigger_type, config FROM triggers
         WHERE trigger_type IN ('cron', 'once') AND enabled AND next_run_at <= now()",
    )
    .fetch_all(pool)
    .await?;

    for (trigger_id, template_id, trigger_type, config) in due {
        if trigger_type == "once" {
            // One-off : consommé, on le désactive (pas de prochaine échéance).
            sqlx::query(
                "UPDATE triggers SET enabled = false, next_run_at = NULL, last_fired_at = now()
                 WHERE id = $1",
            )
            .bind(trigger_id)
            .execute(pool)
            .await?;
        } else {
            let Some(expression) = config.get("expression").and_then(|v| v.as_str()) else {
                continue;
            };
            let next = match next_cron_occurrence(expression, Utc::now()) {
                Ok(n) => n,
                Err(e) => {
                    tracing::warn!("trigger {trigger_id} : {e} — désactivé");
                    sqlx::query("UPDATE triggers SET enabled = false WHERE id = $1")
                        .bind(trigger_id)
                        .execute(pool)
                        .await?;
                    continue;
                }
            };
            sqlx::query("UPDATE triggers SET next_run_at = $2, last_fired_at = now() WHERE id = $1")
                .bind(trigger_id)
                .bind(next)
                .execute(pool)
                .await?;
        }

        let kind: &str = if trigger_type == "once" { "once" } else { "cron" };
        match executor::start_execution(
            state,
            template_id,
            None,
            kind,
            "prod",
            executor::ExecOptions::default(),
        )
        .await
        {
            Ok(execution_id) => {
                tracing::info!("trigger {kind} {trigger_id} → exécution {execution_id}")
            }
            Err(e) => tracing::warn!("trigger {kind} {trigger_id} : démarrage impossible ({e})"),
        }
    }
    Ok(())
}

/// Triggers connecteurs : sonde les sources distantes (FTP/SFTP/Drive/IMAP/
/// Gmail/Telegram/Discord) via le moteur, avec curseur persisté. Chaque
/// trigger a son propre intervalle (config.poll_interval_s, défaut 60 s,
/// plancher 15 s) porté par next_run_at. Les nouveaux éléments déclenchent
/// UNE exécution avec la charge utile en variables (`trigger_payload` = JSON,
/// consommable via `input/inline` rows = "{{var.trigger_payload}}").
async fn poll_connector_watchers(state: &AppState, pool: &PgPool) -> anyhow::Result<()> {
    let due: Vec<(Uuid, Uuid, serde_json::Value, Option<String>, Uuid)> = sqlx::query_as(
        "SELECT tr.id, tr.template_id, tr.config, tr.poll_cursor, p.workspace_id
         FROM triggers tr
         JOIN templates t ON t.id = tr.template_id AND t.deleted_at IS NULL
         JOIN projects p ON p.id = t.project_id
         WHERE tr.trigger_type = 'connector_watch' AND tr.enabled
           AND (tr.next_run_at IS NULL OR tr.next_run_at <= now())",
    )
    .fetch_all(pool)
    .await?;

    for (trigger_id, template_id, config, cursor, ws_id) in due {
        // Replanifie d'abord : un échec de sonde ne doit pas boucler à chaud.
        let interval = config
            .get("poll_interval_s")
            .and_then(|v| v.as_u64())
            .unwrap_or(60)
            .clamp(15, 3600) as i64;
        sqlx::query("UPDATE triggers SET next_run_at = now() + ($2 || ' seconds')::interval WHERE id = $1")
            .bind(trigger_id)
            .bind(interval.to_string())
            .execute(pool)
            .await?;

        let source = config
            .get("source")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let Some(conn_id) = config
            .get("connection_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok())
        else {
            tracing::warn!("trigger connecteur {trigger_id} : connection_id invalide");
            continue;
        };

        let connection = match executor::load_connection(
            pool,
            state.config.encryption_key.as_deref(),
            ws_id,
            conn_id,
        )
        .await
        {
            Ok((_, cfg, credentials)) => {
                serde_json::json!({ "config": cfg, "credentials": credentials }).to_string()
            }
            Err(e) => {
                tracing::warn!("trigger connecteur {trigger_id} : connexion {conn_id} ({e})");
                continue;
            }
        };

        // Spawné depuis main. Tables: triggers. Instruction: « ok tu peux maintenant continuer ».
        let response = match crate::grpc::poll_trigger(
            &state.config.engine_grpc_url,
            state.config.engine_grpc_token.as_deref(),
            &source,
            connection,
            config.to_string(),
            cursor.unwrap_or_default(),
        )
        .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("trigger connecteur {trigger_id} : moteur injoignable ({e})");
                continue;
            }
        };
        if !response.ok {
            tracing::warn!("trigger connecteur {trigger_id} ({source}) : {}", response.message);
            continue;
        }

        sqlx::query("UPDATE triggers SET poll_cursor = $2 WHERE id = $1")
            .bind(trigger_id)
            .bind(&response.cursor)
            .execute(pool)
            .await?;

        let items: Vec<serde_json::Value> =
            serde_json::from_str(&response.items_json).unwrap_or_default();
        if items.is_empty() {
            continue;
        }
        sqlx::query("UPDATE triggers SET last_fired_at = now() WHERE id = $1")
            .bind(trigger_id)
            .execute(pool)
            .await?;

        let variables = HashMap::from([
            ("trigger_payload".to_string(), response.items_json.clone()),
            ("trigger_source".to_string(), source.clone()),
            ("trigger_count".to_string(), items.len().to_string()),
        ]);
        match executor::start_execution(
            state,
            template_id,
            None,
            "connector",
            "dev",
            executor::ExecOptions::with_variables(variables),
        )
        .await
        {
            Ok(execution_id) => tracing::info!(
                "trigger connecteur {trigger_id} ({source}) : {} élément(s) → exécution {execution_id}",
                items.len()
            ),
            Err(e) => tracing::warn!("trigger connecteur {trigger_id} : {e}"),
        }
    }
    Ok(())
}

/// T-076 : détecte les nouveaux fichiers correspondant au pattern.
async fn scan_file_watchers(state: &AppState, pool: &PgPool) -> anyhow::Result<()> {
    let watchers: Vec<(Uuid, Uuid, serde_json::Value, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT id, template_id, config, watermark FROM triggers
         WHERE trigger_type = 'file_watcher' AND enabled",
    )
    .fetch_all(pool)
    .await?;

    for (trigger_id, template_id, config, watermark) in watchers {
        let Some(rel_dir) = config.get("path").and_then(|v| v.as_str()) else {
            continue;
        };
        let pattern = config
            .get("pattern")
            .and_then(|v| v.as_str())
            .unwrap_or("*");
        let dir = std::path::Path::new(&state.config.data_dir).join(rel_dir);
        let watermark = watermark.unwrap_or_else(Utc::now);
        let mut max_seen = watermark;

        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => continue, // dossier pas encore créé
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let modified: DateTime<Utc> = meta
                .modified()
                .map(DateTime::<Utc>::from)
                .unwrap_or_else(|_| Utc::now());
            if modified <= watermark || !glob_match(pattern, &name) {
                continue;
            }
            if modified > max_seen {
                max_seen = modified;
            }
            let file_path = format!("{rel_dir}/{name}");
            let variables = HashMap::from([("file_path".to_string(), file_path.clone())]);
            match executor::start_execution(
                state,
                template_id,
                None,
                "file_watcher",
                "dev",
                executor::ExecOptions::with_variables(variables),
            )
            .await
            {
                Ok(execution_id) => tracing::info!(
                    "file watcher {trigger_id} : {file_path} → exécution {execution_id}"
                ),
                Err(e) => tracing::warn!("file watcher {trigger_id} : {e}"),
            }
        }

        if max_seen > watermark {
            sqlx::query("UPDATE triggers SET watermark = $2, last_fired_at = now() WHERE id = $1")
                .bind(trigger_id)
                .bind(max_seen)
                .execute(pool)
                .await?;
        }
    }
    Ok(())
}

/// T-077 : LISTEN/NOTIFY PostgreSQL. Réécoute les canaux configurés toutes
/// les 60 s (prise en compte des nouveaux triggers) ; le payload de la
/// notification est injecté comme variable `notify_payload`.
async fn db_listener(state: AppState) {
    let Some(pool) = state.db.clone() else { return };
    loop {
        let channels: Vec<(String,)> = match sqlx::query_as(
            "SELECT DISTINCT config->>'channel' FROM triggers
             WHERE trigger_type = 'db_listen' AND enabled
               AND config->>'channel' IS NOT NULL",
        )
        .fetch_all(&pool)
        .await
        {
            Ok(rows) => rows,
            Err(e) => {
                tracing::warn!("db_listen : lecture des canaux impossible ({e})");
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                continue;
            }
        };
        let channels: Vec<String> = channels
            .into_iter()
            .map(|(c,)| c)
            .filter(|c| valid_channel(c))
            .collect();
        if channels.is_empty() {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            continue;
        }

        let mut listener = match sqlx::postgres::PgListener::connect_with(&pool).await {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!("db_listen : connexion listener impossible ({e})");
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                continue;
            }
        };
        let refs: Vec<&str> = channels.iter().map(String::as_str).collect();
        if let Err(e) = listener.listen_all(refs).await {
            tracing::warn!("db_listen : LISTEN impossible ({e})");
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            continue;
        }
        tracing::info!("db_listen : à l'écoute de {channels:?}");

        // Écoute pendant 60 s puis rafraîchit la liste des canaux
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            match tokio::time::timeout(remaining, listener.recv()).await {
                Ok(Ok(notification)) => {
                    fire_db_triggers(
                        &state,
                        &pool,
                        notification.channel(),
                        notification.payload(),
                    )
                    .await;
                }
                Ok(Err(e)) => {
                    tracing::warn!("db_listen : {e}");
                    break;
                }
                Err(_) => break, // timeout : rafraîchir les canaux
            }
        }
    }
}

async fn fire_db_triggers(state: &AppState, pool: &PgPool, channel: &str, payload: &str) {
    let triggers: Vec<(Uuid, Uuid)> = match sqlx::query_as(
        "SELECT id, template_id FROM triggers
         WHERE trigger_type = 'db_listen' AND enabled AND config->>'channel' = $1",
    )
    .bind(channel)
    .fetch_all(pool)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::warn!("db_listen {channel} : {e}");
            return;
        }
    };
    for (trigger_id, template_id) in triggers {
        let variables = HashMap::from([("notify_payload".to_string(), payload.to_string())]);
        let _ = sqlx::query("UPDATE triggers SET last_fired_at = now() WHERE id = $1")
            .bind(trigger_id)
            .execute(pool)
            .await;
        match executor::start_execution(
            state,
            template_id,
            None,
            "db_listen",
            "dev",
            executor::ExecOptions::with_variables(variables),
        )
        .await
        {
            Ok(execution_id) => {
                tracing::info!("db_listen {channel} ({trigger_id}) → exécution {execution_id}")
            }
            Err(e) => tracing::warn!("db_listen {trigger_id} : {e}"),
        }
    }
}

pub fn valid_channel(channel: &str) -> bool {
    !channel.is_empty()
        && channel.len() <= 63
        && channel
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && channel
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cron_five_fields_normalized() {
        let from = Utc::now();
        let next = next_cron_occurrence("*/5 * * * *", from).unwrap();
        assert!(next > from);
        assert_eq!(next.timestamp() % 300, 0, "aligné sur 5 minutes");
    }

    #[test]
    fn cron_six_fields_supported() {
        assert!(next_cron_occurrence("0 0 */6 * * *", Utc::now()).is_ok());
    }

    #[test]
    fn cron_invalid_rejected() {
        assert!(next_cron_occurrence("pas du cron", Utc::now()).is_err());
        assert!(next_cron_occurrence("* * *", Utc::now()).is_err());
    }

    #[test]
    fn glob_patterns() {
        assert!(glob_match("*.csv", "ventes.csv"));
        assert!(!glob_match("*.csv", "ventes.json"));
        assert!(glob_match("import_*", "import_2026.xlsx"));
        assert!(!glob_match("import_*", "export_2026.xlsx"));
        assert!(glob_match("*", "nimporte.quoi"));
        assert!(glob_match("a*b*c", "aXXbYYc"));
        assert!(!glob_match("a*b*c", "aXXbYY"));
        assert!(glob_match("exact.txt", "exact.txt"));
        assert!(!glob_match("exact.txt", "autre.txt"));
    }

    #[test]
    fn channel_validation() {
        assert!(valid_channel("pipeline_events"));
        assert!(!valid_channel(""));
        assert!(!valid_channel("Maj"));
        assert!(!valid_channel("a;drop"));
    }
}
