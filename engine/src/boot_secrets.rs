//! Secrets engine au boot (FT-09) — aligné API.

use std::process;

const WEAK_ENGINE: &str = "dev-engine-token";

fn is_production() -> bool {
    matches!(
        std::env::var("APP_ENV")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "production" | "prod" | "staging"
    )
}

fn allow_insecure_defaults() -> bool {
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

pub fn resolve_engine_auth_token() -> String {
    match std::env::var("ENGINE_AUTH_TOKEN") {
        Ok(v) if !v.trim().is_empty() => {
            let trimmed = v.trim().to_string();
            if trimmed == WEAK_ENGINE {
                if allow_insecure_defaults() {
                    tracing::warn!(
                        "ENGINE_AUTH_TOKEN=dev — interdit en prod (ALLOW_INSECURE_DEFAULTS)"
                    );
                    return trimmed;
                }
                eprintln!(
                    "FATAL: ENGINE_AUTH_TOKEN faible ; définissez un secret fort \
                     (ou ALLOW_INSECURE_DEFAULTS=true en local)"
                );
                process::exit(1);
            }
            trimmed
        }
        _ => {
            if allow_insecure_defaults() {
                tracing::warn!(
                    "ENGINE_AUTH_TOKEN absent — défaut dev (ALLOW_INSECURE_DEFAULTS)"
                );
                return WEAK_ENGINE.to_string();
            }
            eprintln!(
                "FATAL: ENGINE_AUTH_TOKEN manquant ; obligatoire au boot \
                 (local : ALLOW_INSECURE_DEFAULTS=true)"
            );
            process::exit(1);
        }
    }
}
