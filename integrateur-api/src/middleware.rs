use actix_cors::Cors;

use crate::config::AppConfig;

/// CORS : permissif en dev (aucune origine configurée), strict sinon.
pub fn cors(config: &AppConfig) -> Cors {
    match &config.cors_allowed_origin {
        Some(origin) => Cors::default()
            .allowed_origin(origin)
            .allow_any_method()
            .allow_any_header()
            .supports_credentials()
            .max_age(3600),
        None => Cors::permissive(),
    }
}
