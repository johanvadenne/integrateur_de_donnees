//! Fondation OAuth2 pour les connecteurs de données (T-021 / lot 3E).
//!
//! Flux authorization-code (+ PKCE) : `start` construit l'URL d'autorisation,
//! `callback` échange le code contre des jetons stockés (chiffrés) dans une
//! connexion. Les jetons sont rafraîchis à la volée avant chaque exécution
//! (`ensure_fresh`, appelé depuis `executor::resolve_template_connections`).

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::errors::AppError;

/// Fournisseur OAuth2 connu (endpoints + réglages).
pub struct Provider {
    pub name: &'static str,
    pub auth_url: &'static str,
    pub token_url: &'static str,
    pub default_scopes: &'static str,
    pub uses_pkce: bool,
    /// Paramètres additionnels de l'URL d'autorisation (ex. Google offline).
    pub extra_auth_params: &'static [(&'static str, &'static str)],
    /// Le token endpoint attend les identifiants client en Basic auth (Reddit).
    pub basic_auth: bool,
}

const GOOGLE: Provider = Provider {
    name: "google",
    auth_url: "https://accounts.google.com/o/oauth2/v2/auth",
    token_url: "https://oauth2.googleapis.com/token",
    default_scopes: "https://www.googleapis.com/auth/spreadsheets https://www.googleapis.com/auth/drive https://www.googleapis.com/auth/gmail.modify",
    uses_pkce: true,
    // offline + consent : indispensables pour obtenir un refresh_token Google.
    extra_auth_params: &[("access_type", "offline"), ("prompt", "consent")],
    basic_auth: false,
};

const MICROSOFT: Provider = Provider {
    name: "microsoft",
    auth_url: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
    token_url: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
    // `offline_access` : indispensable pour obtenir un refresh_token (Azure AD).
    default_scopes: "offline_access Files.ReadWrite Mail.ReadWrite Mail.Send ChannelMessage.Send",
    uses_pkce: true,
    extra_auth_params: &[],
    basic_auth: false,
};

const REDDIT: Provider = Provider {
    name: "reddit",
    auth_url: "https://www.reddit.com/api/v1/authorize",
    token_url: "https://www.reddit.com/api/v1/access_token",
    default_scopes: "identity read submit",
    uses_pkce: false,
    // `duration=permanent` : nécessaire pour obtenir un refresh_token Reddit.
    extra_auth_params: &[("duration", "permanent")],
    basic_auth: true, // Reddit exige les identifiants client en Basic auth
};

const LINKEDIN: Provider = Provider {
    name: "linkedin",
    auth_url: "https://www.linkedin.com/oauth/v2/authorization",
    token_url: "https://www.linkedin.com/oauth/v2/accessToken",
    default_scopes: "openid profile email w_member_social",
    uses_pkce: false,
    extra_auth_params: &[],
    basic_auth: false,
};

const META: Provider = Provider {
    name: "meta",
    auth_url: "https://www.facebook.com/v19.0/dialog/oauth",
    token_url: "https://graph.facebook.com/v19.0/oauth/access_token",
    default_scopes: "pages_messaging pages_read_engagement",
    uses_pkce: false,
    extra_auth_params: &[],
    basic_auth: false,
};

/// Registre statique des fournisseurs OAuth2.
pub fn provider(name: &str) -> Option<&'static Provider> {
    match name {
        "google" => Some(&GOOGLE),
        "microsoft" => Some(&MICROSOFT),
        "reddit" => Some(&REDDIT),
        "linkedin" => Some(&LINKEDIN),
        "meta" => Some(&META),
        _ => None,
    }
}

/// Fournisseurs disponibles (pour l'UI).
pub const AVAILABLE: &[&str] = &["google", "microsoft", "reddit", "linkedin", "meta"];

/// URI de redirection enregistrée chez le fournisseur.
pub fn redirect_uri(api_public_url: &str, provider: &str) -> String {
    format!(
        "{}/api/oauth/{provider}/callback",
        api_public_url.trim_end_matches('/')
    )
}

