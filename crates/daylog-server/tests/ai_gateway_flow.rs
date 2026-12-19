use std::sync::Arc;

use chrono::NaiveDate;
use daylog_core::ai_governance::{SummaryScope, WritingAction, AI_GENERATED_LABEL};
use daylog_integrations::ai_provider::{AiProviderConfig, AiVendor, HttpAiProvider};
use daylog_server::ai_gateway::{
    AiGatewayConfig, AiGatewayError, AiGatewayService, AiSummarizeRequest, AiWritingRequest,
};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn insert_user(pool: &PgPool, nik: &str, name: &str, email: &str) -> Uuid {
    sqlx::query_scalar::<_, Uuid>(
        r#"
        INSERT INTO users (employee_code, full_name, email, is_active)
        VALUES ($1, $2, $3, TRUE)
        RETURNING id
        "#,
    )
    .bind(nik)
    .bind(name)
    .bind(email)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn ai_gateway_success_quota_429_rbac_and_503_fallback(pool: PgPool) {
    let mock_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "content": "Selesai: perbaiki bug auth. Kendala: tidak ada."
                }
            }],
            "usage": {
                "prompt_tokens": 42,
                "completion_tokens": 18
            }
        })))
        .mount(&mock_server)
        .await;

    let provider = Arc::new(
        HttpAiProvider::new(AiProviderConfig {
            vendor: AiVendor::OpenAi,
            base_url: mock_server.uri(),
            api_key: Some("test-key".to_string()),
            model: "gpt-test".to_string(),
            timeout_secs: 5,
        })
        .unwrap(),
    );

    let service = AiGatewayService::new(
        pool.clone(),
        provider,
        AiGatewayConfig {
            daily_limit: 2,
            monthly_limit: 10,
            summary_cache_ttl_secs: 300,
        },
    );

    let target_date = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
    let alice = insert_user(&pool, "NIK-201", "Alice", "alice@example.com").await;
    let bob = insert_user(&pool, "NIK-202", "Bob", "bob@example.com").await;

    let original_html = "<p>Fixed bug with token=ghp_SecretToken123456789</p>";
    sqlx::query(
        r#"
        INSERT INTO diary_entries (user_id, entry_date, content_html, status, version, published_at)
        VALUES ($1, $2, $3, 'published', 1, NOW())
        "#,
    )
    .bind(alice)
    .bind(target_date)
    .bind(original_html)
    .execute(&pool)
    .await
    .unwrap();

    // 1. Writing assistant succeeds with label, citation, redaction, and never mutates diary
    let write_res = service
        .writing_assistant(
            alice,
            AiWritingRequest {
                action: WritingAction::FormatFourSections,
                entry_date: target_date,
                draft_text: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(write_res.label, AI_GENERATED_LABEL);
    assert!(!write_res.auto_applied);
    assert_eq!(write_res.citations.len(), 1);
    assert!(write_res.redaction_count >= 1);

    let stored_html: String = sqlx::query_scalar(
        r#"SELECT content_html FROM diary_entries WHERE user_id = $1 AND entry_date = $2"#,
    )
    .bind(alice)
    .bind(target_date)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored_html, original_html);

    // 2. Pre-retrieval RBAC: Bob (without manager/viewer role) is forbidden from team summary
    let rbac_err = service
        .summarize(
            bob,
            AiSummarizeRequest {
                scope: SummaryScope::Team,
                from: target_date,
                to: target_date,
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(rbac_err, AiGatewayError::Forbidden(_)));

    // 3. Personal summary consumes 2nd daily quota slot
    let sum_res = service
        .summarize(
            alice,
            AiSummarizeRequest {
                scope: SummaryScope::Personal,
                from: target_date,
                to: target_date,
            },
        )
        .await
        .unwrap();
    assert_eq!(sum_res.label, AI_GENERATED_LABEL);
    assert_eq!(sum_res.citations.len(), 1);

    // 4. 3rd request hits daily limit -> 429 QuotaExceeded
    let quota_err = service
        .writing_assistant(
            alice,
            AiWritingRequest {
                action: WritingAction::PolishNotes,
                entry_date: target_date,
                draft_text: Some("extra".to_string()),
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(quota_err, AiGatewayError::QuotaExceeded(_)));

    // 5. Provider down -> graceful 503 ProviderUnavailable (Edge Case #16)
    let down_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&down_server)
        .await;

    let down_provider = Arc::new(
        HttpAiProvider::new(AiProviderConfig {
            vendor: AiVendor::Vllm,
            base_url: down_server.uri(),
            api_key: None,
            model: "local-vllm".to_string(),
            timeout_secs: 5,
        })
        .unwrap(),
    );
    let down_service =
        AiGatewayService::new(pool.clone(), down_provider, AiGatewayConfig::default());

    let down_err = down_service
        .writing_assistant(
            alice,
            AiWritingRequest {
                action: WritingAction::PolishNotes,
                entry_date: target_date,
                draft_text: Some("hello".to_string()),
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(down_err, AiGatewayError::ProviderUnavailable(_)));
}
