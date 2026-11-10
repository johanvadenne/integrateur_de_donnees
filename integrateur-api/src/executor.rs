//! Exécution asynchrone d'un pipeline (T-042) : appel gRPC au moteur,
//! consommation du flux d'événements, logs JSONL sur disque (T-097),
//! mise à jour des métriques en base.

use std::collections::HashMap;
use std::io::Write;

use serde_json::json;
use uuid::Uuid;

use crate::grpc::proto;
use crate::AppState;

/// Consomme le flux du moteur jusqu'à la fin de l'exécution.
/// À lancer dans un `tokio::spawn` : ne retourne jamais d'erreur, tout
/// échec est enregistré sur la ligne d'exécution.
pub async fn launch(state: AppState, execution_id: Uuid, request: proto::ExecuteRequest) {
    let Some(pool) = state.db.clone() else { return };

    let log_dir = std::path::Path::new(&state.config.data_dir).join("logs");
    let log_path = log_dir.join(format!("{execution_id}.jsonl"));
    if let Err(e) = std::fs::create_dir_all(&log_dir) {
        tracing::error!("création du dossier de logs : {e}");
    }

    let _ = sqlx::query(
        "UPDATE executions SET status = 'running', started_at = now(), log_file_path = $2
         WHERE id = $1",
    )
    .bind(execution_id)
    .bind(log_path.to_string_lossy().as_ref())
    .execute(&pool)
    .await;

    let mut stream =
        // Callers: launch/start_execution. Tables: executions. Instruction: « ok tu peux maintenant continuer ».
        match crate::grpc::execute_pipeline(
            &state.config.engine_grpc_url,
            state.config.engine_grpc_token.as_deref(),
            request,
        )
        .await
        {
            Ok(s) => s,
            Err(e) => {
                finalize(&pool, execution_id, "error", Some(&e.to_string()), None).await;
                return;
            }
        };

    let mut log_file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .ok();

    let mut outcome: Option<(String, Option<String>, Option<Stats>)> = None;
    loop {
        match stream.message().await {
            Ok(Some(event)) => {
                if let Some(line) = event_to_json(&event) {
                    if let Some(f) = log_file.as_mut() {
                        let _ = writeln!(f, "{line}");
                    }
                }
                match event.event {
                    Some(proto::execution_event::Event::Completed(c)) => {
                        outcome = Some((
                            "success".into(),
                            None,
                            Some(Stats {
                                duration_ms: c.duration_ms as i64,
                                rows: c.rows_processed as i64,
                                bytes: c.bytes_processed as i64,
                            }),
                        ));
                    }
                    Some(proto::execution_event::Event::Failed(f)) => {
                        let status = if f.error_message.contains("annulée") {
                            "cancelled"
                        } else {
                            "error"
                        };
                        outcome = Some((status.into(), Some(f.error_message), None));
                    }
                    // Métadonnées de checkpoint (T-072) — l'état vit dans DATA_DIR
                    Some(proto::execution_event::Event::Checkpoint(ref c)) => {
                        let result = sqlx::query(
                            "INSERT INTO checkpoints (execution_id, checkpoint_ref, node_id)
                             VALUES ($1, $2, $3)",
                        )
                        .bind(execution_id)
                        .bind(&c.checkpoint_id)
                        .bind(&c.node_id)
                        .execute(&pool)
                        .await;
                        if let Err(e) = result {
                            tracing::warn!("checkpoint non tracé en base : {e}");
                        }
                    }
                    _ => {}
                }
            }
            Ok(None) => break,
            Err(e) => {
                outcome = Some((
                    "error".into(),
                    Some(format!("flux moteur interrompu : {e}")),
                    None,
                ));
                break;
            }
        }
    }

    let (status, error, stats) = outcome.unwrap_or_else(|| {
        (
            "error".into(),
            Some("flux terminé sans verdict".into()),
            None,
        )
    });
    finalize(&pool, execution_id, &status, error.as_deref(), stats).await;

    // Notifications configurées sur ce template (T-104/T-105/T-106)
    crate::notifier::dispatch(state, execution_id, &status).await;
}

