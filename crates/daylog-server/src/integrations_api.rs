use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as JsonValue};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool};
use thiserror::Error;
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

type HmacSha256 = Hmac<Sha256>;

pub const MAX_BATCH_ACTIVITIES: usize = 100;
pub const MAX_WEBHOOK_SKEW_SECS: i64 = 300;

#[derive(Debug, Error)]
pub enum IntegrationApiError {
    #[error("unauthorized integration credentials")]
    Unauthorized,
    #[error("invalid or expired webhook signature")]
    InvalidWebhookSignature,
    #[error("integration source not found or disabled")]
    SourceNotFound,
    #[error("activity item not found")]
    ActivityNotFound,
    #[error("event not found")]
    EventNotFound,
    #[error("schema validation failed: {0}")]
    ValidationFailed(String),
    #[error("access denied")]
    Forbidden,
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
}

impl IntoResponse for IntegrationApiError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "UNAUTHORIZED"),
            Self::InvalidWebhookSignature => {
                (StatusCode::UNAUTHORIZED, "INVALID_WEBHOOK_SIGNATURE")
            }
            Self::SourceNotFound => (StatusCode::NOT_FOUND, "SOURCE_NOT_FOUND"),
            Self::ActivityNotFound => (StatusCode::NOT_FOUND, "ACTIVITY_NOT_FOUND"),
            Self::EventNotFound => (StatusCode::NOT_FOUND, "EVENT_NOT_FOUND"),
            Self::ValidationFailed(_) => {
                (StatusCode::UNPROCESSABLE_ENTITY, "SCHEMA_VALIDATION_FAILED")
            }
            Self::Forbidden => (StatusCode::FORBIDDEN, "FORBIDDEN"),
            Self::Db(_) => (StatusCode::INTERNAL_SERVER_ERROR, "DATABASE_ERROR"),
        };

        let request_id = format!("req_{}", &Uuid::new_v4().simple().to_string()[..8]);
        let body = json!({
            "error": {
                "code": code,
                "message": self.to_string(),
                "request_id": request_id,
            }
        });
        (status, Json(body)).into_response()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct IntegrationSource {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub auth_type: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EmployeeRef {
    #[serde(default)]
    pub external_user_id: Option<String>,
    #[serde(default)]
    pub nik: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ActivityPayload {
    pub external_id: String,
    #[serde(default)]
    pub employee_ref: Option<EmployeeRef>,
    #[serde(default)]
    pub team_id: Option<Uuid>,
    #[serde(default)]
    pub branch_id: Option<Uuid>,
    pub activity_type: String,
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    pub activity_timestamp: String,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default)]
    pub source_updated_at: Option<String>,
    #[serde(default)]
    pub metadata: JsonValue,
}

