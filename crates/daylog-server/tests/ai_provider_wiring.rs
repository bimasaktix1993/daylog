use std::collections::HashMap;

use daylog_integrations::ai_provider::{AiCompletionRequest, AiProviderError, AiVendor};
use daylog_server::state::{AppState, ServerConfig};
use serde_json::json;
use sqlx::postgres::PgPoolOptions;
use wiremock::{
    matchers::{header, method, path},
    Mock, MockServer, ResponseTemplate,
};

fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    move |key| map.get(key).cloned()
}

#[tokio::test]
async fn configured_ai_env_wires_http_provider_and_completes_via_wiremock() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("authorization", "Bearer sk-live-secret-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "content": "Ringkasan harian terstruktur." } }],
            "usage": { "prompt_tokens": 12, "completion_tokens": 8 }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let base_url = server.uri();
    let config = ServerConfig::from_lookup(lookup(&[
        ("AI_PROVIDER_BASE_URL", &base_url),
        ("AI_PROVIDER_API_KEY", "sk-live-secret-token"),
        ("AI_MODEL_NAME", "gpt-4o-mini"),
    ]))
    .expect("complete AI env should parse cleanly");

    let ai_provider = config.build_ai_provider();
    let pool = PgPoolOptions::new()
        .connect_lazy("postgres://daylog:daylog@127.0.0.1:5432/daylog")
        .expect("lazy pool creation should not require live DB");
    let state = AppState::from_pool(pool)
        .with_config(config)
        .with_ai_provider(ai_provider);

    assert_eq!(state.ai_provider.vendor(), AiVendor::OpenAi);
    assert_eq!(state.ai_provider.model(), "gpt-4o-mini");

    let response = state
        .ai_provider
        .complete(AiCompletionRequest {
            system_prompt: "Rapikan catatan".to_string(),
            user_prompt: "Hari ini selesai deploy.".to_string(),
            max_tokens: 128,
            temperature: 0.2,
        })
        .await
        .expect("wired HttpAiProvider must not fail with unconfigured 503");

    assert_eq!(response.content, "Ringkasan harian terstruktur.");
    assert_eq!(response.model, "gpt-4o-mini");
    assert_eq!(response.prompt_tokens, 12);
    assert_eq!(response.completion_tokens, 8);
}

#[tokio::test]
async fn partial_or_empty_ai_env_falls_back_to_unconfigured_provider() {
    for env_pairs in [
        &[][..],
        &[("AI_PROVIDER_BASE_URL", "https://api.openai.com")][..],
        &[
            ("AI_PROVIDER_BASE_URL", "https://api.openai.com"),
            ("AI_PROVIDER_API_KEY", "sk-partial"),
        ][..],
        &[
            ("AI_PROVIDER_API_KEY", "sk-partial"),
            ("AI_MODEL_NAME", "gpt-4o-mini"),
        ][..],
    ] {
        let config = ServerConfig::from_lookup(lookup(env_pairs))
            .expect("empty or partial AI env should fall back cleanly");
        assert!(config.ai_provider.is_none());

        let provider = config.build_ai_provider();
        assert_eq!(provider.model(), "unconfigured");

        let err = provider
            .complete(AiCompletionRequest {
                system_prompt: "sys".to_string(),
                user_prompt: "user".to_string(),
                max_tokens: 32,
                temperature: 0.0,
            })
            .await
            .expect_err("unconfigured provider should return Unavailable");

        assert!(matches!(err, AiProviderError::Unavailable(_)));
    }
}
