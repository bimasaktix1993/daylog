use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::str::FromStr;
use std::time::Duration;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiVendor {
    Gemini,
    Claude,
    OpenAi,
    Vllm,
}

impl AiVendor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gemini => "gemini",
            Self::Claude => "claude",
            Self::OpenAi => "openai",
            Self::Vllm => "vllm",
        }
    }
}

impl FromStr for AiVendor {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "gemini" => Ok(Self::Gemini),
            "claude" => Ok(Self::Claude),
            "openai" => Ok(Self::OpenAi),
            "vllm" => Ok(Self::Vllm),
            other => Err(format!("expected openai|gemini|claude|vllm, got '{other}'")),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AiCompletionRequest {
    pub system_prompt: String,
    pub user_prompt: String,
    pub max_tokens: u32,
    pub temperature: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiCompletionResponse {
    pub content: String,
    pub model: String,
    pub prompt_tokens: i32,
    pub completion_tokens: i32,
}

#[derive(Debug, Error)]
pub enum AiProviderError {
    #[error("AI provider unavailable: {0}")]
    Unavailable(String),
    #[error("AI provider timeout")]
    Timeout,
    #[error("AI provider returned invalid response: {0}")]
    BadResponse(String),
}

pub trait AiProvider: Send + Sync + 'static {
    fn vendor(&self) -> AiVendor;
    fn model(&self) -> &str;
    fn complete(
        &self,
        request: AiCompletionRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AiCompletionResponse, AiProviderError>> + Send + '_>>;
}

#[derive(Clone)]
pub struct AiProviderConfig {
    pub vendor: AiVendor,
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    pub timeout_secs: u64,
}

impl fmt::Debug for AiProviderConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AiProviderConfig")
            .field("vendor", &self.vendor)
            .field("base_url", &self.base_url)
            .field(
                "api_key",
                &self
                    .api_key
                    .as_ref()
                    .map(|_| "[REDACTED]")
                    .unwrap_or("None"),
            )
            .field("model", &self.model)
            .field("timeout_secs", &self.timeout_secs)
            .finish()
    }
}

#[derive(Clone)]
pub struct HttpAiProvider {
    client: Client,
    config: AiProviderConfig,
}

impl HttpAiProvider {
    pub fn new(config: AiProviderConfig) -> Result<Self, AiProviderError> {
        let client = Client::builder()
            .timeout(Duration::from_secs(config.timeout_secs.max(1)))
            .build()
            .map_err(|e| AiProviderError::Unavailable(e.to_string()))?;
        Ok(Self { client, config })
    }

    fn endpoint_url(&self) -> String {
        let base = self.config.base_url.trim_end_matches('/');
        match self.config.vendor {
            AiVendor::Gemini => {
                format!("{base}/v1beta/models/{}:generateContent", self.config.model)
            }
            AiVendor::Claude => format!("{base}/v1/messages"),
            AiVendor::OpenAi | AiVendor::Vllm => format!("{base}/v1/chat/completions"),
        }
    }

    fn build_payload(&self, req: &AiCompletionRequest) -> Value {
        match self.config.vendor {
            AiVendor::Gemini => json!({
                "system_instruction": {
                    "parts": [{ "text": req.system_prompt }]
                },
                "contents": [{
                    "role": "user",
                    "parts": [{ "text": req.user_prompt }]
                }],
                "generationConfig": {
                    "maxOutputTokens": req.max_tokens,
                    "temperature": req.temperature
                }
            }),
            AiVendor::Claude => json!({
                "model": self.config.model,
                "max_tokens": req.max_tokens,
                "temperature": req.temperature,
                "system": req.system_prompt,
                "messages": [{
                    "role": "user",
                    "content": req.user_prompt
                }]
            }),
            AiVendor::OpenAi | AiVendor::Vllm => json!({
                "model": self.config.model,
                "max_tokens": req.max_tokens,
                "temperature": req.temperature,
                "messages": [
                    { "role": "system", "content": req.system_prompt },
                    { "role": "user", "content": req.user_prompt }
                ]
            }),
        }
    }

    fn parse_response(&self, body: &Value) -> Result<AiCompletionResponse, AiProviderError> {
        match self.config.vendor {
            AiVendor::Gemini => {
                let content = body["candidates"][0]["content"]["parts"][0]["text"]
                    .as_str()
                    .ok_or_else(|| AiProviderError::BadResponse("missing Gemini text".to_string()))?
                    .to_string();
                let prompt_tokens = body["usageMetadata"]["promptTokenCount"]
                    .as_i64()
                    .unwrap_or(0) as i32;
                let completion_tokens = body["usageMetadata"]["candidatesTokenCount"]
                    .as_i64()
                    .unwrap_or(0) as i32;
                Ok(AiCompletionResponse {
                    content,
                    model: self.config.model.clone(),
                    prompt_tokens,
                    completion_tokens,
                })
            }
            AiVendor::Claude => {
                let content = body["content"][0]["text"]
                    .as_str()
                    .ok_or_else(|| AiProviderError::BadResponse("missing Claude text".to_string()))?
                    .to_string();
                let prompt_tokens = body["usage"]["input_tokens"].as_i64().unwrap_or(0) as i32;
                let completion_tokens = body["usage"]["output_tokens"].as_i64().unwrap_or(0) as i32;
                Ok(AiCompletionResponse {
                    content,
                    model: self.config.model.clone(),
                    prompt_tokens,
                    completion_tokens,
                })
            }
            AiVendor::OpenAi | AiVendor::Vllm => {
                let content = body["choices"][0]["message"]["content"]
                    .as_str()
                    .ok_or_else(|| {
                        AiProviderError::BadResponse("missing OpenAI/vLLM message text".to_string())
                    })?
                    .to_string();
                let prompt_tokens = body["usage"]["prompt_tokens"].as_i64().unwrap_or(0) as i32;
                let completion_tokens =
                    body["usage"]["completion_tokens"].as_i64().unwrap_or(0) as i32;
                Ok(AiCompletionResponse {
                    content,
                    model: self.config.model.clone(),
                    prompt_tokens,
                    completion_tokens,
                })
            }
        }
    }
}

impl AiProvider for HttpAiProvider {
    fn vendor(&self) -> AiVendor {
        self.config.vendor
    }

    fn model(&self) -> &str {
        &self.config.model
    }

    fn complete(
        &self,
        request: AiCompletionRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AiCompletionResponse, AiProviderError>> + Send + '_>>
    {
        Box::pin(async move {
            let url = self.endpoint_url();
            let mut req_builder = self.client.post(&url).json(&self.build_payload(&request));

            if let Some(api_key) = &self.config.api_key {
                req_builder = match self.config.vendor {
                    AiVendor::Gemini => req_builder.header("x-goog-api-key", api_key),
                    AiVendor::Claude => req_builder
                        .header("x-api-key", api_key)
                        .header("anthropic-version", "2023-06-01"),
                    AiVendor::OpenAi | AiVendor::Vllm => req_builder.bearer_auth(api_key),
                };
            }

            let resp = req_builder.send().await.map_err(|err| {
                if err.is_timeout() {
                    AiProviderError::Timeout
                } else {
                    AiProviderError::Unavailable(err.to_string())
                }
            })?;

            if !resp.status().is_success() {
                return Err(AiProviderError::Unavailable(format!(
                    "HTTP {}",
                    resp.status()
                )));
            }

            let body: Value = resp
                .json()
                .await
                .map_err(|e| AiProviderError::BadResponse(e.to_string()))?;

            self.parse_response(&body)
        })
    }
}