struct Stats {
    duration_ms: i64,
    rows: i64,
    bytes: i64,
}

async fn finalize(
    pool: &sqlx::PgPool,
    execution_id: Uuid,
    status: &str,
    error: Option<&str>,
    stats: Option<Stats>,
) {
    let (duration, rows, bytes) = match stats {
        Some(s) => (Some(s.duration_ms), Some(s.rows), Some(s.bytes)),
        None => (None, None, None),
    };
    let result = sqlx::query(
        "UPDATE executions SET
            status = $2, error_message = $3, finished_at = now(),
            duration_ms = COALESCE($4, duration_ms),
            rows_processed = COALESCE($5, rows_processed),
            bytes_processed = COALESCE($6, bytes_processed)
         WHERE id = $1 AND status IN ('queued', 'running')",
    )
    .bind(execution_id)
    .bind(status)
    .bind(error)
    .bind(duration)
    .bind(rows)
    .bind(bytes)
    .execute(pool)
    .await;
    if let Err(e) = result {
        tracing::error!("finalisation de l'exécution {execution_id} : {e}");
    }
}

/// Ligne JSONL structurée par événement (consommée par la console de logs
/// du frontend et les collecteurs externes, spec §24.2).
pub(crate) fn event_to_json(event: &proto::ExecutionEvent) -> Option<String> {
    let payload = match &event.event {
        Some(proto::execution_event::Event::NodeStarted(e)) => {
            json!({ "type": "node_started", "node_id": e.node_id })
        }
        Some(proto::execution_event::Event::NodeCompleted(e)) => json!({
            "type": "node_completed", "node_id": e.node_id,
            "duration_ms": e.duration_ms, "rows_out": e.rows_out, "bytes_out": e.bytes_out
        }),
        Some(proto::execution_event::Event::NodeFailed(e)) => json!({
            "type": "node_failed", "node_id": e.node_id,
            "error": e.error_message, "pipeline_stopped": e.pipeline_stopped
        }),
        Some(proto::execution_event::Event::LogEntry(e)) => json!({
            "type": "log", "node_id": e.node_id,
            "level": e.level, "message": e.message
        }),
        Some(proto::execution_event::Event::Completed(e)) => json!({
            "type": "pipeline_completed", "duration_ms": e.duration_ms,
            "rows_processed": e.rows_processed, "bytes_processed": e.bytes_processed
        }),
        Some(proto::execution_event::Event::Failed(e)) => json!({
            "type": "pipeline_failed", "error": e.error_message, "failed_node_id": e.failed_node_id
        }),
        Some(proto::execution_event::Event::Checkpoint(e)) => json!({
            "type": "checkpoint", "checkpoint_id": e.checkpoint_id, "node_id": e.node_id
        }),
        // Aperçu des données par nœud (T-094) : rows/columns déjà bornés côté moteur
        Some(proto::execution_event::Event::DataPreview(e)) => json!({
            "type": "data_preview", "node_id": e.node_id,
            "rows": serde_json::from_str::<serde_json::Value>(&e.rows_json)
                .unwrap_or_else(|_| json!([])),
            "columns": serde_json::from_str::<serde_json::Value>(&e.schema_json)
                .unwrap_or_else(|_| json!([])),
        }),
        None => return None,
    };
    let mut line = payload;
    line["ts"] = json!(event.timestamp_ms);
    Some(line.to_string())
}

