//! Extracteur Actix `AuthUser` (T-022) : valide le JWT du header
//! `Authorization: Bearer …` et injecte les claims dans le handler.

use actix_web::{dev::Payload, web, FromRequest, HttpRequest};

use crate::auth::jwt::{self, Claims};
use crate::errors::AppError;
use crate::AppState;

/// À utiliser comme paramètre de handler : `async fn me(user: AuthUser, …)`.
pub struct AuthUser(pub Claims);

impl FromRequest for AuthUser {
    type Error = AppError;
    type Future = std::future::Ready<Result<Self, Self::Error>>;

    fn from_request(req: &HttpRequest, _payload: &mut Payload) -> Self::Future {
        std::future::ready(extract(req))
    }
}

fn extract(req: &HttpRequest) -> Result<AuthUser, AppError> {
    let state = req
        .app_data::<web::Data<AppState>>()
        .ok_or_else(|| AppError::Internal(anyhow::anyhow!("état applicatif manquant")))?;
    let header = req
        .headers()
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .ok_or(AppError::Unauthorized)?;
    let token = header
        .strip_prefix("Bearer ")
        .ok_or(AppError::Unauthorized)?;
    let claims = jwt::verify(&state.config.jwt_secret, token)?;
    Ok(AuthUser(claims))
}
