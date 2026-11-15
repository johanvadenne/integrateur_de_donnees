//! Presets SaaS REST (FT-41) — catalogue figé pour préremplir connexions http.

use actix_web::HttpResponse;
use serde_json::Value;

use crate::error::AppError;

const CATALOG: &str = include_str!("../presets/http_saas.json");

pub async fn list_http_presets() -> Result<HttpResponse, AppError> {
    let items: Value = serde_json::from_str(CATALOG).map_err(|_| AppError::Internal)?;
    Ok(HttpResponse::Ok().json(serde_json::json!({ "presets": items })))
}