/// Résout les connexions référencées par les nœuds du template (T-063) :
/// vérifie qu'elles appartiennent au workspace, déchiffre les credentials,
/// et construit la map à injecter dans ExecuteRequest.connections.
pub async fn resolve_template_connections(
    pool: &sqlx::PgPool,
    encryption_key: Option<&str>,
    workspace_id: Uuid,
    template_content: &serde_json::Value,
) -> Result<HashMap<String, String>, crate::errors::AppError> {
    use crate::errors::AppError;

    let mut wanted: Vec<Uuid> = Vec::new();
    if let Some(nodes) = template_content.get("nodes").and_then(|v| v.as_array()) {
        for node in nodes {
            if let Some(id) = node
                .get("config")
                .and_then(|c| c.get("connection_id"))
                .and_then(|v| v.as_str())
            {
                let parsed = Uuid::parse_str(id)
                    .map_err(|_| AppError::BadRequest(format!("connection_id invalide : {id}")))?;
                if !wanted.contains(&parsed) {
                    wanted.push(parsed);
                }
            }
        }
    }
    if wanted.is_empty() {
        return Ok(HashMap::new());
    }

    let rows: Vec<(Uuid, String, serde_json::Value, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT id, connector_type, config, credentials_encrypted
         FROM connections WHERE workspace_id = $1 AND id = ANY($2)",
    )
    .bind(workspace_id)
    .bind(&wanted)
    .fetch_all(pool)
    .await?;

    if rows.len() != wanted.len() {
        let found: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
        let missing: Vec<String> = wanted
            .iter()
            .filter(|id| !found.contains(id))
            .map(Uuid::to_string)
            .collect();
        return Err(AppError::BadRequest(format!(
            "connexions introuvables dans ce workspace : {}",
            missing.join(", ")
        )));
    }

    let needs_decrypt = rows.iter().any(|r| r.3.is_some());
    let cipher = if needs_decrypt {
        Some(crate::crypto::cipher(encryption_key)?)
    } else {
        None
    };

    let mut out = HashMap::new();
    for (id, connector_type, config, encrypted) in rows {
        let credentials: serde_json::Value = match (&cipher, encrypted) {
            (Some(c), Some(bytes)) => {
                let plain = crate::crypto::decrypt(c, &bytes)?;
                serde_json::from_slice(&plain).map_err(|e| {
                    AppError::Internal(anyhow::anyhow!("credentials illisibles ({id}) : {e}"))
                })?
            }
            _ => json!({}),
        };
        // Connexions OAuth : rafraîchit l'access_token s'il est expiré (T-021).
        let credentials = if crate::oauth::provider(&connector_type).is_some() {
            crate::oauth::ensure_fresh(pool, encryption_key, id, &connector_type, credentials)
                .await?
        } else {
            credentials
        };
        out.insert(
            id.to_string(),
            json!({
                "connector_type": connector_type,
                "config": config,
                "credentials": credentials,
            })
            .to_string(),
        );
    }
    Ok(out)
}

