use anyhow::Context;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub database_url: Option<String>,
    pub db_max_connections: u32,
    pub jwt_secret: String,
    /// Clé AES-256 en hex (64 caractères) pour les secrets de connexions (T-024)
    pub encryption_key: Option<String>,
    pub engine_grpc_url: String,
    pub data_dir: String,
    pub cors_allowed_origin: Option<String>,
    /// URL publique de l'API (pour l'URI de redirection OAuth, T-021)
    pub api_public_url: String,
    /// URL du frontend (redirection après le callback OAuth)
    pub frontend_url: String,
}

impl AppConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        Ok(Self {
            host: env_or("API_HOST", "0.0.0.0"),
            port: env_or("API_PORT", "8080")
                .parse()
                .context("API_PORT invalide")?,
            database_url: std::env::var("DATABASE_URL").ok(),
            db_max_connections: env_or("DB_MAX_CONNECTIONS", "10")
                .parse()
                .context("DB_MAX_CONNECTIONS invalide")?,
            jwt_secret: env_or("JWT_SECRET", "dev-only-change-me"),
            encryption_key: std::env::var("ENCRYPTION_KEY").ok(),
            engine_grpc_url: env_or("ENGINE_GRPC_URL", "http://127.0.0.1:50051"),
            data_dir: env_or("DATA_DIR", "./data"),
            cors_allowed_origin: std::env::var("CORS_ALLOWED_ORIGIN").ok(),
            api_public_url: env_or("API_PUBLIC_URL", "http://localhost:8081"),
            frontend_url: env_or("FRONTEND_URL", "http://localhost:5173"),
        })
    }
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}
