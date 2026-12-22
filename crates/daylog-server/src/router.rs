use axum::{
    extract::Request,
    http::{HeaderName, HeaderValue},
    middleware::{self, Next},
    response::Response,
    routing::get,
    Json, Router,
};
use utoipa::OpenApi;
use uuid::Uuid;

use crate::{
    admin::{admin_router, AdminService},
    ai_gateway::{ai_gateway_router, AiGatewayConfig, AiGatewayService},
    ai_phase2::{ai_phase2_router, AiPhase2Config, AiPhase2Service},
    comparator::build_comparator_router,
    dashboard::{dashboard_router, DashboardService},
    diary::diary_router,
    error::{ErrorBody, ErrorEnvelope},
    external_idp::{external_idp_router, ExternalIdpService},
    health::health_router,
    integrations_api::build_integration_router,
    mcp_server::{mcp_router, McpService},
    notifications::{notifications_router, NotificationService},
    pull_and_push::pull_and_push_router,
    sales_context::build_sales_context_router,
    search::build_search_router,
    semantic_search::{semantic_search_router, SemanticSearchService},
    standalone_auth::{standalone_auth_router, StandaloneAuthService},
    state::AppState,
    voice::{voice_router, VoiceConfig, VoiceService},
};

static REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");

/// Combined OpenAPI 3.1 metadata for the unified Daylog server.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Daylog Unified API",
        version = "1.0.0",
        description = "Unified API surface for Daylog server modules (/healthz, /api/v1/*, /api/v1/mcp/*)."
    ),
    components(schemas(ErrorEnvelope, ErrorBody))
)]
pub struct DaylogOpenApi;

async fn request_id_middleware(mut req: Request, next: Next) -> Response {
    let request_id = req
        .headers()
        .get(&REQUEST_ID_HEADER)
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.trim().is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    if let Ok(val) = HeaderValue::from_str(&request_id) {
        req.headers_mut().insert(REQUEST_ID_HEADER.clone(), val);
    }

    let mut res = next.run(req).await;
    if let Ok(val) = HeaderValue::from_str(&request_id) {
        res.headers_mut().insert(REQUEST_ID_HEADER.clone(), val);
    }
    res
}

async fn openapi_json_handler() -> Json<utoipa::openapi::OpenApi> {
    Json(DaylogOpenApi::openapi())
}

/// Assembles the unified Axum application router from a shared `AppState`.
pub fn build_app(state: AppState) -> Router {
    let pool = state.pool;
    let ai_provider = state.ai_provider;
    let stt_provider = state.stt_provider;
    let crm_config = state.config.crm_config;
    let mcp_state = state.mcp_state;
    let pull_and_push_state = state.pull_and_push_state;

    Router::new()
        .route("/api/v1/openapi.json", get(openapi_json_handler))
        .merge(health_router())
        .merge(admin_router(AdminService::new(pool.clone())))
        .merge(ai_gateway_router(AiGatewayService::new(
            pool.clone(),
            ai_provider.clone(),
            AiGatewayConfig::default(),
        )))
        .merge(ai_phase2_router(AiPhase2Service::new(
            pool.clone(),
            ai_provider,
            AiPhase2Config::default(),
        )))
        .merge(build_comparator_router(pool.clone()))
        .merge(dashboard_router(DashboardService::new(pool.clone())))
        .merge(diary_router(pool.clone()))
        .merge(external_idp_router(ExternalIdpService::new(pool.clone())))
        .merge(build_integration_router(pool.clone()))
        .merge(mcp_router(McpService::new(mcp_state)))
        .merge(notifications_router(NotificationService::new(
            pool.clone(),
            None,
        )))
        .merge(pull_and_push_router(pull_and_push_state))
        .merge(build_sales_context_router(pool.clone(), crm_config))
        .merge(build_search_router(pool.clone()))
        .merge(semantic_search_router(SemanticSearchService::new(
            pool.clone(),
        )))
        .merge(standalone_auth_router(StandaloneAuthService::new(pool)))
        .merge(voice_router(VoiceService::new(
            stt_provider,
            VoiceConfig::default(),
        )))
        .layer(middleware::from_fn(request_id_middleware))
}
