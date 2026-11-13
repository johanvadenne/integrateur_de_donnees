//! Assertions FT-09 testables sans stack HTTP (complète egress / error).

#[cfg(test)]
mod tests {
    use actix_web::http::StatusCode;
    use actix_web::ResponseError;

    use crate::boot_secrets;
    use crate::egress;
    use crate::error::AppError;
    use crate::state::ResourceKind;

    #[test]
    fn resource_kind_connection_roundtrip() {
        assert_eq!(ResourceKind::Connection.as_str(), "connection");
        assert_eq!(
            ResourceKind::parse("connection"),
            Some(ResourceKind::Connection)
        );
    }

    #[test]
    fn cross_tenant_messages_are_not_found() {
        let err = AppError::NotFound("environnement introuvable".into());
        assert_eq!(err.status_code(), StatusCode::NOT_FOUND);
        let err = AppError::NotFound("connexion introuvable".into());
        assert_eq!(err.status_code(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn too_many_requests_is_429() {
        assert_eq!(
            AppError::TooManyRequests("x".into()).status_code(),
            StatusCode::TOO_MANY_REQUESTS
        );
    }

    #[test]
    fn egress_denies_metadata_and_rfc1918_when_private_off() {
        if std::env::var("ALLOW_PRIVATE_EGRESS")
            .map(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
            .unwrap_or(false)
        {
            return;
        }
        assert!(egress::validate_outbound_host("169.254.169.254", 80).is_err());
        assert!(egress::validate_outbound_host("192.168.1.1", 22).is_err());
        assert!(egress::validate_outbound_host("0.0.0.0", 21).is_err());
    }

    #[test]
    fn insecure_defaults_blocked_in_production_env() {
        // Ne mute pas APP_ENV globalement de façon durable : on vérifie la
        // sémantique documentée (prod ⇒ insecure false).
        let prod = matches!(
            std::env::var("APP_ENV")
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str(),
            "production" | "prod" | "staging"
        );
        if prod {
            assert!(!boot_secrets::allow_insecure_defaults());
        }
    }
}
