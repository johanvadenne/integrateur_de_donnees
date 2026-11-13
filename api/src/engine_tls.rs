//! Client TLS / mTLS vers l’engine (FT-05 / FT-09).

use tonic::transport::{Certificate, Channel, ClientTlsConfig, Endpoint, Identity};

use crate::error::AppError;

/// Construit un `Channel` plaintext ou mTLS selon l’env.
///
/// mTLS si `ENGINE_TLS_CA` + `ENGINE_TLS_CLIENT_CERT` + `ENGINE_TLS_CLIENT_KEY`
/// (ou les mêmes `ENGINE_TLS_CERT` / `ENGINE_TLS_KEY` côté client).
/// URL typique alors : `https://127.0.0.1:50051`.
pub async fn connect_channel(url: &str) -> Result<Channel, AppError> {
    let endpoint = Endpoint::from_shared(url.to_string()).map_err(|e| {
        AppError::BadRequest(format!("ENGINE_GRPC_URL invalide ({url}) : {e}"))
    })?;

    let tls = load_client_tls()?;
    let endpoint = if let Some(tls) = tls {
        endpoint.tls_config(tls).map_err(|e| {
            AppError::BadRequest(format!("engine TLS config : {e}"))
        })?
    } else {
        endpoint
    };

    endpoint.connect().await.map_err(|e| {
        AppError::BadRequest(format!(
            "engine injoignable ({url}) : {e} — démarrez borderflow-engine"
        ))
    })
}

fn load_client_tls() -> Result<Option<ClientTlsConfig>, AppError> {
    let ca = env_nonempty("ENGINE_TLS_CA");
    let cert = env_nonempty("ENGINE_TLS_CLIENT_CERT")
        .or_else(|| env_nonempty("ENGINE_TLS_CERT"));
    let key = env_nonempty("ENGINE_TLS_CLIENT_KEY")
        .or_else(|| env_nonempty("ENGINE_TLS_KEY"));

    match (ca, cert, key) {
        (None, None, None) => Ok(None),
        (Some(ca), Some(cert), Some(key)) => {
            let ca_pem = std::fs::read(&ca).map_err(|e| {
                AppError::BadRequest(format!("lecture ENGINE_TLS_CA ({ca}) : {e}"))
            })?;
            let cert_pem = std::fs::read(&cert).map_err(|e| {
                AppError::BadRequest(format!("lecture cert client ({cert}) : {e}"))
            })?;
            let key_pem = std::fs::read(&key).map_err(|e| {
                AppError::BadRequest(format!("lecture clé client ({key}) : {e}"))
            })?;
            let domain = std::env::var("ENGINE_TLS_DOMAIN")
                .unwrap_or_else(|_| "localhost".into());
            let tls = ClientTlsConfig::new()
                .domain_name(domain)
                .ca_certificate(Certificate::from_pem(ca_pem))
                .identity(Identity::from_pem(cert_pem, key_pem));
            Ok(Some(tls))
        }
        _ => Err(AppError::BadRequest(
            "mTLS client partiel : ENGINE_TLS_CA + ENGINE_TLS_CLIENT_CERT + ENGINE_TLS_CLIENT_KEY (ou ENGINE_TLS_CERT/KEY)".into(),
        )),
    }
}

fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.is_empty())
}
