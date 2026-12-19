use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use uuid::Uuid;

/// Passive external connector types scheduled via `apalis`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorKind {
    Git,
    Jira,
}

/// Configuration for a scheduled pull connector.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullConnectorConfig {
    pub source_name: String,
    pub kind: ConnectorKind,
    pub base_url: String,
    pub api_token: String,
    pub page_size: usize,
    pub max_retries: usize,
    pub initial_backoff_ms: u64,
}

/// Activity item returned by a passive external source.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PulledActivity {
    pub external_id: String,
    pub actor_email: String,
    pub title: String,
    pub summary: String,
    pub occurred_at: DateTime<Utc>,
}

/// Paginated response envelope expected from a pull connector endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullPageResponse {
    pub items: Vec<PulledActivity>,
    pub next_cursor: Option<String>,
}

/// Job payload suitable for `apalis` scheduling/retry queues.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullConnectorJob {
    pub source_name: String,
    pub cursor: Option<String>,
}

/// Entry stored in the failed queue once retries are exhausted.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailedPullJob {
    pub job_id: Uuid,
    pub source_name: String,
    pub cursor: Option<String>,
    pub attempts: usize,
    pub error_message: String,
    pub failed_at: DateTime<Utc>,
}

/// Summary report for a pull synchronization run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullRunReport {
    pub source_name: String,
    pub pages_fetched: usize,
    pub items_ingested: usize,
    pub duplicates_skipped: usize,
    pub retries_used: usize,
    pub failed_jobs: Vec<FailedPullJob>,
}

/// Deduplication store enforcing idempotency per `(source_name, external_id)`.
#[derive(Debug, Default)]
pub struct InMemoryDedupeStore {
    seen: HashSet<String>,
}

impl InMemoryDedupeStore {
    /// Returns `true` if the item is newly recorded, or `false` if already seen.
    pub fn record_if_new(&mut self, source_name: &str, external_id: &str) -> bool {
        self.seen.insert(format!("{source_name}:{external_id}"))
    }
}

/// HTTP pull connector client with cursor pagination, rate-limit/5xx retries,
/// idempotency deduplication, and failed-queue isolation.
#[derive(Clone)]
pub struct PullConnectorClient {
    config: PullConnectorConfig,
    http: reqwest::Client,
    dedupe: Arc<Mutex<InMemoryDedupeStore>>,
    failed_queue: Arc<Mutex<Vec<FailedPullJob>>>,
}

impl PullConnectorClient {
    pub fn new(config: PullConnectorConfig, dedupe: Arc<Mutex<InMemoryDedupeStore>>) -> Self {
        Self {
            config,
            http: reqwest::Client::new(),
            dedupe,
            failed_queue: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub async fn failed_queue(&self) -> Vec<FailedPullJob> {
        self.failed_queue.lock().await.clone()
    }

    /// Executes a paginated sync starting from `start_cursor`.
    pub async fn run_sync(&self, start_cursor: Option<String>) -> PullRunReport {
        let mut report = PullRunReport {
            source_name: self.config.source_name.clone(),
            pages_fetched: 0,
            items_ingested: 0,
            duplicates_skipped: 0,
            retries_used: 0,
            failed_jobs: Vec::new(),
        };

        let mut cursor = start_cursor;

        loop {
            match self.fetch_page_with_retry(cursor.as_deref()).await {
                Ok((page, retries)) => {
                    report.pages_fetched += 1;
                    report.retries_used += retries;

                    let mut store = self.dedupe.lock().await;
                    for item in page.items {
                        if store.record_if_new(&self.config.source_name, &item.external_id) {
                            report.items_ingested += 1;
                        } else {
                            report.duplicates_skipped += 1;
                        }
                    }
                    drop(store);

                    match page.next_cursor {
                        Some(next) if !next.is_empty() => cursor = Some(next),
                        _ => break,
                    }
                }
                Err((err_msg, retries)) => {
                    report.retries_used += retries;
                    let failed = FailedPullJob {
                        job_id: Uuid::new_v4(),
                        source_name: self.config.source_name.clone(),
                        cursor: cursor.clone(),
                        attempts: retries + 1,
                        error_message: err_msg,
                        failed_at: Utc::now(),
                    };
                    self.failed_queue.lock().await.push(failed.clone());
                    report.failed_jobs.push(failed);
                    break;
                }
            }
        }

        report
    }

    async fn fetch_page_with_retry(
        &self,
        cursor: Option<&str>,
    ) -> Result<(PullPageResponse, usize), (String, usize)> {
        let mut attempt = 0usize;
        let max_retries = self.config.max_retries;

        loop {
            let mut req = self
                .http
                .get(&self.config.base_url)
                .bearer_auth(&self.config.api_token)
                .query(&[("limit", self.config.page_size.to_string())]);
            if let Some(c) = cursor {
                req = req.query(&[("cursor", c)]);
            }

            let resp_result = req.send().await;
            match resp_result {
                Ok(resp) => {
                    let status = resp.status();
                    if status.is_success() {
                        let page = resp
                            .json::<PullPageResponse>()
                            .await
                            .map_err(|e| (format!("invalid pull payload: {e}"), attempt))?;
                        return Ok((page, attempt));
                    }

                    let retryable =
                        status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error();
                    if retryable && attempt < max_retries {
                        let delay_ms = if status == StatusCode::TOO_MANY_REQUESTS {
                            resp.headers()
                                .get("retry-after")
                                .and_then(|v| v.to_str().ok())
                                .and_then(|s| s.parse::<u64>().ok())
                                .map(|secs| secs.saturating_mul(1000))
                                .unwrap_or_else(|| self.backoff_ms(attempt))
                        } else {
                            self.backoff_ms(attempt)
                        };
                        attempt += 1;
                        if delay_ms > 0 {
                            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                        }
                        continue;
                    }

                    return Err((format!("upstream returned HTTP {status}"), attempt));
                }
                Err(err) => {
                    if attempt < max_retries {
                        let delay_ms = self.backoff_ms(attempt);
                        attempt += 1;
                        if delay_ms > 0 {
                            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                        }
                        continue;
                    }
                    return Err((format!("request error: {err}"), attempt));
                }
            }
        }
    }

    fn backoff_ms(&self, attempt: usize) -> u64 {
        self.config
            .initial_backoff_ms
            .saturating_mul(1u64 << attempt.min(6))
    }
}

/// Per-user opt-in/opt-out preferences for Phase 2 notification channels.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelPreferences {
    pub email_enabled: bool,
    pub web_push_enabled: bool,
    pub whatsapp_enabled: bool,
    pub company_chat_enabled: bool,
    pub whatsapp_number: Option<String>,
    pub chat_user_id: Option<String>,
}

impl Default for ChannelPreferences {
    fn default() -> Self {
        Self {
            email_enabled: true,
            web_push_enabled: false,
            whatsapp_enabled: false,
            company_chat_enabled: false,
            whatsapp_number: None,
            chat_user_id: None,
        }
    }
}

/// Endpoint configuration for optional Phase 2 notification adapters.
#[derive(Debug, Clone, Default)]
pub struct NotificationChannelsConfig {
    pub web_push_endpoint: Option<String>,
    pub whatsapp_endpoint: Option<String>,
    pub company_chat_endpoint: Option<String>,
}

/// Outbound notification payload shared across Web Push, WhatsApp, and Company Chat adapters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutboundNotification {
    pub title: String,
    pub body: String,
    pub url: String,
}

