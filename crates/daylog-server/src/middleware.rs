use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use axum::{
    body::{to_bytes, Body},
    extract::{ConnectInfo, Request},
    http::{header, HeaderName, HeaderValue, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use tower_governor::{
    governor::GovernorConfigBuilder,
    key_extractor::{KeyExtractor, SmartIpKeyExtractor},
    GovernorError,
};
use tower_http::{
    classify::{ServerErrorsAsFailures, SharedClassifier},
    cors::{AllowOrigin, CorsLayer},
    limit::RequestBodyLimitLayer,
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    trace::TraceLayer,
};
use tracing::info_span;
use uuid::Uuid;

use crate::error::{ErrorBody, ErrorEnvelope};

/// Standard request correlation header propagated through tracing spans and JSON errors.
pub const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");

/// Default maximum request body size for JSON APIs (2 MiB).
pub const DEFAULT_BODY_LIMIT_BYTES: usize = 2 * 1024 * 1024;

/// Maximum request body size for attachment and voice audio upload endpoints (10 MiB).
pub const UPLOAD_BODY_LIMIT_BYTES: usize = 10 * 1024 * 1024;

/// Builds `SetRequestIdLayer` generating UUIDv4 values for missing `x-request-id` headers.
pub fn set_request_id_layer() -> SetRequestIdLayer<MakeRequestUuid> {
    SetRequestIdLayer::new(REQUEST_ID_HEADER, MakeRequestUuid)
}

/// Builds `PropagateRequestIdLayer` echoing `x-request-id` onto every HTTP response.
pub fn propagate_request_id_layer() -> PropagateRequestIdLayer {
    PropagateRequestIdLayer::new(REQUEST_ID_HEADER)
}

/// Builds `TraceLayer` attaching `request_id`, HTTP method, and URI to request spans.
pub fn http_trace_layer() -> TraceLayer<
    SharedClassifier<ServerErrorsAsFailures>,
    impl Fn(&Request<Body>) -> tracing::Span + Clone,
> {
    TraceLayer::new_for_http().make_span_with(|req: &Request<Body>| {
        let request_id = req
            .headers()
            .get(&REQUEST_ID_HEADER)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("-");
        info_span!(
            "http_request",
            request_id = %request_id,
            method = %req.method(),
            uri = %req.uri().path(),
        )
    })
}

/// Builds a strict CORS layer from `CORS_ALLOWED_ORIGINS`.
/// When the list is empty, cross-origin requests are denied (no `Access-Control-Allow-Origin`).
pub fn build_cors_layer(allowed_origins: &[String]) -> CorsLayer {
    let parsed: Vec<HeaderValue> = allowed_origins
        .iter()
        .filter_map(|origin| HeaderValue::from_str(origin.trim()).ok())
        .collect();

    let origin_policy = if parsed.is_empty() {
        AllowOrigin::list(Vec::<HeaderValue>::new())
    } else {
        AllowOrigin::list(parsed)
    };

    CorsLayer::new()
        .allow_origin(origin_policy)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::ACCEPT,
            REQUEST_ID_HEADER,
        ])
        .expose_headers([REQUEST_ID_HEADER, header::RETRY_AFTER])
}

/// Default 2 MiB JSON body limit layer.
pub fn default_body_limit_layer() -> RequestBodyLimitLayer {
    RequestBodyLimitLayer::new(DEFAULT_BODY_LIMIT_BYTES)
}

/// Fallback-safe IP key extractor supporting reverse proxies and `tower::ServiceExt::oneshot`.
#[derive(Clone, Debug, Default)]
pub struct ClientIpKeyExtractor;

impl KeyExtractor for ClientIpKeyExtractor {
    type Key = IpAddr;

    fn extract<T>(&self, req: &Request<T>) -> Result<Self::Key, GovernorError> {
        if let Ok(ip) = SmartIpKeyExtractor.extract(req) {
            return Ok(ip);
        }
        if let Some(ConnectInfo(addr)) = req.extensions().get::<ConnectInfo<SocketAddr>>() {
            return Ok(addr.ip());
        }
        Ok(IpAddr::V4(Ipv4Addr::LOCALHOST))
    }
}

type GroupLimiter = Arc<
    tower_governor::governor::GovernorConfig<
        ClientIpKeyExtractor,
        governor::middleware::NoOpMiddleware<governor::clock::QuantaInstant>,
    >,
>;

/// Per-route-group rate limiters backed by `tower_governor`.
#[derive(Clone)]
pub struct RateLimiters {
    pub auth: GroupLimiter,
    pub integrations: GroupLimiter,
    pub ai: GroupLimiter,
    pub mcp: GroupLimiter,
}

impl Default for RateLimiters {
    fn default() -> Self {
        Self::new(10, 60, 30, 60)
    }
}

impl RateLimiters {
    pub fn new(auth_burst: u32, integrations_burst: u32, ai_burst: u32, mcp_burst: u32) -> Self {
        Self {
            auth: build_limiter(Duration::from_secs(6), auth_burst),
            integrations: build_limiter(Duration::from_secs(1), integrations_burst),
            ai: build_limiter(Duration::from_secs(2), ai_burst),
            mcp: build_limiter(Duration::from_secs(1), mcp_burst),
        }
    }

    fn select(&self, path: &str) -> Option<&GroupLimiter> {
        if path.starts_with("/api/v1/auth/") || path == "/api/v1/auth" {
            Some(&self.auth)
        } else if path.starts_with("/api/v1/integrations/") || path == "/api/v1/integrations" {
            Some(&self.integrations)
        } else if path.starts_with("/api/v1/ai/") || path == "/api/v1/ai" {
            Some(&self.ai)
        } else if path.starts_with("/mcp/") || path == "/mcp" || path.starts_with("/api/v1/mcp/") {
            Some(&self.mcp)
        } else {
            None
        }
    }
}

