use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    response::IntoResponse,
};
use daylog_server::{
    error::{AppError, ErrorEnvelope},
    router::build_app,
    state::AppState,
};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;

#[tokio::test]
async fn app_error_maps_all_status_codes_and_redacts_internal_details() {
    let cases = [
        (
            AppError::bad_request("invalid field"),
            StatusCode::BAD_REQUEST,
            "bad_request",
            "invalid field",
        ),
        (
            AppError::unauthorized("missing token"),
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "missing token",
        ),
        (
            AppError::forbidden("denied"),
            StatusCode::FORBIDDEN,
            "forbidden",
            "denied",
        ),
        (
            AppError::not_found("missing item"),
            StatusCode::NOT_FOUND,
            "not_found",
            "missing item",
        ),
        (
            AppError::conflict("version mismatch"),
            StatusCode::CONFLICT,
            "conflict",
            "version mismatch",
        ),
        (
            AppError::unprocessable_entity("bad payload"),
            StatusCode::UNPROCESSABLE_ENTITY,
            "unprocessable_entity",
            "bad payload",
        ),
        (
            AppError::locked("entry locked"),
            StatusCode::LOCKED,
            "locked",
            "entry locked",
        ),
        (
            AppError::too_many_requests("rate limited"),
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_requests",
            "rate limited",
        ),
        (
            AppError::service_unavailable("provider down"),
            StatusCode::SERVICE_UNAVAILABLE,
            "service_unavailable",
            "provider down",
        ),
        (
            AppError::internal("SELECT * FROM users WHERE secret_key = 'leak'"),
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error",
            "Internal server error",
        ),
    ];

    for (err, expected_status, expected_code, expected_msg) in cases {
        let resp = err.with_request_id("req-test-123").into_response();
        assert_eq!(resp.status(), expected_status);
        let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let envelope: ErrorEnvelope = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(envelope.error.code, expected_code);
        assert_eq!(envelope.error.message, expected_msg);
        assert_eq!(envelope.error.request_id, "req-test-123");
        let raw = String::from_utf8_lossy(&bytes);
        assert!(!raw.contains("SELECT * FROM users"));
        assert!(!raw.contains("secret_key"));
    }
}

#[tokio::test]
async fn build_app_mounts_all_routes_without_conflicts_and_attaches_request_id() {
    let pool = PgPoolOptions::new()
        .connect_lazy("postgres://daylog:daylog@127.0.0.1:5432/daylog")
        .unwrap();
    let app = build_app(AppState::from_pool(pool));

    // /healthz responds 200 OK with x-request-id
    let health_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/healthz")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health_res.status(), StatusCode::OK);
    assert!(health_res.headers().contains_key("x-request-id"));

    // /api/v1/openapi.json responds 200 OK and echoes custom x-request-id
    let openapi_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/openapi.json")
                .header("x-request-id", "custom-req-42")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(openapi_res.status(), StatusCode::OK);
    assert_eq!(
        openapi_res
            .headers()
            .get("x-request-id")
            .and_then(|v| v.to_str().ok()),
        Some("custom-req-42")
    );
    let body = to_bytes(openapi_res.into_body(), usize::MAX).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["info"]["title"], "Daylog Unified API");

    // Verify major module route prefixes are mounted (not 404)
    let mcp_tools_res = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/mcp/tools")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_ne!(mcp_tools_res.status(), StatusCode::NOT_FOUND);
}