/// Delivery outcome for optional Phase 2 notification channels.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChannelDispatchReport {
    pub sent_channels: Vec<String>,
    pub skipped_channels: Vec<String>,
    pub failed_channels: Vec<String>,
}

/// Adapter dispatcher that honors per-user opt-in/opt-out preferences
/// without blocking or mutating MVP email/in-app delivery.
#[derive(Clone)]
pub struct MultiChannelDispatcher {
    config: NotificationChannelsConfig,
    http: reqwest::Client,
}

impl MultiChannelDispatcher {
    pub fn new(config: NotificationChannelsConfig) -> Self {
        Self {
            config,
            http: reqwest::Client::new(),
        }
    }

    pub async fn dispatch(
        &self,
        prefs: &ChannelPreferences,
        notification: &OutboundNotification,
    ) -> ChannelDispatchReport {
        let mut report = ChannelDispatchReport::default();

        if let Some(endpoint) = &self.config.web_push_endpoint {
            if prefs.web_push_enabled {
                self.send_json(endpoint, "web_push", notification, &mut report)
                    .await;
            } else {
                report.skipped_channels.push("web_push".to_string());
            }
        }

        if let Some(endpoint) = &self.config.whatsapp_endpoint {
            if prefs.whatsapp_enabled {
                let payload = serde_json::json!({
                    "to": prefs.whatsapp_number,
                    "title": notification.title,
                    "body": notification.body,
                    "url": notification.url,
                });
                self.send_json(endpoint, "whatsapp", &payload, &mut report)
                    .await;
            } else {
                report.skipped_channels.push("whatsapp".to_string());
            }
        }

        if let Some(endpoint) = &self.config.company_chat_endpoint {
            if prefs.company_chat_enabled {
                let payload = serde_json::json!({
                    "recipient_id": prefs.chat_user_id,
                    "title": notification.title,
                    "body": notification.body,
                    "url": notification.url,
                });
                self.send_json(endpoint, "company_chat", &payload, &mut report)
                    .await;
            } else {
                report.skipped_channels.push("company_chat".to_string());
            }
        }

        report
    }

    async fn send_json<T: Serialize>(
        &self,
        endpoint: &str,
        channel_name: &str,
        payload: &T,
        report: &mut ChannelDispatchReport,
    ) {
        match self.http.post(endpoint).json(payload).send().await {
            Ok(resp) if resp.status().is_success() => {
                report.sent_channels.push(channel_name.to_string());
            }
            _ => {
                report.failed_channels.push(channel_name.to_string());
            }
        }
    }
}