fn default_status() -> String {
    "completed".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BatchActivitiesRequest {
    pub activities: Vec<ActivityPayload>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PatchActivityRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub metadata: Option<JsonValue>,
    pub source_updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeleteActivityRequest {
    pub source_updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ActivityItemResult {
    pub external_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub internal_id: Option<Uuid>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BatchActivitiesResponse {
    pub batch_id: String,
    pub processed: usize,
    pub queued_for_mapping: usize,
    pub failed: usize,
    pub results: Vec<ActivityItemResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiErrorBody {
    pub error: ApiErrorDetail,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiErrorDetail {
    pub code: String,
    pub message: String,
    pub request_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ActivityItem {
    pub id: Uuid,
    pub integration_source_id: Uuid,
    pub external_id: String,
    pub user_id: Option<Uuid>,
    pub team_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub activity_type: String,
    pub title: String,
    pub description: Option<String>,
    pub activity_date: NaiveDate,
    pub activity_timestamp: DateTime<Utc>,
    pub received_timestamp: DateTime<Utc>,
    pub source_url: Option<String>,
    pub status: String,
    pub is_hidden_by_user: bool,
    pub user_note: Option<String>,
    pub is_late: bool,
    pub is_deleted: bool,
    pub source_updated_at: DateTime<Utc>,
    pub metadata: JsonValue,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct IntegrationEvent {
    pub id: Uuid,
    pub batch_id: String,
    pub integration_source_id: Uuid,
    pub idempotency_key: Option<String>,
    pub external_id: Option<String>,
    pub event_type: String,
    pub payload: JsonValue,
    pub payload_status: String,
    pub error_message: Option<String>,
    pub retry_count: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

fn parse_rfc3339_with_offset(
    raw: &str,
    field: &str,
) -> Result<DateTime<FixedOffset>, IntegrationApiError> {
    DateTime::parse_from_rfc3339(raw.trim()).map_err(|_| {
        IntegrationApiError::ValidationFailed(format!(
            "Field {field} wajib menyertakan offset zona waktu (ISO-8601)."
        ))
    })
}

/// Computes HMAC-SHA256 hex digest over `{timestamp}.{raw_body}`.
pub fn sign_webhook_payload(secret: &str, timestamp: i64, raw_body: &[u8]) -> String {
    let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes()) else {
        return String::new();
    };
    mac.update(format!("{timestamp}.").as_bytes());
    mac.update(raw_body);
    hex::encode(mac.finalize().into_bytes())
}

/// Constant-time HMAC-SHA256 verification enforcing a 5-minute anti-replay timestamp window.
pub fn verify_webhook_signature(
    secret: &str,
    timestamp: i64,
    raw_body: &[u8],
    signature_hex: &str,
    now_unix: i64,
) -> Result<(), IntegrationApiError> {
    if (now_unix - timestamp).abs() > MAX_WEBHOOK_SKEW_SECS {
        return Err(IntegrationApiError::InvalidWebhookSignature);
    }

    let provided = signature_hex
        .trim()
        .strip_prefix("sha256=")
        .unwrap_or(signature_hex.trim());
    let sig_bytes =
        hex::decode(provided).map_err(|_| IntegrationApiError::InvalidWebhookSignature)?;

    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| IntegrationApiError::InvalidWebhookSignature)?;
    mac.update(format!("{timestamp}.").as_bytes());
    mac.update(raw_body);
    mac.verify_slice(&sig_bytes)
        .map_err(|_| IntegrationApiError::InvalidWebhookSignature)
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Daylog Data Integration API",
        version = "1.0.0",
        description = "REST Push/Batch and HMAC-signed Webhook ingestion API for external Activity Items (PRD Section 19.3)."
    ),
    paths(
        api_ingest_activities,
        api_patch_activity,
        api_delete_activity,
        api_receive_webhook,
    ),
    components(schemas(
        EmployeeRef,
        ActivityPayload,
        BatchActivitiesRequest,
        PatchActivityRequest,
        DeleteActivityRequest,
        ActivityItemResult,
        BatchActivitiesResponse,
        ApiErrorBody,
        ApiErrorDetail,
    ))
)]
struct IntegrationOpenApiDoc;

pub fn build_openapi_spec() -> utoipa::openapi::OpenApi {
    IntegrationOpenApiDoc::openapi()
}

pub struct IntegrationApiService<'a> {
    pool: &'a PgPool,
}

impl<'a> IntegrationApiService<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub async fn register_source(
        &self,
        slug: &str,
        name: &str,
        auth_type: &str,
        api_key: Option<&str>,
        webhook_secret: Option<&str>,
    ) -> Result<IntegrationSource, IntegrationApiError> {
        let api_key_hash = api_key.map(sha256_hex);
        let source = sqlx::query_as::<_, IntegrationSource>(
            r#"
            INSERT INTO integration_sources (slug, name, auth_type, api_key_hash, webhook_secret, status)
            VALUES ($1, $2, $3, $4, $5, 'active')
            RETURNING id, slug, name, auth_type, status, created_at, updated_at
            "#,
        )
        .bind(slug)
        .bind(name)
        .bind(auth_type)
        .bind(api_key_hash)
        .bind(webhook_secret)
        .fetch_one(self.pool)
        .await?;
        Ok(source)
    }

    pub async fn authenticate_api_key(
        &self,
        raw_key: &str,
    ) -> Result<IntegrationSource, IntegrationApiError> {
        let key_hash = sha256_hex(raw_key);
        let source = sqlx::query_as::<_, IntegrationSource>(
            r#"
            SELECT id, slug, name, auth_type, status, created_at, updated_at
            FROM integration_sources
            WHERE status = 'active'
              AND (api_key_hash = $1 OR previous_api_key_hash = $1)
            LIMIT 1
            "#,
        )
        .bind(key_hash)
        .fetch_optional(self.pool)
        .await?
        .ok_or(IntegrationApiError::Unauthorized)?;
        Ok(source)
    }

    pub async fn upsert_identity_mapping(
        &self,
        source_id: Uuid,
        external_user_id: &str,
        user_id: Uuid,
    ) -> Result<(), IntegrationApiError> {
        sqlx::query(
            r#"
            INSERT INTO external_identity_mappings (integration_source_id, external_user_id, user_id)
            VALUES ($1, $2, $3)
            ON CONFLICT (integration_source_id, external_user_id) DO UPDATE SET
                user_id = EXCLUDED.user_id
            "#,
        )
        .bind(source_id)
        .bind(external_user_id)
        .bind(user_id)
        .execute(self.pool)
        .await?;
        Ok(())
    }

    /// Resolves an employee strictly in order: `external_user_id` -> `NIK` -> `email`.
    async fn resolve_employee_id(
        &self,
        source_id: Uuid,
        emp_ref: &EmployeeRef,
    ) -> Result<Option<Uuid>, IntegrationApiError> {
        if let Some(ext_uid) = emp_ref.external_user_id.as_deref() {
            let mapped: Option<Uuid> = sqlx::query_scalar(
                r#"
                SELECT u.id
                FROM external_identity_mappings m
                INNER JOIN users u ON u.id = m.user_id
                WHERE m.integration_source_id = $1
                  AND m.external_user_id = $2
                  AND u.status = 'active'
                LIMIT 1
                "#,
            )
            .bind(source_id)
            .bind(ext_uid)
            .fetch_optional(self.pool)
            .await?;
            if mapped.is_some() {
                return Ok(mapped);
            }
        }

        if let Some(nik) = emp_ref.nik.as_deref() {
            let by_nik: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM users WHERE nik = $1 AND status = 'active' LIMIT 1",
            )
            .bind(nik)
            .fetch_optional(self.pool)
            .await?;
            if by_nik.is_some() {
                return Ok(by_nik);
            }
        }

        if let Some(email) = emp_ref.email.as_deref() {
            let by_email: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM users WHERE LOWER(email) = LOWER($1) AND status = 'active' LIMIT 1",
            )
            .bind(email)
            .fetch_optional(self.pool)
            .await?;
            if by_email.is_some() {
                return Ok(by_email);
            }
        }

        Ok(None)
    }

    async fn upsert_single_activity(
        &self,
        source_id: Uuid,
        batch_id: &str,
        item: &ActivityPayload,
        record_event: bool,
    ) -> Result<ActivityItemResult, IntegrationApiError> {
        let external_id = item.external_id.trim();
        if external_id.is_empty() || item.title.trim().is_empty() {
            return Err(IntegrationApiError::ValidationFailed(
                "external_id dan title wajib diisi.".to_string(),
            ));
        }

        let activity_ts_fixed =
            parse_rfc3339_with_offset(&item.activity_timestamp, "activity_timestamp")?;
        let activity_date = activity_ts_fixed.date_naive();
        let activity_ts_utc = activity_ts_fixed.with_timezone(&Utc);
        let source_updated_utc = match item.source_updated_at.as_deref() {
            Some(raw) => parse_rfc3339_with_offset(raw, "source_updated_at")?.with_timezone(&Utc),
            None => activity_ts_utc,
        };

        // Resolve employee vs Team/Branch Activity (BR-008: never create fake accounts)
        let resolved_user_id = match &item.employee_ref {
            Some(emp_ref) => {
                let uid = self.resolve_employee_id(source_id, emp_ref).await?;
                if uid.is_none() {
                    if record_event {
                        sqlx::query(
                            r#"
                            INSERT INTO integration_events
                                (batch_id, integration_source_id, external_id, event_type, payload, payload_status, error_message)
                            VALUES ($1, $2, $3, 'activity_upsert', $4, 'queued_for_mapping', 'Employee mapping not found or inactive')
                            "#,
                        )
                        .bind(batch_id)
                        .bind(source_id)
                        .bind(external_id)
                        .bind(serde_json::to_value(item).unwrap_or_else(|_| json!({})))
                        .execute(self.pool)
                        .await?;
                    }
                    return Ok(ActivityItemResult {
                        external_id: external_id.to_string(),
                        internal_id: None,
                        status: "queued_for_mapping".to_string(),
                    });
                }
                uid
            }
            None => {
                if item.team_id.is_none() && item.branch_id.is_none() {
                    return Err(IntegrationApiError::ValidationFailed(
                        "Wajib menyertakan employee_ref atau team_id/branch_id.".to_string(),
                    ));
                }
                None
            }
        };

        // Check if corresponding diary entry is already Published or Locked (Edge Case #12)
        let is_late = if let Some(uid) = resolved_user_id {
            let diary_status: Option<String> = sqlx::query_scalar(
                "SELECT status FROM diary_entries WHERE user_id = $1 AND entry_date = $2 LIMIT 1",
            )
            .bind(uid)
            .bind(activity_date)
            .fetch_optional(self.pool)
            .await?;
            matches!(diary_status.as_deref(), Some("published") | Some("locked"))
        } else {
            false
        };

        // Upsert idempotently, guarding against out-of-order older source_updated_at
        let row: ActivityItem = sqlx::query_as(
            r#"
            INSERT INTO activity_items (
                integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description, activity_date, activity_timestamp,
                received_timestamp, source_url, status, is_late, is_deleted,
                source_updated_at, metadata
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW(), $11, $12, $13, FALSE, $14, $15)
            ON CONFLICT (integration_source_id, external_id) DO UPDATE SET
                user_id = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.user_id ELSE activity_items.user_id END,
                team_id = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.team_id ELSE activity_items.team_id END,
                branch_id = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.branch_id ELSE activity_items.branch_id END,
                activity_type = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.activity_type ELSE activity_items.activity_type END,
                title = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.title ELSE activity_items.title END,
                description = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.description ELSE activity_items.description END,
                source_url = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.source_url ELSE activity_items.source_url END,
                status = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.status ELSE activity_items.status END,
                metadata = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.metadata ELSE activity_items.metadata END,
                source_updated_at = GREATEST(activity_items.source_updated_at, EXCLUDED.source_updated_at),
                is_late = activity_items.is_late OR EXCLUDED.is_late
            RETURNING
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description, activity_date, activity_timestamp,
                received_timestamp, source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted, source_updated_at, metadata, created_at, updated_at
            "#,
        )
        .bind(source_id)
        .bind(external_id)
        .bind(resolved_user_id)
        .bind(item.team_id)
        .bind(item.branch_id)
        .bind(&item.activity_type)
        .bind(&item.title)
        .bind(&item.description)
        .bind(activity_date)
        .bind(activity_ts_utc)
        .bind(&item.source_url)
        .bind(&item.status)
        .bind(is_late)
        .bind(source_updated_utc)
        .bind(&item.metadata)
        .fetch_one(self.pool)
        .await?;

        Ok(ActivityItemResult {
            external_id: external_id.to_string(),
            internal_id: Some(row.id),
            status: "upserted".to_string(),
        })
    }

    pub async fn ingest_batch(
        &self,
        source_id: Uuid,
        idempotency_key: Option<&str>,
        request: BatchActivitiesRequest,
    ) -> Result<BatchActivitiesResponse, IntegrationApiError> {
        if request.activities.len() > MAX_BATCH_ACTIVITIES {
            return Err(IntegrationApiError::ValidationFailed(format!(
                "Batch maksimal berisi {MAX_BATCH_ACTIVITIES} item."
            )));
        }

        let batch_id = format!("evt_{}", &Uuid::new_v4().simple().to_string()[..10]);

        // Edge Case #11: Deduplicate by Idempotency-Key per source
        if let Some(idem_key) = idempotency_key {
            let existing: Option<String> = sqlx::query_scalar(
                r#"
                SELECT batch_id
                FROM integration_events
                WHERE integration_source_id = $1 AND idempotency_key = $2
                LIMIT 1
                "#,
            )
            .bind(source_id)
            .bind(idem_key)
            .fetch_optional(self.pool)
            .await?;

            if let Some(prev_batch_id) = existing {
                let results = request
                    .activities
                    .into_iter()
                    .map(|a| ActivityItemResult {
                        external_id: a.external_id,
                        internal_id: None,
                        status: "duplicate".to_string(),
                    })
                    .collect();
                return Ok(BatchActivitiesResponse {
                    batch_id: prev_batch_id,
                    processed: 0,
                    queued_for_mapping: 0,
                    failed: 0,
                    results,
                });
            }

            sqlx::query(
                r#"
                INSERT INTO integration_events
                    (batch_id, integration_source_id, idempotency_key, event_type, payload, payload_status)
                VALUES ($1, $2, $3, 'activity_batch', $4, 'processed')
                "#,
            )
            .bind(&batch_id)
            .bind(source_id)
            .bind(idem_key)
            .bind(serde_json::to_value(&request).unwrap_or_else(|_| json!({})))
            .execute(self.pool)
            .await?;
        }

        let mut processed = 0usize;
        let mut queued_for_mapping = 0usize;
        let mut failed = 0usize;
        let mut results = Vec::with_capacity(request.activities.len());

        for item in &request.activities {
            match self
                .upsert_single_activity(source_id, &batch_id, item, true)
                .await
            {
                Ok(res) => {
                    if res.status == "queued_for_mapping" {
                        queued_for_mapping += 1;
                    } else {
                        processed += 1;
                    }
                    results.push(res);
                }
                Err(IntegrationApiError::ValidationFailed(msg)) => {
                    failed += 1;
                    results.push(ActivityItemResult {
                        external_id: item.external_id.clone(),
                        internal_id: None,
                        status: format!("failed: {msg}"),
                    });
                }
                Err(err) => return Err(err),
            }
        }

        Ok(BatchActivitiesResponse {
            batch_id,
            processed,
            queued_for_mapping,
            failed,
            results,
        })
    }

    pub async fn patch_activity(
        &self,
        source_id: Uuid,
        external_id: &str,
        request: PatchActivityRequest,
    ) -> Result<ActivityItem, IntegrationApiError> {
        let incoming_ts =
            parse_rfc3339_with_offset(&request.source_updated_at, "source_updated_at")?
                .with_timezone(&Utc);

        let updated = sqlx::query_as::<_, ActivityItem>(
            r#"
            UPDATE activity_items
            SET
                title = CASE WHEN $3 >= source_updated_at THEN COALESCE($4, title) ELSE title END,
                description = CASE WHEN $3 >= source_updated_at THEN COALESCE($5, description) ELSE description END,
                status = CASE WHEN $3 >= source_updated_at THEN COALESCE($6, status) ELSE status END,
                source_url = CASE WHEN $3 >= source_updated_at THEN COALESCE($7, source_url) ELSE source_url END,
                metadata = CASE WHEN $3 >= source_updated_at THEN COALESCE($8, metadata) ELSE metadata END,
                source_updated_at = GREATEST(source_updated_at, $3)
            WHERE integration_source_id = $1 AND external_id = $2
            RETURNING
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description, activity_date, activity_timestamp,
                received_timestamp, source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted, source_updated_at, metadata, created_at, updated_at
            "#,
        )
        .bind(source_id)
        .bind(external_id)
        .bind(incoming_ts)
        .bind(request.title)
        .bind(request.description)
        .bind(request.status)
        .bind(request.source_url)
        .bind(request.metadata)
        .fetch_optional(self.pool)
        .await?
        .ok_or(IntegrationApiError::ActivityNotFound)?;

        Ok(updated)
    }

    pub async fn soft_delete_activity(
        &self,
        source_id: Uuid,
        external_id: &str,
        source_updated_at: &str,
    ) -> Result<ActivityItem, IntegrationApiError> {
        let incoming_ts =
            parse_rfc3339_with_offset(source_updated_at, "source_updated_at")?.with_timezone(&Utc);

        let updated = sqlx::query_as::<_, ActivityItem>(
            r#"
            UPDATE activity_items
            SET
                is_deleted = CASE WHEN $3 >= source_updated_at THEN TRUE ELSE is_deleted END,
                status = CASE WHEN $3 >= source_updated_at THEN 'deleted' ELSE status END,
                source_updated_at = GREATEST(source_updated_at, $3)
            WHERE integration_source_id = $1 AND external_id = $2
            RETURNING
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description, activity_date, activity_timestamp,
                received_timestamp, source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted, source_updated_at, metadata, created_at, updated_at
            "#,
        )
        .bind(source_id)
        .bind(external_id)
        .bind(incoming_ts)
        .fetch_optional(self.pool)
        .await?
        .ok_or(IntegrationApiError::ActivityNotFound)?;

        Ok(updated)
    }

    pub async fn list_review_queue(
        &self,
        source_id: Uuid,
    ) -> Result<Vec<IntegrationEvent>, IntegrationApiError> {
        let rows = sqlx::query_as::<_, IntegrationEvent>(
            r#"
            SELECT id, batch_id, integration_source_id, idempotency_key, external_id,
                   event_type, payload, payload_status, error_message, retry_count,
                   created_at, updated_at
            FROM integration_events
            WHERE integration_source_id = $1
              AND payload_status IN ('queued_for_mapping', 'failed')
            ORDER BY created_at ASC
            "#,
        )
        .bind(source_id)
        .fetch_all(self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn replay_event(
        &self,
        event_id: Uuid,
    ) -> Result<ActivityItemResult, IntegrationApiError> {
        let event = sqlx::query_as::<_, IntegrationEvent>(
            r#"
            SELECT id, batch_id, integration_source_id, idempotency_key, external_id,
                   event_type, payload, payload_status, error_message, retry_count,
                   created_at, updated_at
            FROM integration_events
            WHERE id = $1
            "#,
        )
        .bind(event_id)
        .fetch_optional(self.pool)
        .await?
        .ok_or(IntegrationApiError::EventNotFound)?;

        let item: ActivityPayload = serde_json::from_value(event.payload).map_err(|e| {
            IntegrationApiError::ValidationFailed(format!("Payload replay invalid: {e}"))
        })?;

        let result = self
            .upsert_single_activity(event.integration_source_id, &event.batch_id, &item, false)
            .await?;

        let new_status = if result.status == "upserted" {
            "replayed"
        } else {
            "queued_for_mapping"
        };
        sqlx::query(
            r#"
            UPDATE integration_events
            SET payload_status = $2, retry_count = retry_count + 1
            WHERE id = $1
            "#,
        )
        .bind(event_id)
        .bind(new_status)
        .execute(self.pool)
        .await?;

        Ok(result)
    }

    pub async fn set_hidden_by_user(
        &self,
        activity_id: Uuid,
        actor_id: Uuid,
        hidden: bool,
    ) -> Result<ActivityItem, IntegrationApiError> {
        let existing_owner: Option<Option<Uuid>> =
            sqlx::query_scalar("SELECT user_id FROM activity_items WHERE id = $1")
                .bind(activity_id)
                .fetch_optional(self.pool)
                .await?;

        match existing_owner {
            None => return Err(IntegrationApiError::ActivityNotFound),
            Some(Some(owner_id)) if owner_id == actor_id => {}
            _ => return Err(IntegrationApiError::Forbidden),
        }

        let updated = sqlx::query_as::<_, ActivityItem>(
            r#"
            UPDATE activity_items
            SET is_hidden_by_user = $2
            WHERE id = $1
            RETURNING
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description, activity_date, activity_timestamp,
                received_timestamp, source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted, source_updated_at, metadata, created_at, updated_at
            "#,
        )
        .bind(activity_id)
        .bind(hidden)
        .fetch_one(self.pool)
        .await?;
        Ok(updated)
    }

    /// Lists activity items for a user/date. When `include_hidden` is `false` (default/public view),
    /// hidden items are excluded; authorized managers pass `include_hidden = true` and see them
    /// flagged with `is_hidden_by_user = true` (BR-007).
    pub async fn list_activities_for_viewer(
        &self,
        owner_id: Uuid,
        date: NaiveDate,
        include_hidden: bool,
    ) -> Result<Vec<ActivityItem>, IntegrationApiError> {
        let rows = sqlx::query_as::<_, ActivityItem>(
            r#"
            SELECT
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description, activity_date, activity_timestamp,
                received_timestamp, source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted, source_updated_at, metadata, created_at, updated_at
            FROM activity_items
            WHERE user_id = $1
              AND activity_date = $2
              AND is_deleted = FALSE
              AND ($3 = TRUE OR is_hidden_by_user = FALSE)
            ORDER BY activity_timestamp ASC
            "#,
        )
        .bind(owner_id)
        .bind(date)
        .bind(include_hidden)
        .fetch_all(self.pool)
        .await?;
        Ok(rows)
    }
}

// -----------------------------------------------------------------------------
// Axum HTTP Handlers & OpenAPI 3.1 Annotations
// -----------------------------------------------------------------------------

fn extract_api_key(headers: &HeaderMap) -> Option<&str> {
    if let Some(val) = headers.get("x-api-key").and_then(|v| v.to_str().ok()) {
        return Some(val.trim());
    }
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(str::trim)
}

#[utoipa::path(
    post,
    path = "/api/v1/integrations/activities",
    request_body = BatchActivitiesRequest,
    responses(
        (status = 202, description = "Activities accepted for ingestion", body = BatchActivitiesResponse),
        (status = 401, description = "Unauthorized", body = ApiErrorBody),
        (status = 422, description = "Schema validation failed", body = ApiErrorBody)
    )
)]
async fn api_ingest_activities(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Json(payload): Json<BatchActivitiesRequest>,
) -> Result<(StatusCode, Json<BatchActivitiesResponse>), IntegrationApiError> {
    let raw_key = extract_api_key(&headers).ok_or(IntegrationApiError::Unauthorized)?;
    let idem_key = headers.get("idempotency-key").and_then(|v| v.to_str().ok());
    let svc = IntegrationApiService::new(&pool);
    let source = svc.authenticate_api_key(raw_key).await?;
    let res = svc.ingest_batch(source.id, idem_key, payload).await?;
    Ok((StatusCode::ACCEPTED, Json(res)))
}

