use std::collections::HashMap;
use std::time::Duration;

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
    Router,
};
use daylog_server::{
    health::{health_router, readyz_router},
    observability::{
        http_metrics_middleware, metrics_router, record_ai_request, record_diary_save_error,
        set_integration_failed_events, MetricsState, METRICS_AI_REQUESTS_TOTAL,
        METRICS_AI_REQUEST_DURATION_SECONDS, METRICS_DIARY_SAVE_ERRORS_TOTAL,
        METRICS_HTTP_REQUESTS_TOTAL, METRICS_HTTP_REQUEST_DURATION_SECONDS,
        METRICS_INTEGRATION_FAILED_EVENTS_GAUGE,
    },
    state::ServerConfig,
};
use serde_json::Value;
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;

fn metrics_app(bearer_token: Option<String>) -> Router {
    Router::new()
        .merge(health_router())
        .merge(metrics_router(MetricsState::new(bearer_token)))
        .layer(axum::middleware::from_fn(http_metrics_middleware))
}

#[tokio::test]
async fn metrics_endpoint_exposes_core_prometheus_metrics() {
    let app = metrics_app(None);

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

    record_diary_save_error();
    set_integration_failed_events(3.0);
    record_ai_request("ok", 0.25);

    let metrics_res = app
        .oneshot(
            Request::builder()
                .uri("/metrics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(metrics_res.status(), StatusCode::OK);
    let content_type = metrics_res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    assert!(
        content_type.starts_with("text/plain"),
        "expected Prometheus text/plain content type, got {content_type}"
    );

    let body = axum::body::to_bytes(metrics_res.into_body(), 1024 * 256)
        .await
        .unwrap();
    let text = String::from_utf8(body.to_vec()).unwrap();

    for metric_name in [
        METRICS_HTTP_REQUESTS_TOTAL,
        METRICS_HTTP_REQUEST_DURATION_SECONDS,
        METRICS_DIARY_SAVE_ERRORS_TOTAL,
        METRICS_INTEGRATION_FAILED_EVENTS_GAUGE,
        METRICS_AI_REQUESTS_TOTAL,
        METRICS_AI_REQUEST_DURATION_SECONDS,
    ] {
        assert!(
            text.contains(metric_name),
            "expected metric '{metric_name}' in Prometheus output:\n{text}"
        );
    }
}

#[tokio::test]
async fn metrics_endpoint_enforces_bearer_token_when_configured() {
    let app = metrics_app(Some("ops-secret-token-123".to_string()));

    let missing = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/metrics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);

    let wrong = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/metrics")
                .header(header::AUTHORIZATION, "Bearer wrong-token")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);

    let ok = app
        .oneshot(
            Request::builder()
                .uri("/metrics")
                .header(header::AUTHORIZATION, "Bearer ops-secret-token-123")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok.status(), StatusCode::OK);
}

#[tokio::test]
async fn readyz_returns_503_when_database_unreachable() {
    let pool = PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(250))
        .connect_lazy("postgres://daylog:daylog@127.0.0.1:1/daylog")
        .unwrap();

    let app = readyz_router(pool);
    let res = app
        .oneshot(
            Request::builder()
                .uri("/readyz")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = axum::body::to_bytes(res.into_body(), 1024 * 16)
        .await
        .unwrap();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], "unavailable");
    assert_eq!(json["database"], "error");
}

#[test]
fn server_config_redacts_metrics_bearer_token() {
    let map: HashMap<String, String> = [(
        "METRICS_BEARER_TOKEN".to_string(),
        "super-secret-metrics-token".to_string(),
    )]
    .into_iter()
    .collect();
    let cfg = ServerConfig::from_lookup(|k| map.get(k).cloned()).unwrap();
    assert_eq!(
        cfg.metrics_bearer_token.as_deref(),
        Some("super-secret-metrics-token")
    );
    let dbg = format!("{cfg:?}");
    assert!(!dbg.contains("super-secret-metrics-token"));
    assert!(dbg.contains("[REDACTED]"));
}
