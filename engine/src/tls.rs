//! TLS / mTLS optionnel pour le serveur gRPC (FT-05 / FT-09).

use anyhow::{bail, Context, Result};
use tonic::transport::{Certificate, Identity, ServerTlsConfig};

/// Si les trois variables sont définies → mTLS (identité serveur + CA client).
/// Si aucune → plaintext. Partiel / fichier manquant → erreur fail-fast.
pub fn load_server_tls_from_env() -> Result<Option<ServerTlsConfig>> {
    let cert = std::env::var("ENGINE_TLS_CERT").ok().filter(|s| !s.is_empty());
    let key = std::env::var("ENGINE_TLS_KEY").ok().filter(|s| !s.is_empty());
    let ca = std::env::var("ENGINE_TLS_CA").ok().filter(|s| !s.is_empty());
    match (cert, key, ca) {
        (None, None, None) => Ok(None),
        (Some(cert), Some(key), Some(ca)) => {
            let identity = Identity::from_pem(
                std::fs::read(&cert)
                    .with_context(|| format!("lecture ENGINE_TLS_CERT ({cert})"))?,
                std::fs::read(&key)
                    .with_context(|| format!("lecture ENGINE_TLS_KEY ({key})"))?,
            );
            let client_ca = Certificate::from_pem(
                std::fs::read(&ca).with_context(|| format!("lecture ENGINE_TLS_CA ({ca})"))?,
            );
            let tls = ServerTlsConfig::new()
                .identity(identity)
                .client_ca_root(client_ca);
            tracing::info!(%cert, %ca, "mTLS engine activé (client cert requis)");
            Ok(Some(tls))
        }
        _ => bail!(
            "mTLS partiel : définir ENGINE_TLS_CERT + ENGINE_TLS_KEY + ENGINE_TLS_CA (ou aucun)"
        ),
    }
}
