//! Protection SSRF (S1) : refuse les URL qui ciblent le réseau local / métadonnées.
//!
//! Résout le nom d'hôte et rejette loopback, RFC1918, link-local (dont
//! 169.254.169.254), unique-local IPv6 et noms « localhost ».

use std::net::{IpAddr, ToSocketAddrs};

/// Valide une URL avant une requête sortante (connecteurs HTTP, webhooks…).
pub fn validate_outbound_url(raw: &str) -> anyhow::Result<()> {
    let url = url::Url::parse(raw).map_err(|e| anyhow::anyhow!("URL invalide : {e}"))?;
    match url.scheme() {
        "http" | "https" => {}
        other => anyhow::bail!("schéma URL non autorisé : {other}"),
    }
    let host = url
        .host_str()
        .ok_or_else(|| anyhow::anyhow!("URL sans hôte : {raw}"))?;
    if host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost") {
        anyhow::bail!("SSRF : hôte local interdit ({host})");
    }
    // IP littérale dans l'URL
    if let Ok(ip) = host.parse::<IpAddr>() {
        ensure_public(ip)?;
        return Ok(());
    }
    // Résolution DNS — on bloque si *une* adresse est privée (anti-rebinding basique).
    let port = url.port_or_known_default().unwrap_or(80);
    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|e| anyhow::anyhow!("résolution DNS de {host} : {e}"))?
        .collect();
    if addrs.is_empty() {
        anyhow::bail!("aucune adresse pour {host}");
    }
    for addr in addrs {
        ensure_public(addr.ip())?;
    }
    Ok(())
}

fn ensure_public(ip: IpAddr) -> anyhow::Result<()> {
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
        anyhow::bail!("SSRF : adresse non publique interdite ({ip})");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_localhost_and_private() {
        assert!(validate_outbound_url("http://localhost/x").is_err());
        assert!(validate_outbound_url("http://127.0.0.1/").is_err());
        assert!(validate_outbound_url("http://10.0.0.5/a").is_err());
        assert!(validate_outbound_url("http://192.168.1.1/").is_err());
        assert!(validate_outbound_url("http://169.254.169.254/latest").is_err());
    }

    #[test]
    fn accepts_public_literal() {
        assert!(validate_outbound_url("https://1.1.1.1/dns").is_ok());
    }
}
