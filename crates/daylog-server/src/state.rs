use std::{future::Future, path::Path, pin::Pin, sync::Arc};

use daylog_integrations::ai_provider::{
    AiCompletionRequest, AiCompletionResponse, AiProvider, AiProviderConfig, AiProviderError,
    AiVendor,
};
use object_store::{memory::InMemory, ObjectStore};
use sqlx::PgPool;

use crate::{
    mcp_server::McpState,
    pull_and_push::PullAndPushState,
    sales_context::CrmClientConfig,
    voice::{SttError, SttProvider, SttResult},
};

/// Server runtime configuration loaded from environment variables (`.env`).
#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub ai_provider: Option<AiProviderConfig>,
    pub crm_config: Option<CrmClientConfig>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: "0.0.0.0".to_string(),
            port: 8080,
            database_url: "postgres://daylog:daylog@localhost:5432/daylog".to_string(),
            ai_provider: None,
            crm_config: None,
        }
    }
}

impl ServerConfig {
    pub fn from_env() -> Self {
        let host = std::env::var("DAYLOG_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
        let port = std::env::var("DAYLOG_PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8080);
        let database_url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "postgres://daylog:daylog@localhost:5432/daylog".to_string());

        Self {
            host,
            port,
            database_url,
            ai_provider: None,
            crm_config: None,
        }
    }

    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

/// Fallback AI provider returned when no external LLM credentials are configured.
#[derive(Debug, Default)]
pub struct UnconfiguredAiProvider;

impl AiProvider for UnconfiguredAiProvider {
    fn vendor(&self) -> AiVendor {
        AiVendor::OpenAi
    }

    fn model(&self) -> &str {
        "unconfigured"
    }

    fn complete(
        &self,
        _request: AiCompletionRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AiCompletionResponse, AiProviderError>> + Send + '_>>
    {
        Box::pin(async {
            Err(AiProviderError::Unavailable(
                "AI provider is not configured".to_string(),
            ))
        })
    }
}

/// Fallback STT provider returned when no voice transcription credentials are configured.
#[derive(Debug, Default)]
pub struct UnconfiguredSttProvider;

impl SttProvider for UnconfiguredSttProvider {
    fn transcribe<'a>(
        &'a self,
        _temp_audio_path: &'a Path,
        _mime_type: &'a str,
        _language_hint: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<SttResult, SttError>> + Send + 'a>> {
        Box::pin(async {
            Err(SttError::ProviderUnavailable(
                "STT provider is not configured".to_string(),
            ))
        })
    }
}

/// Unified application state shared across all server routers and services.
#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub ai_provider: Arc<dyn AiProvider>,
    pub stt_provider: Arc<dyn SttProvider>,
    pub object_store: Arc<dyn ObjectStore>,
    pub config: ServerConfig,
    pub mcp_state: McpState,
    pub pull_and_push_state: PullAndPushState,
}

impl AppState {
    pub fn new(
        pool: PgPool,
        ai_provider: Arc<dyn AiProvider>,
        stt_provider: Arc<dyn SttProvider>,
        object_store: Arc<dyn ObjectStore>,
        config: ServerConfig,
    ) -> Self {
        Self {
            pool,
            ai_provider,
            stt_provider,
            object_store,
            config,
            mcp_state: McpState::default(),
            pull_and_push_state: PullAndPushState::default(),
        }
    }

    /// Creates a default `AppState` wired to a `PgPool` with safe unconfigured external providers.
    pub fn from_pool(pool: PgPool) -> Self {
        Self::new(
            pool,
            Arc::new(UnconfiguredAiProvider),
            Arc::new(UnconfiguredSttProvider),
            Arc::new(InMemory::new()),
            ServerConfig::default(),
        )
    }

    pub fn with_config(mut self, config: ServerConfig) -> Self {
        self.config = config;
        self
    }

    pub fn with_ai_provider(mut self, ai_provider: Arc<dyn AiProvider>) -> Self {
        self.ai_provider = ai_provider;
        self
    }

    pub fn with_stt_provider(mut self, stt_provider: Arc<dyn SttProvider>) -> Self {
        self.stt_provider = stt_provider;
        self
    }

    pub fn with_object_store(mut self, object_store: Arc<dyn ObjectStore>) -> Self {
        self.object_store = object_store;
        self
    }
}
