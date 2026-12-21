use axum::{http::StatusCode, routing::get, Json, Router};
use serde_json::json;

async fn healthz_handler() -> (StatusCode, Json<serde_json::Value>) {
    (StatusCode::OK, Json(json!({ "status": "ok" })))
}

/// Returns a lightweight health-check router exposing `GET /healthz`.
pub fn health_router() -> Router {
    Router::new().route("/healthz", get(healthz_handler))
}
