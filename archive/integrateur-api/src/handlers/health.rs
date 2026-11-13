use actix_web::{web, HttpResponse};
use serde_json::json;

use crate::AppState;

/// GET /api/health — état de l'API, de la BDD et du moteur (T-010).
pub async fn health(state: web::Data<AppState>) -> HttpResponse {
    let db_ok = match &state.db {
        Some(pool) => sqlx::query("SELECT 1").execute(pool).await.is_ok(),
        None => false,
    };

    // Callers: GET /api/health. Pas de schéma. Instruction: « ok tu peux maintenant continuer ».
    let engine = match crate::grpc::engine_health(
        &state.config.engine_grpc_url,
        state.config.engine_grpc_token.as_deref(),
    )
    .await
    {
        Ok(h) => json!({
            "healthy": h.healthy,
            "version": h.engine_version,
            "wasmtime": h.wasmtime_version,
            "running_executions": h.running_executions,
        }),
        Err(e) => json!({ "healthy": false, "error": e.to_string() }),
    };

    HttpResponse::Ok().json(json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
        "database": { "connected": db_ok },
        "engine": engine,
    }))
}
