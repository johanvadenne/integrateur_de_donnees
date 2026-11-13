//! Protection SSRF (S1) pour les appels sortants de l'API (webhooks notifs).

use std::net::{IpAddr, ToSocketAddrs};

use crate::errors::AppError;

pub fn validate_outbound_url(raw: &str) -> Result<(), AppError> {
    let url = url::Url::parse(raw).map_err(|e| AppError::BadRequest(format!("URL invalide : {e}")))?;
    match url.scheme() {
        "http" | "https" => {}
        other => {
            return Err(AppError::BadRequest(format!(
                "schéma URL non autorisé : {other}"
            )));
        }
    }
    let host = url
        .host_str()
        .ok_or_else(|| AppError::BadRequest(format!("URL sans hôte : {raw}")))?;
    if host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost") {
        return Err(AppError::BadRequest(format!(
            "SSRF : hôte local interdit ({host})"
        )));
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return ensure_public(ip);
    }
    let port = url.port_or_known_default().unwrap_or(80);
    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|e| AppError::BadRequest(format!("résolution DNS de {host} : {e}")))?
        .collect();
    if addrs.is_empty() {
        return Err(AppError::BadRequest(format!("aucune adresse pour {host}")));
    }
    for addr in addrs {
        ensure_public(addr.ip())?;
    }
    Ok(())
}

fn ensure_public(ip: IpAddr) -> Result<(), AppError> {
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
            "SSRF : adresse non publique interdite ({ip})"
        )));
    }
    Ok(())
}