// --- PKCE / state ---------------------------------------------------------

/// Jeton aléatoire (state) — 192 bits base64url.
pub fn random_token() -> String {
    let mut bytes = Vec::with_capacity(24);
    bytes.extend_from_slice(Uuid::new_v4().as_bytes());
    bytes.extend_from_slice(&Uuid::new_v4().as_bytes()[..8]);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Vérificateur PKCE (256 bits base64url → 43 caractères).
pub fn pkce_verifier() -> String {
    let mut bytes = Vec::with_capacity(32);
    bytes.extend_from_slice(Uuid::new_v4().as_bytes());
    bytes.extend_from_slice(Uuid::new_v4().as_bytes());
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Challenge PKCE = base64url(SHA-256(verifier)).
pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Construit l'URL d'autorisation du fournisseur.
pub fn authorization_url(
    provider: &Provider,
    client_id: &str,
    redirect_uri: &str,
    scopes: &str,
    state: &str,
    challenge: Option<&str>,
) -> Result<String, AppError> {
    let mut params: Vec<(&str, &str)> = vec![
        ("client_id", client_id),
        ("redirect_uri", redirect_uri),
        ("response_type", "code"),
        ("scope", scopes),
        ("state", state),
    ];
    for (k, v) in provider.extra_auth_params {
        params.push((k, v));
    }
    if let Some(challenge) = challenge {
        params.push(("code_challenge", challenge));
        params.push(("code_challenge_method", "S256"));
    }
    reqwest::Url::parse_with_params(provider.auth_url, &params)
        .map(|url| url.to_string())
        .map_err(|e| AppError::Internal(anyhow::anyhow!("URL d'autorisation : {e}")))
}

// --- Échange / rafraîchissement -------------------------------------------

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    token_type: Option<String>,
    scope: Option<String>,
}

/// Credentials chiffrées d'une connexion OAuth.
fn credentials(token: TokenResponse, previous_refresh: Option<&str>) -> Value {
    let now = chrono::Utc::now().timestamp();
    json!({
        "access_token": token.access_token,
        // Google ne renvoie le refresh_token qu'au 1er consentement → conserver l'ancien.
        "refresh_token": token.refresh_token.as_deref().or(previous_refresh),
        "expires_at": token.expires_in.map(|s| now + s),
        "token_type": token.token_type.unwrap_or_else(|| "Bearer".into()),
        "scope": token.scope,
    })
}

async fn post_token(
    provider: &Provider,
    client_id: &str,
    client_secret: &str,
    mut form: Vec<(&str, &str)>,
) -> Result<TokenResponse, AppError> {
    let mut req = reqwest::Client::new()
        .post(provider.token_url)
        // Certains fournisseurs (Reddit) rejettent l'absence de User-Agent.
        .header("User-Agent", "integrateur-de-donnees/0.1");
    if provider.basic_auth {
        req = req.basic_auth(client_id, Some(client_secret));
    } else {
        form.push(("client_id", client_id));
        form.push(("client_secret", client_secret));
    }
    let resp = req
        .form(&form)
        .send()
        .await
        .map_err(|e| AppError::Engine(format!("échange OAuth : {e}")))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "OAuth {status} : {}",
            text.chars().take(300).collect::<String>()
        )));
    }
    serde_json::from_str(&text)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("réponse de jeton illisible : {e}")))
}

/// Échange le code d'autorisation contre des jetons (au callback).
pub async fn exchange_code(
    provider: &Provider,
    client_id: &str,
    client_secret: &str,
    redirect_uri: &str,
    code: &str,
    verifier: Option<&str>,
) -> Result<Value, AppError> {
    let mut form: Vec<(&str, &str)> = vec![
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("grant_type", "authorization_code"),
    ];
    if let Some(verifier) = verifier {
        form.push(("code_verifier", verifier));
    }
    let token = post_token(provider, client_id, client_secret, form).await?;
    Ok(credentials(token, None))
}

