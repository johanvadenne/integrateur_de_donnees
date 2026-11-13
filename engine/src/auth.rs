//! Auth gRPC partagée API↔engine (FT-09) : metadata `x-engine-token`.

use tonic::{Request, Status};

pub const META_TOKEN: &str = "x-engine-token";

pub fn check_request_token<T>(req: &Request<T>, expected: &str) -> Result<(), Status> {
    if expected.is_empty() {
        return Err(Status::failed_precondition(
            "ENGINE_AUTH_TOKEN non configuré côté engine",
        ));
    }
    let token = req
        .metadata()
        .get(META_TOKEN)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if token != expected {
        return Err(Status::unauthenticated(
            "engine : token manquant ou invalide",
        ));
    }
    Ok(())
}
