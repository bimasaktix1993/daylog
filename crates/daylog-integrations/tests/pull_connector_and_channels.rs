use std::sync::Arc;
use tokio::sync::Mutex;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use daylog_integrations::pull_connector::{
    ChannelPreferences, ConnectorKind, InMemoryDedupeStore, MultiChannelDispatcher,
    NotificationChannelsConfig, OutboundNotification, PullConnectorClient, PullConnectorConfig,
};

#[tokio::test]
async fn pull_connector_handles_pagination_and_idempotency() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/api/activities"))
        .and(query_param("limit", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "items": [
                {
                    "external_id": "git-101",
                    "actor_email": "alice@example.com",
                    "title": "Merged PR #101",
                    "summary": "Refactor auth middleware",
                    "occurred_at": "2026-12-19T02:00:00Z"
                },
                {
                    "external_id": "git-102",
                    "actor_email": "bob@example.com",
                    "title": "Merged PR #102",
                    "summary": "Add unit tests",
                    "occurred_at": "2026-12-19T02:10:00Z"
                }
            ],
            "next_cursor": "page-2"
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/api/activities"))
        .and(query_param("cursor", "page-2"))
        .and(query_param("limit", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "items": [
                {
                    "external_id": "git-103",
                    "actor_email": "alice@example.com",
                    "title": "Pushed commit abc",
                    "summary": "Fix typo",
                    "occurred_at": "2026-12-19T02:20:00Z"
                }
            ],
            "next_cursor": null
        })))
        .mount(&server)
        .await;

    let dedupe = Arc::new(Mutex::new(InMemoryDedupeStore::default()));
    let client = PullConnectorClient::new(
        PullConnectorConfig {
            source_name: "github-org".to_string(),
            kind: ConnectorKind::Git,
            base_url: format!("{}/api/activities", server.uri()),
            api_token: "test-token".to_string(),
            page_size: 2,
            max_retries: 2,
            initial_backoff_ms: 1,
        },
        dedupe.clone(),
    );

    let first = client.run_sync(None).await;
    assert_eq!(first.pages_fetched, 2);
    assert_eq!(first.items_ingested, 3);
    assert_eq!(first.duplicates_skipped, 0);
    assert!(first.failed_jobs.is_empty());

    // Re-running the same page-2 response must skip already ingested items (idempotency)
    let second = client.run_sync(Some("page-2".to_string())).await;
    assert_eq!(second.pages_fetched, 1);
    assert_eq!(second.items_ingested, 0);
    assert_eq!(second.duplicates_skipped, 1);
    assert!(second.failed_jobs.is_empty());
}

#[tokio::test]
async fn pull_connector_retries_on_rate_limit_and_recovers() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/jira/activities"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/jira/activities"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "items": [
                {
                    "external_id": "jira-55",
                    "actor_email": "charlie@example.com",
                    "title": "Closed DAY-55",
                    "summary": "Scheduled pull connector",
                    "occurred_at": "2026-12-19T03:00:00Z"
                }
            ],
            "next_cursor": null
        })))
        .mount(&server)
        .await;

    let client = PullConnectorClient::new(
        PullConnectorConfig {
            source_name: "jira-core".to_string(),
            kind: ConnectorKind::Jira,
            base_url: format!("{}/rest/jira/activities", server.uri()),
            api_token: "jira-secret".to_string(),
            page_size: 10,
            max_retries: 2,
            initial_backoff_ms: 1,
        },
        Arc::new(Mutex::new(InMemoryDedupeStore::default())),
    );

    let report = client.run_sync(None).await;
    assert_eq!(report.items_ingested, 1);
    assert_eq!(report.retries_used, 1);
    assert!(report.failed_jobs.is_empty());
}

#[tokio::test]
async fn pull_connector_routes_exhausted_failures_to_failed_queue() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/api/fail"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;

    let client = PullConnectorClient::new(
        PullConnectorConfig {
            source_name: "jira-down".to_string(),
            kind: ConnectorKind::Jira,
            base_url: format!("{}/api/fail", server.uri()),
            api_token: "token".to_string(),
            page_size: 10,
            max_retries: 1,
            initial_backoff_ms: 1,
        },
        Arc::new(Mutex::new(InMemoryDedupeStore::default())),
    );

    let report = client.run_sync(None).await;
    assert_eq!(report.items_ingested, 0);
    assert_eq!(report.retries_used, 1);
    assert_eq!(report.failed_jobs.len(), 1);
    assert_eq!(report.failed_jobs[0].source_name, "jira-down");
    assert_eq!(client.failed_queue().await.len(), 1);
}

#[tokio::test]
async fn multi_channel_dispatcher_respects_user_opt_in_and_opt_out() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/web-push"))
        .respond_with(ResponseTemplate::new(201))
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/whatsapp"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/chat"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;

    let dispatcher = MultiChannelDispatcher::new(NotificationChannelsConfig {
        web_push_endpoint: Some(format!("{}/web-push", server.uri())),
        whatsapp_endpoint: Some(format!("{}/whatsapp", server.uri())),
        company_chat_endpoint: Some(format!("{}/chat", server.uri())),
    });

    let prefs = ChannelPreferences {
        email_enabled: true,
        web_push_enabled: true,
        whatsapp_enabled: false, // opt-out
        company_chat_enabled: true,
        whatsapp_number: Some("+628123456789".to_string()),
        chat_user_id: Some("chat-u1".to_string()),
    };

    let report = dispatcher
        .dispatch(
            &prefs,
            &OutboundNotification {
                title: "Pengingat Daylog".to_string(),
                body: "Lengkapi catatan hari ini.".to_string(),
                url: "/today".to_string(),
            },
        )
        .await;

    assert_eq!(report.sent_channels, vec!["web_push", "company_chat"]);
    assert_eq!(report.skipped_channels, vec!["whatsapp"]);
    assert!(report.failed_channels.is_empty());
}
