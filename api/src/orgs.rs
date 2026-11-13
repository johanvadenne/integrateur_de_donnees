//! Environnements — sélection / création (FT-02).

use actix_web::{web, HttpResponse};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::AppError;
use crate::state::AppState;

#[derive(Serialize)]
pub struct EnvironmentDto {
    pub id: Uuid,
    pub name: String,
    pub role: String,
}

#[derive(Deserialize)]
pub struct CreateEnvironmentRequest {
    pub name: String,
}

fn non_empty(value: &str, label: &str) -> Result<String, AppError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest(format!("{label} requis")));
    }
    Ok(trimmed.to_string())
}

pub async fn list_environments(
    state: web::Data<AppState>,
    user: AuthUser,
) -> Result<HttpResponse, AppError> {
    let rows = sqlx::query_as::<_, (Uuid, String, String)>(
        r#"
        SELECT e.id, e.name, m.role
        FROM environments e
        JOIN environment_members m ON m.environment_id = e.id
        WHERE m.user_id = $1
        ORDER BY e.name
        "#,
    )
    .bind(user.id)
    .fetch_all(&state.pool)
    .await?;

    let result: Vec<EnvironmentDto> = rows
        .into_iter()
        .map(|(id, name, role)| EnvironmentDto { id, name, role })
        .collect();

    Ok(HttpResponse::Ok().json(result))
}

pub async fn create_environment(
    state: web::Data<AppState>,
    user: AuthUser,
    body: web::Json<CreateEnvironmentRequest>,
) -> Result<HttpResponse, AppError> {
    let name = non_empty(&body.name, "nom d'environnement")?;
    let id = Uuid::new_v4();

    let mut tx = state.pool.begin().await?;

    sqlx::query("INSERT INTO environments (id, name) VALUES ($1, $2)")
        .bind(id)
        .bind(&name)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO environment_members (environment_id, user_id, role) VALUES ($1, $2, 'admin')",
    )
    .bind(id)
    .bind(user.id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(HttpResponse::Created().json(EnvironmentDto {
        id,
        name,
        role: "admin".into(),
    }))
}

pub async fn require_member(
    state: &AppState,
    environment_id: Uuid,
    user_id: Uuid,
) -> Result<String, AppError> {
    let role = sqlx::query_scalar::<_, String>(
        r#"
        SELECT role FROM environment_members
        WHERE environment_id = $1 AND user_id = $2
        "#,
    )
    .bind(environment_id)
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("environnement introuvable".into()))?;

    Ok(role)
}

pub fn is_admin(role: &str) -> bool {
    role == "admin"
}

pub async fn count_admins(state: &AppState, environment_id: Uuid) -> Result<usize, AppError> {
    let count = sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(*) FROM environment_members
        WHERE environment_id = $1 AND role = 'admin'
        "#,
    )
    .bind(environment_id)
    .fetch_one(&state.pool)
    .await?;

    Ok(count as usize)
}
