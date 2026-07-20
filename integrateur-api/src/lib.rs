pub mod audit;
pub mod auth;
pub mod config;
pub mod crypto;
pub mod errors;
pub mod executor;
pub mod grpc;
pub mod handlers;
pub mod middleware;
pub mod models;
pub mod notifier;
pub mod oauth;
pub mod rbac;
pub mod repository;
pub mod routes;
pub mod scheduler;
pub mod settings;

use errors::AppError;

#[derive(Clone)]
pub struct AppState {
    pub db: Option<sqlx::PgPool>,
    pub config: config::AppConfig,
}

impl AppState {
    /// Pool PostgreSQL, ou 503 si l'API tourne en mode dégradé.
    pub fn pool(&self) -> Result<&sqlx::PgPool, AppError> {
        self.db.as_ref().ok_or(AppError::Unavailable)
    }
}
