use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]

pub enum AdminError {
    #[error("unauthorized")]
    Unauthorized,
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

impl IntoResponse for AdminError {
    fn into_response(self) -> Response {
        let (status, msg) = match &self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, self.to_string()),
            Self::Forbidden(_) => (StatusCode::FORBIDDEN, self.to_string()),
            Self::NotFound(_) => (StatusCode::NOT_FOUND, self.to_string()),
            Self::InvalidInput(_) => (StatusCode::BAD_REQUEST, self.to_string()),
            Self::Database(_) => (StatusCode::INTERNAL_SERVER_ERROR, self.to_string()),
        };
        (status, Json(json!({ "error": msg }))).into_response()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallationSettingsDto {
    pub organization_name: String,
    pub default_timezone: String,
    pub identity_mode: String,
    pub google_sso_enabled: bool,
    pub google_allowed_domains: Vec<String>,
    pub local_auth_enabled: bool,
    pub edit_lock_hours_after_day_end: i32,
    pub work_days: Vec<i16>,
    pub diary_retention_days: i32,
    pub audit_log_retention_days: i32,
    pub ai_daily_quota_per_user: i32,
    pub settings_json: Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateCalendarDayRequest {
    pub calendar_date: NaiveDate,
    pub is_holiday: bool,
    pub is_workday: bool,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssignUserRoleRequest {
    pub user_id: Uuid,
    pub role_code: String,
    pub scope_type: String,
    pub scope_target_id: Option<Uuid>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ToggleIntegrationRequest {
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct IntegrationSourceSummary {
    pub id: Uuid,
    pub name: String,
    pub source_type: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LogFilterQuery {
    #[serde(default = "default_log_limit")]
    pub limit: i64,
}

pub(super) fn default_log_limit() -> i64 {
    50
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditLogEntryDto {
    pub id: Uuid,
    pub actor_user_id: Option<Uuid>,
    pub category: String,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub metadata: Value,
    pub created_at: DateTime<Utc>,
}

/// Metadata-only diary version log (never exposes `content_snapshot` to Admin without read scope).
#[derive(Debug, Clone, Serialize)]
pub struct DiaryVersionLogDto {
    pub id: Uuid,
    pub diary_entry_id: Uuid,
    pub version_number: i32,
    pub edited_by: Uuid,
    pub edit_reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Metadata-only AI usage log (never exposes `output_text` to Admin).
#[derive(Debug, Clone, Serialize)]
pub struct AiUsageLogDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub feature: String,
    pub provider: String,
    pub model: String,
    pub prompt_tokens: i32,
    pub completion_tokens: i32,
    pub redaction_count: i32,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IntegrationEventLogDto {
    pub id: Uuid,
    pub batch_id: String,
    pub integration_source_id: Uuid,
    pub external_id: Option<String>,
    pub event_type: String,
    pub payload_status: String,
    pub error_message: Option<String>,
    pub retry_count: i32,
    pub created_at: DateTime<Utc>,
}
