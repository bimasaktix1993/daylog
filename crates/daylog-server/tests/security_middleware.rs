use axum::{
    body::Body,
    http::{header, Request, StatusCode},
    routing::post,
    Router,
};
use daylog_server::{
    error::AppError,
    middleware::{
        body_limit_middleware, build_cors_layer, propagate_request_id_layer, rate_limit_middleware,
        set_request_id_layer, sync_error_request_id_middleware, RateLimiters,
        DEFAULT_BODY_LIMIT_BYTES, REQUEST_ID_HEADER,
    },
};
use serde_json::Value;
use tower::ServiceExt;

fn test_app(allowed_origins: Vec<String>) -> Router {
    let limiters = RateLimiters::new(2, 10, 10, 10);
    Router::new()
        .route(
            "/api/v1/auth/login",
            post(|| async { Err::<(), AppError>(AppError::unauthorized("invalid credentials")) }),
        )
        .layer(axum::middleware::from_fn(body_limit_middleware))
        .layer(axum::middleware::from_fn_with_state(
            limiters,
            rate_limit_middleware,
        ))
        .layer(axum::middleware::from_fn(sync_error_request_id_middleware))
        .layer(build_cors_layer(&allowed_origins))
        .layer(propagate_request_id_layer())
        .layer(set_request_id_layer())
}

#[tokio::test]
async fn propagates_request_id_into_header_and_app_error_json() {
    let app = test_app(vec!["https://app.daylog.test".to_string()]);
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .header(REQUEST_ID_HEADER, "req-test-12345")
        .body(Body::from("{}"))
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        res.headers()
            .get(REQUEST_ID_HEADER)
            .and_then(|v| v.to_str().ok()),
        Some("req-test-12345")
    );
    let body = axum::body::to_bytes(res.into_body(), 1024 * 64)
        .await
        .unwrap();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["error"]["request_id"], "req-test-12345");
}

#[tokio::test]
async fn rejects_payload_larger_than_default_body_limit_with_413() {
    let app = test_app(vec![]);
    let oversized = vec![b'a'; DEFAULT_BODY_LIMIT_BYTES + 1];
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(oversized))
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn rate_limits_auth_burst_with_429_and_retry_after() {
    let app = test_app(vec![]);
    let mut saw_429 = false;
    for _ in 0..4 {
        let req = Request::builder()
            .method("POST")
            .uri("/api/v1/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        if res.status() == StatusCode::TOO_MANY_REQUESTS {
            assert!(res.headers().contains_key(header::RETRY_AFTER));
            saw_429 = true;
            break;
        }
    }
    assert!(saw_429, "expected at least one 429 Too Many Requests");
}

#[tokio::test]
async fn cors_allows_listed_origin_and_omits_unlisted_origin() {
    let app = test_app(vec!["https://allowed.daylog.test".to_string()]);

    let allowed = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::ORIGIN, "https://allowed.daylog.test")
        .body(Body::from("{}"))
        .unwrap();
    let res_ok = app.clone().oneshot(allowed).await.unwrap();
    assert_eq!(
        res_ok
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .and_then(|v| v.to_str().ok()),
        Some("https://allowed.daylog.test")
    );

    let denied = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::ORIGIN, "https://evil.example.com")
        .body(Body::from("{}"))
        .unwrap();
    let res_denied = app.oneshot(denied).await.unwrap();
    assert!(res_denied
        .headers()
        .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .is_none());
}