#[utoipa::path(
    patch,
    path = "/api/v1/integrations/activities/{external_id}",
    params(("external_id" = String, Path, description = "External activity identifier")),
    request_body = PatchActivityRequest,
    responses(
        (status = 200, description = "Activity updated"),
        (status = 401, description = "Unauthorized", body = ApiErrorBody),
        (status = 404, description = "Not found", body = ApiErrorBody)
    )
)]
async fn api_patch_activity(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(external_id): Path<String>,
    Json(payload): Json<PatchActivityRequest>,
) -> Result<Json<ActivityItem>, IntegrationApiError> {
    let raw_key = extract_api_key(&headers).ok_or(IntegrationApiError::Unauthorized)?;
    let svc = IntegrationApiService::new(&pool);
    let source = svc.authenticate_api_key(raw_key).await?;
    let updated = svc.patch_activity(source.id, &external_id, payload).await?;
    Ok(Json(updated))
}

#[utoipa::path(
    delete,
    path = "/api/v1/integrations/activities/{external_id}",
    params(("external_id" = String, Path, description = "External activity identifier")),
    request_body = DeleteActivityRequest,
    responses(
        (status = 200, description = "Activity soft-deleted"),
        (status = 401, description = "Unauthorized", body = ApiErrorBody),
        (status = 404, description = "Not found", body = ApiErrorBody)
    )
)]
async fn api_delete_activity(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(external_id): Path<String>,
    Json(payload): Json<DeleteActivityRequest>,
) -> Result<Json<ActivityItem>, IntegrationApiError> {
    let raw_key = extract_api_key(&headers).ok_or(IntegrationApiError::Unauthorized)?;
    let svc = IntegrationApiService::new(&pool);
    let source = svc.authenticate_api_key(raw_key).await?;
    let deleted = svc
        .soft_delete_activity(source.id, &external_id, &payload.source_updated_at)
        .await?;
    Ok(Json(deleted))
}

