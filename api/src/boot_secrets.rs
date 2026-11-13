//! Résolution des secrets au boot (FT-09) : fail-fast hors mode insecure explicite.

use std::process;

const WEAK_JWT: &str = "dev-only-borderflow-change-me";
const WEAK_ENGINE: &str = "dev-engine-token";
const WEAK_ENCRYPTION: &str =
    "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

pub fn is_production() -> bool {
    matches!(
        std::env::var("APP_ENV")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "production" | "prod" | "staging"
    )
}

/// Autorise les défauts de développement uniquement si `ALLOW_INSECURE_DEFAULTS`
/// est truthy **et** que `APP_ENV` n’est pas prod/staging.
pub fn allow_insecure_defaults() -> bool {
    if is_production() {
        return false;
    }
    matches!(
        std::env::var("ALLOW_INSECURE_DEFAULTS")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn die(msg: &str) -> ! {
    eprintln!("FATAL: {msg}");
    process::exit(1);
}

/// Secret requis : env non vide, et pas de valeur faible hors insecure-dev.
pub fn try_require_secret(
    name: &str,
    weak: &[&str],
    insecure_fallback: Option<&str>,
) -> Result<String, String> {
    match std::env::var(name) {
        Ok(v) if !v.trim().is_empty() => {
            let trimmed = v.trim().to_string();
            if weak.iter().any(|w| *w == trimmed.as_str()) {
                if allow_insecure_defaults() {
                    eprintln!(
                        "WARNING: {name} utilise une valeur de développement — interdit en prod"
                    );
                    return Ok(trimmed);
                }
                return Err(format!(
                    "{name} est une valeur faible/dev ; définissez un secret fort \
                     (ou ALLOW_INSECURE_DEFAULTS=true en local uniquement)"
                ));
            }
            Ok(trimmed)
        }
        _ => {
            if let Some(fb) = insecure_fallback {
                if allow_insecure_defaults() {
                    eprintln!(
                        "WARNING: {name} absent — défaut de développement (ALLOW_INSECURE_DEFAULTS)"
                    );
                    return Ok(fb.to_string());
                }
            }
            Err(format!(
                "{name} manquant ; obligatoire au boot \
                 (local : ALLOW_INSECURE_DEFAULTS=true + valeur de test)"
            ))
        }
    }
}

pub fn require_secret(name: &str, weak: &[&str], insecure_fallback: Option<&str>) -> String {
    match try_require_secret(name, weak, insecure_fallback) {
        Ok(v) => v,
        Err(msg) => die(&msg),
    }
}

pub fn resolve_jwt_secret() -> String {
    require_secret("JWT_SECRET", &[WEAK_JWT], Some(WEAK_JWT))
}

pub fn resolve_encryption_key_hex() -> String {
    require_secret(
        "ENCRYPTION_KEY",
        &[WEAK_ENCRYPTION],
        Some(WEAK_ENCRYPTION),
    )
}

pub fn resolve_engine_auth_token() -> String {
    require_secret("ENGINE_AUTH_TOKEN", &[WEAK_ENGINE], Some(WEAK_ENGINE))
}

pub fn try_resolve_engine_auth_token() -> Result<String, String> {
    try_require_secret("ENGINE_AUTH_TOKEN", &[WEAK_ENGINE], Some(WEAK_ENGINE))
}
