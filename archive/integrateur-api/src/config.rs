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
    /// Jeton partagé API↔moteur (SC1). Vide = pas d'en-tête (dev local).
    pub engine_grpc_token: Option<String>,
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
            jwt_secret: require_jwt_secret()?,
            encryption_key: Some(require_encryption_key()?),
            engine_grpc_url: env_or("ENGINE_GRPC_URL", "http://127.0.0.1:50051"),
            engine_grpc_token: std::env::var("ENGINE_GRPC_TOKEN")
                .ok()
                .filter(|s| !s.is_empty()),
            data_dir: env_or("DATA_DIR", "./data"),
            cors_allowed_origin: std::env::var("CORS_ALLOWED_ORIGIN").ok(),
            api_public_url: env_or("API_PUBLIC_URL", "http://localhost:8081"),
            frontend_url: env_or("FRONTEND_URL", "http://localhost:5173"),
        })
    }
}

/// Refuse un secret JWT absent, trop court ou égal au défaut historique
/// `dev-only-change-me` (SA1) — sans cela, une instance hors Docker démarre
/// avec un secret public et tout token admin est forgeable.
fn require_jwt_secret() -> anyhow::Result<String> {
    const WEAK: &[&str] = &["dev-only-change-me", "change-me-in-production", "secret", "changeme"];
    let secret = std::env::var("JWT_SECRET").unwrap_or_default();
    if secret.is_empty() {
        anyhow::bail!(
            "JWT_SECRET manquant : définir une chaîne aléatoire d'au moins 32 caractères \
             (ex. `openssl rand -base64 32`)"
        );
    }
    if WEAK.iter().any(|w| secret.eq_ignore_ascii_case(w)) {
        anyhow::bail!(
            "JWT_SECRET trop faible (valeur réservée / placeholder) : \
             choisir une valeur aléatoire ≥ 32 caractères"
        );
    }
    if secret.len() < 32 {
        anyhow::bail!(
            "JWT_SECRET trop court ({} caractères) : minimum 32 caractères aléatoires",
            secret.len()
        );
    }
    Ok(secret)
}

/// Clé AES-256 obligatoire (A1) : 64 caractères hex = 32 octets.
fn require_encryption_key() -> anyhow::Result<String> {
    let key = std::env::var("ENCRYPTION_KEY").unwrap_or_default();
    if key.is_empty() {
        anyhow::bail!(
            "ENCRYPTION_KEY manquante : openssl rand -hex 32 (64 caractères hexadécimaux)"
        );
    }
    if key.len() != 64 || !key.chars().all(|c| c.is_ascii_hexdigit()) {
        anyhow::bail!(
            "ENCRYPTION_KEY invalide : attendu exactement 64 caractères hexadécimaux (reçu {})",
            key.len()
        );
    }
    Ok(key)
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}
