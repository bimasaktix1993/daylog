use axum::{extract::State, http::StatusCode, routing::get, Json, Router};
use serde_json::json;
use sqlx::PgPool;

async fn healthz_handler() -> (StatusCode, Json<serde_json::Value>) {
    (StatusCode::OK, Json(json!({ "status": "ok" })))
}

async fn readyz_handler(State(pool): State<PgPool>) -> (StatusCode, Json<serde_json::Value>) {
    match sqlx::query_scalar!(r#"SELECT 1 AS "ok!""#)
        .fetch_one(&pool)
        .await
    {
        Ok(_) => (
            StatusCode::OK,
            Json(json!({ "status": "ready", "database": "ok" })),
        ),
        Err(err) => {
            tracing::warn!(error = %err, "readiness probe failed: database unreachable");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "status": "unavailable", "database": "error" })),
            )
        }
    }
}

/// Returns a lightweight health-check router exposing `GET /healthz`.
pub fn health_router() -> Router {
    Router::new().route("/healthz", get(healthz_handler))
}

/// Returns a readiness-check router exposing `GET /readyz` backed by PostgreSQL (`SELECT 1`).
pub fn readyz_router(pool: PgPool) -> Router {
    Router::new()
        .route("/readyz", get(readyz_handler))
        .with_state(pool)
}
