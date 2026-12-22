use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::auth::AuthError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncTriggerKind {
    Scheduled,
    Manual,
}

impl SyncTriggerKind {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Manual => "manual",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncStatus {
    Succeeded,
    Degraded,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncReport {
    pub status: SyncStatus,
    pub using_cached_data: bool,
    pub employees_synced: i32,
    pub employees_deactivated: i32,
    pub leaves_synced: i32,
    pub presences_synced: i32,
    pub error_summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NusaworkSyncJob {
    pub trigger_kind: SyncTriggerKind,
    pub requested_by: Option<Uuid>,
    pub requested_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize, Deserialize)]
pub struct WorkCalendarDay {
    pub id: Uuid,
    pub calendar_date: NaiveDate,
    pub is_holiday: bool,
    pub is_workday: bool,
    pub label: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Error)]
pub enum OrgSyncError {
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    #[error("auth error during deactivation: {0}")]
    Auth(#[from] AuthError),
    #[error("invalid effective date range")]
    InvalidDateRange,
    #[error("apalis storage error: {0}")]
    Apalis(String),
}