fn build_limiter(per_token: Duration, burst_size: u32) -> GroupLimiter {
    let config = GovernorConfigBuilder::default()
        .period(per_token)
        .burst_size(burst_size.max(1))
        .key_extractor(ClientIpKeyExtractor)
        .finish()
        .unwrap_or_else(|| {
            GovernorConfigBuilder::default()
                .per_second(1)
                .burst_size(10)
                .key_extractor(ClientIpKeyExtractor)
                .finish()
                .expect("static governor config must be valid")
        });
    Arc::new(config)
}

/// Checks route-group `tower_governor` rate limits, returning `429 Too Many Requests` + `Retry-After`.
pub async fn rate_limit_middleware(
    axum::extract::State(limiters): axum::extract::State<RateLimiters>,
    req: Request,
    next: Next,
) -> Response {
    let request_id = req
        .headers()
        .get(&REQUEST_ID_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    if let Some(limiter_cfg) = limiters.select(req.uri().path()) {
        if let Ok(key) = ClientIpKeyExtractor.extract(&req) {
            if let Err(not_until) = limiter_cfg.limiter().check_key(&key) {
                let wait_secs = not_until
                    .wait_time_from(governor::clock::Clock::now(
                        &governor::clock::DefaultClock::default(),
                    ))
                    .as_secs()
                    .max(1);
                let envelope = ErrorEnvelope {
                    error: ErrorBody {
                        code: "too_many_requests".to_string(),
                        message: "Rate limit exceeded. Please retry later.".to_string(),
                        request_id: request_id.clone(),
                    },
                };
                let mut res = (StatusCode::TOO_MANY_REQUESTS, Json(envelope)).into_response();
                if let Ok(v) = HeaderValue::from_str(&wait_secs.to_string()) {
                    res.headers_mut().insert(header::RETRY_AFTER, v);
                }
                if let Ok(v) = HeaderValue::from_str(&request_id) {
                    res.headers_mut().insert(REQUEST_ID_HEADER, v);
                }
                return res;
            }
        }
    }

    next.run(req).await
}

/// Enforces 2 MiB limit for JSON APIs and 10 MiB limit for attachment/audio upload endpoints.
pub async fn body_limit_middleware(req: Request, next: Next) -> Response {
    let path = req.uri().path();
    let limit = if path.starts_with("/api/v1/voice/")
        || (path.starts_with("/api/v1/diaries/") && path.contains("/attachments"))
    {
        UPLOAD_BODY_LIMIT_BYTES
    } else {
        DEFAULT_BODY_LIMIT_BYTES
    };

    let content_length = req
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<usize>().ok());

    if let Some(len) = content_length {
        if len > limit {
            return payload_too_large_response(&req, limit);
        }
    }

    let (parts, body) = req.into_parts();
    match to_bytes(body, limit).await {
        Ok(bytes) => {
            let req = Request::from_parts(parts, Body::from(bytes));
            next.run(req).await
        }
        Err(_) => {
            let req_id = parts
                .headers
                .get(&REQUEST_ID_HEADER)
                .and_then(|v| v.to_str().ok())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let envelope = ErrorEnvelope {
                error: ErrorBody {
                    code: "payload_too_large".to_string(),
                    message: format!("Request body exceeds maximum limit of {limit} bytes"),
                    request_id: req_id.clone(),
                },
            };
            let mut res = (StatusCode::PAYLOAD_TOO_LARGE, Json(envelope)).into_response();
            if let Ok(v) = HeaderValue::from_str(&req_id) {
                res.headers_mut().insert(REQUEST_ID_HEADER, v);
            }
            res
        }
    }
}

fn payload_too_large_response(req: &Request, limit: usize) -> Response {
    let req_id = req
        .headers()
        .get(&REQUEST_ID_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let envelope = ErrorEnvelope {
        error: ErrorBody {
            code: "payload_too_large".to_string(),
            message: format!("Request body exceeds maximum limit of {limit} bytes"),
            request_id: req_id.clone(),
        },
    };
    let mut res = (StatusCode::PAYLOAD_TOO_LARGE, Json(envelope)).into_response();
    if let Ok(v) = HeaderValue::from_str(&req_id) {
        res.headers_mut().insert(REQUEST_ID_HEADER, v);
    }
    res
}

/// Ensures error JSON envelopes carry the exact `x-request-id` header value.
pub async fn sync_error_request_id_middleware(req: Request, next: Next) -> Response {
    let req_id = req
        .headers()
        .get(&REQUEST_ID_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let res = next.run(req).await;
    let is_error = res.status().is_client_error() || res.status().is_server_error();
    let is_json = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|ct| ct.contains("application/json"))
        .unwrap_or(false);

    if !is_error || !is_json {
        return res;
    }

    let (parts, body) = res.into_parts();
    let Ok(bytes) = to_bytes(body, 1024 * 1024).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(&bytes) {
        if let Some(err_obj) = value.get_mut("error").and_then(|v| v.as_object_mut()) {
            err_obj.insert("request_id".to_string(), serde_json::Value::String(req_id));
            if let Ok(updated) = serde_json::to_vec(&value) {
                let mut res = Response::from_parts(parts, Body::from(updated));
                res.headers_mut().remove(header::CONTENT_LENGTH);
                return res;
            }
        }
    }
    Response::from_parts(parts, Body::from(bytes))
}