/// Charge une connexion du workspace : credentials déchiffrés et jeton OAuth
/// rafraîchi si besoin. Renvoie `(connector_type, config, credentials)`.
/// Partagé entre le test de connexion et le polling des triggers connecteurs.
pub async fn load_connection(
    pool: &sqlx::PgPool,
    encryption_key: Option<&str>,
    workspace_id: Uuid,
    connection_id: Uuid,
) -> Result<(String, serde_json::Value, serde_json::Value), crate::errors::AppError> {
    use crate::errors::AppError;

    let row: Option<(String, serde_json::Value, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT connector_type, config, credentials_encrypted
         FROM connections WHERE id = $1 AND workspace_id = $2",
    )
    .bind(connection_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await?;
    let (connector_type, config, encrypted) =
        row.ok_or_else(|| AppError::NotFound("connexion introuvable".into()))?;

    let credentials: serde_json::Value = match encrypted {
        Some(bytes) => {
            let cipher = crate::crypto::cipher(encryption_key)?;
            let plain = crate::crypto::decrypt(&cipher, &bytes)?;
            serde_json::from_slice(&plain).map_err(|e| {
                AppError::Internal(anyhow::anyhow!(
                    "credentials illisibles ({connection_id}) : {e}"
                ))
            })?
        }
        None => json!({}),
    };
    let credentials = if crate::oauth::provider(&connector_type).is_some() {
        crate::oauth::ensure_fresh(
            pool,
            encryption_key,
            connection_id,
            &connector_type,
            credentials,
        )
        .await?
    } else {
        credentials
    };
    Ok((connector_type, config, credentials))
}

/// Exécution partielle (« exécuter ce nœud ») : nœud cible et, en option,
/// jeu de données injecté (tableau JSON) — le moteur réduit alors le graphe
/// aux ancêtres de la cible, ou au nœud seul si un jeu de données est fourni.
pub struct NodeTarget {
    pub node_id: String,
    pub input_json: Option<String>,
}

/// Options d'une exécution : version ciblée (défaut : dernière), variables
/// surchargées, et cible d'exécution partielle.
#[derive(Default)]
pub struct ExecOptions {
    pub version: Option<i32>,
    pub variables: HashMap<String, String>,
    pub target: Option<NodeTarget>,
    /// Mode test (retour test 04) : écritures simulées (dry-run).
    pub dry_run: bool,
    /// Verbosité des logs (0 normal, 1 détaillé, 2 max).
    pub verbosity: u32,
}

impl ExecOptions {
    pub fn with_variables(variables: HashMap<String, String>) -> Self {
        Self {
            variables,
            ..Self::default()
        }
    }
}

/// Démarre une exécution (T-042) — chemin partagé entre le handler manuel
/// et les déclencheurs (T-074+). Charge la version (dernière par défaut),
/// résout limites/connexions/plugins, insère la ligne d'exécution et lance
/// la consommation du flux moteur en tâche de fond.
pub async fn start_execution(
    state: &crate::AppState,
    template_id: Uuid,
    user_id: Option<Uuid>,
    trigger_type: &str,
    mode: &str,
    opts: ExecOptions,
) -> Result<Uuid, crate::errors::AppError> {
    use crate::errors::AppError;
    let ExecOptions {
        version,
        variables,
        target,
        dry_run,
        verbosity,
    } = opts;

    let pool = state.pool()?;
    let (ws_id, project_id) = crate::rbac::ws_of_template(pool, template_id).await?;

    let version_row: Option<(i32, serde_json::Value)> = match version {
        Some(n) => {
            sqlx::query_as(
                "SELECT version_number, content FROM template_versions
                 WHERE template_id = $1 AND version_number = $2",
            )
            .bind(template_id)
            .bind(n)
            .fetch_optional(pool)
            .await?
        }
        None => {
            sqlx::query_as(
                "SELECT version_number, content FROM template_versions
                 WHERE template_id = $1 ORDER BY version_number DESC LIMIT 1",
            )
            .bind(template_id)
            .fetch_optional(pool)
            .await?
        }
    };
    let (version_number, content) = version_row
        .ok_or_else(|| AppError::BadRequest("ce template n'a aucune version sauvegardée".into()))?;

    // Validation amont de la cible : 400 clair plutôt qu'une erreur moteur.
    if let Some(t) = &target {
        let exists = content
            .get("nodes")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|nodes| {
                nodes.iter().any(|n| {
                    n.get("id").and_then(serde_json::Value::as_str) == Some(t.node_id.as_str())
                })
            });
        if !exists {
            return Err(AppError::BadRequest(format!(
                "nœud cible inconnu dans la version publiée : {} (publiez vos modifications ?)",
                t.node_id
            )));
        }
    }

    let limits = resolved_limits(pool, ws_id, project_id, template_id).await?;
    let connections = resolve_template_connections(
        pool,
        state.config.encryption_key.as_deref(),
        ws_id,
        &content,
    )
    .await?;
    let plugins = resolve_template_plugins(pool, ws_id, &content).await?;
    let sub_templates = resolve_sub_templates(pool, ws_id, &content).await?;

    let (execution_id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO executions (template_id, version_number, user_id, mode, trigger_type)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(template_id)
    .bind(version_number)
    .bind(user_id)
    .bind(mode)
    .bind(trigger_type)
    .fetch_one(pool)
    .await?;

    let request = proto::ExecuteRequest {
        execution_id: execution_id.to_string(),
        template_id: template_id.to_string(),
        template_version: version_number.to_string(),
        template_json: content.to_string(),
        mode: if mode == "prod" {
            proto::ExecutionMode::ProdAot as i32
        } else {
            proto::ExecutionMode::DevJit as i32
        },
        variables,
        limits: Some(limits),
        connections,
        plugins,
        sub_templates,
        target_node_id: target.as_ref().map(|t| t.node_id.clone()).unwrap_or_default(),
        target_input_json: target
            .and_then(|t| t.input_json)
            .unwrap_or_default(),
        dry_run,
        verbosity,
        resume: false,
    };

    crate::audit::record(
        pool,
        Some(ws_id),
        user_id,
        "execute",
        "template",
        Some(template_id.to_string()),
        serde_json::json!({ "execution_id": execution_id, "trigger": trigger_type, "version": version_number }),
    )
    .await;

    let state_owned = state.clone();
    tokio::spawn(launch(state_owned, execution_id, request));
    Ok(execution_id)
}

/// Construit une `ExecuteRequest` pour une session de debug (T-095) : résout
/// version, limites, connexions et plugins, sans persister d'exécution.
pub async fn build_debug_request(
    state: &AppState,
    template_id: Uuid,
    version: Option<i32>,
    variables: HashMap<String, String>,
) -> Result<proto::ExecuteRequest, crate::errors::AppError> {
    use crate::errors::AppError;
    let pool = state.pool()?;
    let (ws_id, project_id) = crate::rbac::ws_of_template(pool, template_id).await?;

    let version_row: Option<(i32, serde_json::Value)> = match version {
        Some(n) => {
            sqlx::query_as(
                "SELECT version_number, content FROM template_versions
                 WHERE template_id = $1 AND version_number = $2",
            )
            .bind(template_id)
            .bind(n)
            .fetch_optional(pool)
            .await?
        }
        None => {
            sqlx::query_as(
                "SELECT version_number, content FROM template_versions
                 WHERE template_id = $1 ORDER BY version_number DESC LIMIT 1",
            )
            .bind(template_id)
            .fetch_optional(pool)
            .await?
        }
    };
    let (version_number, content) = version_row
        .ok_or_else(|| AppError::BadRequest("ce template n'a aucune version sauvegardée".into()))?;

    let limits = resolved_limits(pool, ws_id, project_id, template_id).await?;
    let connections = resolve_template_connections(
        pool,
        state.config.encryption_key.as_deref(),
        ws_id,
        &content,
    )
    .await?;
    let plugins = resolve_template_plugins(pool, ws_id, &content).await?;
    let sub_templates = resolve_sub_templates(pool, ws_id, &content).await?;

    Ok(proto::ExecuteRequest {
        execution_id: Uuid::new_v4().to_string(),
        template_id: template_id.to_string(),
        template_version: version_number.to_string(),
        template_json: content.to_string(),
        mode: proto::ExecutionMode::DevJit as i32,
        variables,
        limits: Some(limits),
        connections,
        plugins,
        sub_templates,
        target_node_id: String::new(),
        target_input_json: String::new(),
        dry_run: false,
        verbosity: 0,
        resume: false,
    })
}

/// Résout récursivement le contenu des sous-pipelines référencés par les nœuds
/// `pipeline/call` (T-048), restreint au workspace (sécurité). Coupe les cycles.
pub async fn resolve_sub_templates(
    pool: &sqlx::PgPool,
    ws_id: Uuid,
    content: &serde_json::Value,
) -> Result<HashMap<String, String>, crate::errors::AppError> {
    use crate::errors::AppError;

    let mut out: HashMap<String, String> = HashMap::new();
    let mut to_visit = collect_pipeline_calls(content);
    while let Some(id) = to_visit.pop() {
        let key = id.to_string();
        if out.contains_key(&key) {
            continue; // déjà résolu (coupe les cycles)
        }
        let row: Option<(serde_json::Value,)> = sqlx::query_as(
            "SELECT tv.content FROM template_versions tv
             JOIN templates t ON t.id = tv.template_id
             JOIN projects p ON p.id = t.project_id
             WHERE tv.template_id = $1 AND p.workspace_id = $2 AND t.deleted_at IS NULL
             ORDER BY tv.version_number DESC LIMIT 1",
        )
        .bind(id)
        .bind(ws_id)
        .fetch_optional(pool)
        .await?;
        let (sub_content,) = row.ok_or_else(|| {
            AppError::BadRequest(format!(
                "sous-pipeline {id} introuvable (ou hors du workspace / sans version)"
            ))
        })?;
        to_visit.extend(collect_pipeline_calls(&sub_content));
        out.insert(key, sub_content.to_string());
    }
    Ok(out)
}

/// Extrait les `template_id` référencés par les nœuds `pipeline/call`.
fn collect_pipeline_calls(content: &serde_json::Value) -> Vec<Uuid> {
    let mut ids = Vec::new();
    if let Some(nodes) = content.get("nodes").and_then(|v| v.as_array()) {
        for node in nodes {
            if node.get("type").and_then(|v| v.as_str()) == Some("pipeline/call") {
                if let Some(id) = node
                    .get("config")
                    .and_then(|c| c.get("template_id"))
                    .and_then(|v| v.as_str())
                    .and_then(|s| Uuid::parse_str(s).ok())
                {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
        }
    }
    ids
}

/// Limites résolues par la hiérarchie de settings (T-033 → T-042).
pub async fn resolved_limits(
    pool: &sqlx::PgPool,
    ws_id: Uuid,
    project_id: Uuid,
    template_id: Uuid,
) -> Result<proto::ResourceLimits, crate::errors::AppError> {
    let effective =
        crate::handlers::settings::effective_pipeline(pool, ws_id, project_id, template_id).await?;
    let get_u64 = |key: &str, default: u64| {
        effective
            .get(key)
            .and_then(|s| s.value.as_u64())
            .unwrap_or(default)
    };
    Ok(proto::ResourceLimits {
        max_memory_mb: get_u64("max_memory_mb", 512),
        max_execution_time_s: get_u64("max_execution_time_s", 3600),
        max_parallel_branches: get_u64("default_parallel_branches", 4) as u32,
        checkpoint_enabled: effective
            .get("checkpoint_enabled")
            .and_then(|s| s.value.as_bool())
            .unwrap_or(true),
    })
}

/// Résout les plugins référencés par les nœuds `plugin/<nom>` (T-070) :
/// vérifie qu'ils sont installés dans le workspace et construit la map
/// nom → chemin du module (relatif à DATA_DIR).
pub async fn resolve_template_plugins(
    pool: &sqlx::PgPool,
    workspace_id: Uuid,
    template_content: &serde_json::Value,
) -> Result<HashMap<String, String>, crate::errors::AppError> {
    use crate::errors::AppError;

    let mut wanted: Vec<String> = Vec::new();
    if let Some(nodes) = template_content.get("nodes").and_then(|v| v.as_array()) {
        for node in nodes {
            if let Some(name) = node
                .get("type")
                .and_then(|t| t.as_str())
                .and_then(|t| t.strip_prefix("plugin/"))
            {
                if !wanted.contains(&name.to_string()) {
                    wanted.push(name.to_string());
                }
            }
        }
    }
    if wanted.is_empty() {
        return Ok(HashMap::new());
    }

    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT name, wasm_path FROM plugins WHERE workspace_id = $1 AND name = ANY($2)",
    )
    .bind(workspace_id)
    .bind(&wanted)
    .fetch_all(pool)
    .await?;

    if rows.len() != wanted.len() {
        let found: Vec<&str> = rows.iter().map(|(n, _)| n.as_str()).collect();
        let missing: Vec<&str> = wanted
            .iter()
            .map(String::as_str)
            .filter(|n| !found.contains(n))
            .collect();
        return Err(AppError::BadRequest(format!(
            "plugins non installés dans ce workspace : {}",
            missing.join(", ")
        )));
    }
    Ok(rows.into_iter().collect())
}

/// Convertit les variables du body (JSON libre) en map de chaînes pour le proto.
pub fn variables_to_strings(vars: &HashMap<String, serde_json::Value>) -> HashMap<String, String> {
    vars.iter()
        .map(|(k, v)| {
            let s = match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            (k.clone(), s)
        })
        .collect()
}
