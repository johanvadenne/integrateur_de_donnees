//! Consultation de l'audit trail (T-099) — admin workspace.

use actix_web::{web, HttpResponse};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::extractor::AuthUser;
use crate::errors::AppError;
use crate::rbac::{self, WsRole};
use crate::repository::{Page, PageParams};
use crate::AppState;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AuditEntry {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub user_email: Option<String>,
    pub action: String,
    pub resource_type: String,
    pub resource_id: Option<String>,
    pub details: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Deserialize)]
pub struct AuditQuery {
    // Champs explicites : serde(flatten) casse la désérialisation des nombres
    // dans les query strings (limitation serde_urlencoded)
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    /// `json` (défaut) ou `csv` (export, T-099)
    pub format: Option<String>,
}

impl AuditQuery {
    fn pagination(&self) -> PageParams {
        PageParams {
            page: self.page.unwrap_or(1),
            per_page: self.per_page.unwrap_or(20),
        }
    }
}

/// GET /api/workspaces/{id}/audit — admin.
pub async fn list(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    query: web::Query<AuditQuery>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Admin).await?;

    let pagination = query.pagination();
    let (total,): (i64,) = sqlx::query_as("SELECT count(*) FROM audit_log WHERE workspace_id = $1")
        .bind(ws_id)
        .fetch_one(pool)
        .await?;
    let entries: Vec<AuditEntry> = sqlx::query_as(
        "SELECT a.id, a.user_id, u.email AS user_email, a.action, a.resource_type,
                a.resource_id, a.details, a.created_at
         FROM audit_log a LEFT JOIN users u ON u.id = a.user_id
         WHERE a.workspace_id = $1
         ORDER BY a.created_at DESC LIMIT $2 OFFSET $3",
    )
    .bind(ws_id)
    .bind(pagination.limit())
    .bind(pagination.offset())
    .fetch_all(pool)
    .await?;

    if query.format.as_deref() == Some("csv") {
        let mut csv = String::from("date,utilisateur,action,type,ressource,details\n");
        for entry in &entries {
            csv.push_str(&format!(
                "{},{},{},{},{},\"{}\"\n",
                entry.created_at.to_rfc3339(),
                entry.user_email.as_deref().unwrap_or(""),
                entry.action,
                entry.resource_type,
                entry.resource_id.as_deref().unwrap_or(""),
                entry.details.to_string().replace('"', "\"\""),
            ));
        }
        return Ok(HttpResponse::Ok()
            .content_type("text/csv; charset=utf-8")
            .insert_header(("Content-Disposition", "attachment; filename=\"audit.csv\""))
            .body(csv));
    }

    Ok(HttpResponse::Ok().json(Page::new(entries, total, &pagination)))
}