/// Rafraîchit l'access_token à partir du refresh_token.
pub async fn refresh(
    provider: &Provider,
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
) -> Result<Value, AppError> {
    let form: Vec<(&str, &str)> = vec![
        ("refresh_token", refresh_token),
        ("grant_type", "refresh_token"),
    ];
    let token = post_token(provider, client_id, client_secret, form).await?;
    Ok(credentials(token, Some(refresh_token)))
}

/// Config de l'app OAuth (client_id + secret déchiffré) pour un fournisseur.
pub async fn provider_config(
    pool: &sqlx::PgPool,
    encryption_key: Option<&str>,
    provider: &str,
) -> Result<(String, String), AppError> {
    let row: Option<(String, Option<Vec<u8>>, bool)> = sqlx::query_as(
        "SELECT client_id, client_secret_encrypted, enabled FROM oauth_providers WHERE provider = $1",
    )
    .bind(provider)
    .fetch_optional(pool)
    .await?;
    let (client_id, secret_enc, enabled) = row.ok_or_else(|| {
        AppError::BadRequest(format!("fournisseur OAuth « {provider} » non configuré"))
    })?;
    if !enabled {
        return Err(AppError::BadRequest(format!(
            "fournisseur OAuth « {provider} » désactivé"
        )));
    }
    let secret = match secret_enc {
        Some(bytes) => {
            let cipher = crate::crypto::cipher(encryption_key)?;
            String::from_utf8(crate::crypto::decrypt(&cipher, &bytes)?)
                .map_err(|e| AppError::Internal(anyhow::anyhow!("secret illisible : {e}")))?
        }
        None => String::new(),
    };
    Ok((client_id, secret))
}

/// Garantit un access_token valide : rafraîchit si expiré et réécrit en base.
/// Renvoie les credentials à injecter au moteur.
pub async fn ensure_fresh(
    pool: &sqlx::PgPool,
    encryption_key: Option<&str>,
    connection_id: Uuid,
    provider_name: &str,
    credentials: Value,
) -> Result<Value, AppError> {
    let Some(provider) = provider(provider_name) else {
        return Ok(credentials); // pas un fournisseur OAuth connu
    };
    let expires_at = credentials.get("expires_at").and_then(Value::as_i64);
    let still_valid = expires_at.is_some_and(|exp| exp > chrono::Utc::now().timestamp() + 60);
    if still_valid {
        return Ok(credentials);
    }
    let Some(refresh_token) = credentials.get("refresh_token").and_then(Value::as_str) else {
        return Ok(credentials); // rien à rafraîchir
    };

    let (client_id, client_secret) = provider_config(pool, encryption_key, provider_name).await?;
    let refreshed = refresh(provider, &client_id, &client_secret, refresh_token).await?;

    // Réécrit les credentials chiffrés.
    let cipher = crate::crypto::cipher(encryption_key)?;
    let encrypted = crate::crypto::encrypt(&cipher, refreshed.to_string().as_bytes())?;
    sqlx::query(
        "UPDATE connections SET credentials_encrypted = $2, updated_at = now() WHERE id = $1",
    )
    .bind(connection_id)
    .bind(&encrypted)
    .execute(pool)
    .await?;
    Ok(refreshed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_matches_rfc() {
        // Vecteur de test RFC 7636 §A.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            pkce_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn authorization_url_is_well_formed() {
        let url = authorization_url(
            &GOOGLE,
            "client-abc",
            "http://localhost:8081/api/oauth/google/callback",
            "https://www.googleapis.com/auth/spreadsheets",
            "state-xyz",
            Some("challenge-123"),
        )
        .unwrap();
        assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
        assert!(url.contains("client_id=client-abc"));
        assert!(url.contains("state=state-xyz"));
        assert!(url.contains("code_challenge=challenge-123"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("access_type=offline"));
        assert!(url.contains("response_type=code"));
    }

    #[test]
    fn verifier_and_state_are_url_safe() {
        let v = pkce_verifier();
        assert_eq!(v.len(), 43);
        assert!(v
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        assert!(!random_token().is_empty());
    }
}
