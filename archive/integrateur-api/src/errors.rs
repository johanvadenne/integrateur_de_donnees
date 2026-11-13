use actix_web::{http::StatusCode, HttpResponse, ResponseError};
use serde_json::json;

/// Erreur applicative unifiée (T-011), mappée automatiquement vers HTTP.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("ressource introuvable : {0}")]
    NotFound(String),

    #[error("requête invalide : {0}")]
    BadRequest(String),

    #[error("non authentifié")]
    Unauthorized,

    #[error("accès refusé")]
    Forbidden,

    #[error("trop de tentatives, réessayez plus tard")]
    TooManyRequests,

    #[error("conflit : {0}")]
    Conflict(String),

    #[error("non implémenté : {0}")]
    NotImplemented(String),

    #[error("service indisponible (base de données)")]
    Unavailable,

    #[error("erreur base de données")]
    Database(#[from] sqlx::Error),

    #[error("erreur moteur d'exécution : {0}")]
    Engine(String),

    #[error("erreur interne")]
    Internal(#[from] anyhow::Error),
}

impl AppError {
    fn error_code(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "not_found",
            Self::BadRequest(_) => "bad_request",
            Self::Unauthorized => "unauthorized",
            Self::Forbidden => "forbidden",
            Self::TooManyRequests => "too_many_requests",
            Self::Conflict(_) => "conflict",
            Self::NotImplemented(_) => "not_implemented",
            Self::Unavailable => "service_unavailable",
            Self::Database(_) => "database_error",
            Self::Engine(_) => "engine_error",
            Self::Internal(_) => "internal_error",
        }
    }
}

impl ResponseError for AppError {
    fn status_code(&self) -> StatusCode {
        match self {
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::TooManyRequests => StatusCode::TOO_MANY_REQUESTS,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::NotImplemented(_) => StatusCode::NOT_IMPLEMENTED,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::Database(_) | Self::Engine(_) | Self::Internal(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        }
    }

    fn error_response(&self) -> HttpResponse {
        // Ne jamais exposer les détails internes (DB, moteur) au client
        let message = match self {
            Self::Database(_) | Self::Internal(_) => "erreur interne".to_string(),
            other => other.to_string(),
        };
        HttpResponse::build(self.status_code()).json(json!({
            "error": self.error_code(),
            "message": message,
        }))
    }
}
