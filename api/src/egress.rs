//! Filtrage egress / anti-SSRF (FT-09) pour hôtes sortants (FTP/SFTP, HTTP…).
//!
//! Par défaut : refuse loopback, link-local, RFC1918, ULA, unspecified.
//! Opt-in LAN : `ALLOW_PRIVATE_EGRESS=true`.

use std::net::{IpAddr, ToSocketAddrs};

use crate::error::AppError;

fn allow_private_egress() -> bool {
    matches!(
        std::env::var("ALLOW_PRIVATE_EGRESS")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "1" | "true" | "yes" | "on"
    )
}

/// Valide un hôte (nom ou IP) avant connexion sortante.
pub fn validate_outbound_host(host: &str, port: u16) -> Result<(), AppError> {
    let host = host.trim();
    if host.is_empty() {
        return Err(AppError::BadRequest("hôte vide".into()));
    }
    if host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost") {
        if allow_private_egress() {
            return Ok(());
        }
        return Err(AppError::BadRequest(format!(
            "SSRF : hôte local interdit ({host}) — ALLOW_PRIVATE_EGRESS=true pour self-host LAN"
        )));
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return ensure_allowed(ip);
    }
    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|e| AppError::BadRequest(format!("résolution DNS de {host} : {e}")))?
        .collect();
    if addrs.is_empty() {
        return Err(AppError::BadRequest(format!("aucune adresse pour {host}")));
    }
    for addr in addrs {
        ensure_allowed(addr.ip())?;
    }
    Ok(())
}

/// Valide une URL http(s) avant requête sortante (connecteur HTTP, …).
pub fn validate_outbound_url(raw: &str) -> Result<(), AppError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(AppError::BadRequest("URL vide".into()));
    }
    let parsed = url::Url::parse(raw).map_err(|e| AppError::BadRequest(format!("URL invalide : {e}")))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(AppError::BadRequest(format!(
                "schéma URL non autorisé : {other}"
            )));
        }
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| AppError::BadRequest(format!("URL sans hôte : {raw}")))?;
    let port = parsed
        .port_or_known_default()
        .unwrap_or(if parsed.scheme() == "https" { 443 } else { 80 });
    validate_outbound_host(host, port)
}

fn ensure_allowed(ip: IpAddr) -> Result<(), AppError> {
    if allow_private_egress() {
        return Ok(());
    }
    let blocked = match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || v4.octets()[0] == 0
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unique_local()
                || v6.is_unicast_link_local()
                || v6.is_unspecified()
                || v6
                    .to_ipv4_mapped()
                    .map(|v4| {
                        v4.is_loopback()
                            || v4.is_private()
                            || v4.is_link_local()
                            || v4.is_unspecified()
                    })
                    .unwrap_or(false)
        }
    };
    if blocked {
        return Err(AppError::BadRequest(format!(
            "SSRF : adresse non publique interdite ({ip}) — ALLOW_PRIVATE_EGRESS=true pour self-host LAN"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_loopback_ip_when_private_denied() {
        // Sans ALLOW_PRIVATE_EGRESS, 127.0.0.1 doit être refusé.
        // Le test ne force pas l’env ; s’il est déjà true en CI locale, on skip.
        if allow_private_egress() {
            return;
        }
        assert!(validate_outbound_host("127.0.0.1", 21).is_err());
        assert!(validate_outbound_host("localhost", 22).is_err());
        assert!(validate_outbound_host("10.0.0.1", 22).is_err());
    }

    #[test]
    fn rejects_private_http_urls() {
        if allow_private_egress() {
            return;
        }
        assert!(validate_outbound_url("http://localhost/x").is_err());
        assert!(validate_outbound_url("http://127.0.0.1/").is_err());
        assert!(validate_outbound_url("http://10.0.0.5/a").is_err());
        assert!(validate_outbound_url("ftp://example.com/").is_err());
    }

    #[test]
    fn accepts_public_literal_url() {
        assert!(validate_outbound_url("https://1.1.1.1/dns").is_ok());
    }
}
