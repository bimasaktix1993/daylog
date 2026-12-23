use std::{sync::OnceLock, time::Instant};

use axum::{
    body::Body,
    extract::{MatchedPath, State},
    http::{header, HeaderMap, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use metrics::{counter, describe_counter, describe_gauge, describe_histogram, gauge, histogram};
use metrics_exporter_prometheus::{Matcher, PrometheusBuilder, PrometheusHandle};

pub const METRICS_HTTP_REQUESTS_TOTAL: &str = "http_requests_total";
pub const METRICS_HTTP_REQUEST_DURATION_SECONDS: &str = "http_request_duration_seconds";
pub const METRICS_DIARY_SAVE_ERRORS_TOTAL: &str = "diary_save_errors_total";
pub const METRICS_INTEGRATION_FAILED_EVENTS_GAUGE: &str = "integration_failed_events_gauge";
pub const METRICS_AI_REQUESTS_TOTAL: &str = "ai_requests_total";
pub const METRICS_AI_REQUEST_DURATION_SECONDS: &str = "ai_request_duration_seconds";

const DEFAULT_LATENCY_BUCKETS: &[f64] = &[
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
];

static PROMETHEUS_HANDLE: OnceLock<PrometheusHandle> = OnceLock::new();

/// Shared state for the `/metrics` Prometheus scrape endpoint.
#[derive(Clone)]
pub struct MetricsState {
    handle: PrometheusHandle,
    bearer_token: Option<String>,
}

impl MetricsState {
    pub fn new(bearer_token: Option<String>) -> Self {
        let handle = init_prometheus_recorder();
        Self {
            handle,
            bearer_token,
        }
    }

    pub fn render(&self) -> String {
        self.handle.render()
    }
}

/// Initializes (once per process) the global Prometheus metrics recorder and registers core metrics.
pub fn init_prometheus_recorder() -> PrometheusHandle {
    let handle = PROMETHEUS_HANDLE
        .get_or_init(|| {
            let builder = PrometheusBuilder::new()
                .set_buckets_for_metric(
                    Matcher::Full(METRICS_HTTP_REQUEST_DURATION_SECONDS.to_string()),
                    DEFAULT_LATENCY_BUCKETS,
                )
                .unwrap_or_else(|_| PrometheusBuilder::new())
                .set_buckets_for_metric(
                    Matcher::Full(METRICS_AI_REQUEST_DURATION_SECONDS.to_string()),
                    DEFAULT_LATENCY_BUCKETS,
                )
                .unwrap_or_else(|_| PrometheusBuilder::new());

            match builder.install_recorder() {
                Ok(h) => h,
                Err(_) => PrometheusBuilder::new().build_recorder().handle(),
            }
        })
        .clone();

    register_core_metrics();
    handle
}

/// Describes and seeds zero-value samples for all required core Daylog metrics.
pub fn register_core_metrics() {
    describe_counter!(
        METRICS_HTTP_REQUESTS_TOTAL,
        "Total HTTP requests handled by Daylog server"
    );
    describe_histogram!(
        METRICS_HTTP_REQUEST_DURATION_SECONDS,
        "HTTP request latency distribution in seconds (for P95/P99 SLO tracking)"
    );
    describe_counter!(
        METRICS_DIARY_SAVE_ERRORS_TOTAL,
        "Total diary save/publish errors"
    );
    describe_gauge!(
        METRICS_INTEGRATION_FAILED_EVENTS_GAUGE,
        "Current count of failed integration events awaiting retry or inspection"
    );
    describe_counter!(
        METRICS_AI_REQUESTS_TOTAL,
        "Total AI gateway requests processed"
    );
    describe_histogram!(
        METRICS_AI_REQUEST_DURATION_SECONDS,
        "AI gateway request latency distribution in seconds"
    );

    counter!(METRICS_DIARY_SAVE_ERRORS_TOTAL).absolute(0);
    gauge!(METRICS_INTEGRATION_FAILED_EVENTS_GAUGE).set(0.0);
    counter!(METRICS_AI_REQUESTS_TOTAL, "status" => "ok").increment(0);
    counter!(METRICS_AI_REQUESTS_TOTAL, "status" => "error").increment(0);
    histogram!(METRICS_AI_REQUEST_DURATION_SECONDS).record(0.0);
}

/// Records an HTTP request count and duration sample.
pub fn record_http_request(method: &str, path: &str, status: u16, duration_secs: f64) {
    let status_str = status.to_string();
    counter!(
        METRICS_HTTP_REQUESTS_TOTAL,
        "method" => method.to_string(),
        "path" => path.to_string(),
        "status" => status_str.clone()
    )
    .increment(1);
    histogram!(
        METRICS_HTTP_REQUEST_DURATION_SECONDS,
        "method" => method.to_string(),
        "path" => path.to_string(),
        "status" => status_str
    )
    .record(duration_secs);
}

/// Increments the diary save/publish error counter.
pub fn record_diary_save_error() {
    counter!(METRICS_DIARY_SAVE_ERRORS_TOTAL).increment(1);
}

/// Updates the gauge for failed integration events.
pub fn set_integration_failed_events(count: f64) {
    gauge!(METRICS_INTEGRATION_FAILED_EVENTS_GAUGE).set(count);
}

/// Records an AI gateway request count and latency sample.
pub fn record_ai_request(status: &'static str, duration_secs: f64) {
    counter!(METRICS_AI_REQUESTS_TOTAL, "status" => status).increment(1);
    histogram!(METRICS_AI_REQUEST_DURATION_SECONDS, "status" => status).record(duration_secs);
}

/// Axum middleware recording `http_requests_total` and `http_request_duration_seconds`.
pub async fn http_metrics_middleware(req: Request<Body>, next: Next) -> Response {
    let method = req.method().as_str().to_string();
    let path = req
        .extensions()
        .get::<MatchedPath>()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| req.uri().path().to_string());

    if path == "/metrics" {
        return next.run(req).await;
    }

    let started = Instant::now();
    let response = next.run(req).await;
    let duration_secs = started.elapsed().as_secs_f64();
    record_http_request(&method, &path, response.status().as_u16(), duration_secs);
    response
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn is_authorized_metrics_request(headers: &HeaderMap, expected_token: Option<&str>) -> bool {
    let Some(expected) = expected_token else {
        return true;
    };
    let Some(auth_value) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let Some(provided) = auth_value.strip_prefix("Bearer ") else {
        return false;
    };
    constant_time_eq(provided.trim().as_bytes(), expected.as_bytes())
}

async fn metrics_handler(State(state): State<MetricsState>, headers: HeaderMap) -> Response {
    if !is_authorized_metrics_request(&headers, state.bearer_token.as_deref()) {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer")],
            "unauthorized",
        )
            .into_response();
    }

    (
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        state.render(),
    )
        .into_response()
}

/// Returns a router exposing `GET /metrics` in Prometheus text exposition format.
pub fn metrics_router(state: MetricsState) -> Router {
    Router::new()
        .route("/metrics", get(metrics_handler))
        .with_state(state)
}
