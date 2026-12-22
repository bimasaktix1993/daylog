use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as JsonValue};
use sha2::{Digest, Sha256};
use sqlx::FromRow;
use thiserror::Error;
use utoipa::ToSchema;
use uuid::Uuid;

pub(super) type HmacSha256 = Hmac<Sha256>;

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

pub(super) fn default_status() -> String {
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

pub(super) fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

pub(super) fn parse_rfc3339_with_offset(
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