#[utoipa::path(
    post,
    path = "/api/v1/integrations/webhooks/{source_slug}",
    params(("source_slug" = String, Path, description = "Registered integration source slug")),
    request_body = BatchActivitiesRequest,
    responses(
        (status = 202, description = "Webhook accepted", body = BatchActivitiesResponse),
        (status = 401, description = "Invalid webhook signature", body = ApiErrorBody),
        (status = 404, description = "Source not found", body = ApiErrorBody)
    )
)]
async fn api_receive_webhook(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(source_slug): Path<String>,
    body: Bytes,
) -> Result<(StatusCode, Json<BatchActivitiesResponse>), IntegrationApiError> {
    let ts_header = headers
        .get("x-daylog-timestamp")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<i64>().ok())
        .ok_or(IntegrationApiError::InvalidWebhookSignature)?;
    let sig_header = headers
        .get("x-daylog-signature")
        .and_then(|v| v.to_str().ok())
        .ok_or(IntegrationApiError::InvalidWebhookSignature)?;

    let row: Option<(Uuid, Option<String>)> = sqlx::query_as(
        "SELECT id, webhook_secret FROM integration_sources WHERE slug = $1 AND status = 'active' LIMIT 1",
    )
    .bind(&source_slug)
    .fetch_optional(&pool)
    .await?;

    let Some((source_id, Some(secret))) = row else {
        return Err(IntegrationApiError::SourceNotFound);
    };

    verify_webhook_signature(
        &secret,
        ts_header,
        &body,
        sig_header,
        Utc::now().timestamp(),
    )?;

    let payload: BatchActivitiesRequest = serde_json::from_slice(&body).map_err(|e| {
        IntegrationApiError::ValidationFailed(format!("JSON webhook tidak valid: {e}"))
    })?;
    let idem_key = headers.get("idempotency-key").and_then(|v| v.to_str().ok());
    let svc = IntegrationApiService::new(&pool);
    let res = svc.ingest_batch(source_id, idem_key, payload).await?;
    Ok((StatusCode::ACCEPTED, Json(res)))
}

async fn api_openapi_json() -> Json<utoipa::openapi::OpenApi> {
    Json(build_openapi_spec())
}

pub fn build_integration_router(pool: PgPool) -> Router {
    Router::new()
        .route(
            "/api/v1/integrations/activities",
            post(api_ingest_activities),
        )
        .route(
            "/api/v1/integrations/activities/:external_id",
            patch(api_patch_activity).delete(api_delete_activity),
        )
        .route(
            "/api/v1/integrations/webhooks/:source_slug",
            post(api_receive_webhook),
        )
        .route("/api/v1/integrations/openapi.json", get(api_openapi_json))
        .with_state(pool)
}
