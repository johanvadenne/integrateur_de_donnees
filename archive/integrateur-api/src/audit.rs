//! Audit trail (T-099) : enregistrement best-effort des actions.
//!
//! L'audit ne doit jamais faire échouer l'action métier : les erreurs
//! d'insertion sont tracées en warning et avalées.

use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

pub async fn record(
    pool: &PgPool,
    workspace_id: Option<Uuid>,
    user_id: Option<Uuid>,
    action: &str,
    resource_type: &str,
    resource_id: Option<String>,
    details: Value,
) {
    let result = sqlx::query(
        "INSERT INTO audit_log (workspace_id, user_id, action, resource_type, resource_id, details)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(workspace_id)
    .bind(user_id)
    .bind(action)
    .bind(resource_type)
    .bind(resource_id)
    .bind(details)
    .execute(pool)
    .await;
    if let Err(e) = result {
        tracing::warn!("audit non enregistré ({action} {resource_type}) : {e}");
    }
}
