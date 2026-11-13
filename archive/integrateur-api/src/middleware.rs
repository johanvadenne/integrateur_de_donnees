use actix_cors::Cors;

use crate::config::AppConfig;

/// CORS : origine unique si `CORS_ALLOWED_ORIGIN` est défini ; sinon origines
/// de développement locales uniquement (plus de `Cors::permissive()` — S3).
pub fn cors(config: &AppConfig) -> Cors {
    match &config.cors_allowed_origin {
        Some(origin) => Cors::default()
            .allowed_origin(origin)
            .allow_any_method()
            .allow_any_header()
            .supports_credentials()
            .max_age(3600),
        None => Cors::default()
            .allowed_origin("http://localhost:5173")
            .allowed_origin("http://127.0.0.1:5173")
            .allowed_origin("tauri://localhost")
            .allowed_origin("http://tauri.localhost")
            .allow_any_method()
            .allow_any_header()
            .supports_credentials()
            .max_age(3600),
    }
}
