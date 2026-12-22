use std::collections::HashSet;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc, Weekday};
use daylog_core::rbac::AccessDenied;
use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use thiserror::Error;
use uuid::Uuid;

pub const MAX_COMPARATOR_COLUMNS: usize = 8;

#[derive(Debug, Error)]

pub enum ComparatorError {
    #[error("access denied: {0}")]
    AccessDenied(#[from] AccessDenied),
    #[error("unauthorized")]
    Unauthorized,
    #[error("invalid query: {0}")]
    InvalidQuery(String),
    #[error("export error: {0}")]
    Export(String),
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
}

impl IntoResponse for ComparatorError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            Self::AccessDenied(_) => (StatusCode::FORBIDDEN, "FORBIDDEN"),
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "UNAUTHORIZED"),
            Self::InvalidQuery(_) => (StatusCode::BAD_REQUEST, "INVALID_QUERY"),
            Self::Export(_) => (StatusCode::INTERNAL_SERVER_ERROR, "EXPORT_FAILED"),
            Self::Db(_) => (StatusCode::INTERNAL_SERVER_ERROR, "DATABASE_ERROR"),
        };
        let body = json!({
            "error": {
                "code": code,
                "message": self.to_string(),
            }
        });
        (status, Json(body)).into_response()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellStatus {
    Filled,
    Missing,
    DraftPrivate,
    OnLeave,
    Holiday,
    Unscheduled,
    Unknown,
    IntegrationOnly,
}

impl CellStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Filled => "Sudah Mengisi",
            Self::Missing => "Belum Mengisi",
            Self::DraftPrivate => "Masih Draft (Privat)",
            Self::OnLeave => "Cuti",
            Self::Holiday => "Hari Libur",
            Self::Unscheduled => "Tidak Dijadwalkan",
            Self::Unknown => "Belum Diketahui",
            Self::IntegrationOnly => "Hanya Aktivitas Integrasi",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortMode {
    RandomSeed,
    Alphabetical,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComparatorCell {
    pub date: NaiveDate,
    pub status: CellStatus,
    pub diary_entry_id: Option<Uuid>,
    pub activity_count: i64,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComparatorMemberRow {
    pub user_id: Uuid,
    pub nik: String,
    pub full_name: String,
    pub branch_id: Option<Uuid>,
    pub dept_id: Option<Uuid>,
    pub cells: Vec<ComparatorCell>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamBranchActivityRow {
    pub id: Uuid,
    pub team_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub activity_date: NaiveDate,
    pub activity_type: String,
    pub title: String,
    pub activity_timestamp: DateTime<Utc>,
    pub source_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComparatorMatrixResponse {
    pub dates: Vec<NaiveDate>,
    pub sort_mode: SortMode,
    pub seed: Option<u64>,
    pub rows: Vec<ComparatorMemberRow>,
    pub team_branch_activities: Vec<TeamBranchActivityRow>,
}

#[derive(Debug, Clone, Default)]
pub struct ComparatorQuery {
    pub reference_date: Option<NaiveDate>,
    pub dates: Vec<NaiveDate>,
    pub include_holidays: bool,
    pub team_id: Option<Uuid>,
    pub dept_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub user_ids: Vec<Uuid>,
    pub sort_mode: Option<SortMode>,
    pub seed: Option<u64>,
    pub manual_order: Vec<Uuid>,
    pub unknown_data_before: Option<NaiveDate>,
}

/// Deterministic Fisher-Yates shuffle backed by `ChaCha8Rng::seed_from_u64` (BR-012).
pub fn shuffle_with_seed<T>(items: &mut [T], seed: u64) {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    if items.len() <= 1 {
        return;
    }
    for i in (1..items.len()).rev() {
        let j = rng.gen_range(0..=i);
        items.swap(i, j);
    }
}

pub(super) fn is_weekend(date: NaiveDate) -> bool {
    matches!(date.weekday(), Weekday::Sat | Weekday::Sun)
}

/// Resolves the default Comparator columns: previous workday + `reference_date`.
/// On Mondays, automatically walks back past Saturday, Sunday, and configured holidays.
pub fn resolve_default_dates(
    reference_date: NaiveDate,
    holidays: &[NaiveDate],
    include_holidays: bool,
) -> Vec<NaiveDate> {
    let holiday_set: HashSet<NaiveDate> = holidays.iter().copied().collect();
    let mut prev = reference_date - Duration::days(1);
    for _ in 0..14 {
        let skip = is_weekend(prev) || (!include_holidays && holiday_set.contains(&prev));
        if !skip {
            break;
        }
        prev -= Duration::days(1);
    }
    vec![prev, reference_date]
}

#[derive(FromRow)]
pub(super) struct EmployeeRow {
    pub(super) id: Uuid,
    pub(super) nik: String,
    pub(super) full_name: String,
    pub(super) primary_branch_id: Option<Uuid>,
    pub(super) primary_dept_id: Option<Uuid>,
}

#[derive(FromRow)]
pub(super) struct ReportingEdgeRow {
    pub(super) employee_id: Uuid,
    pub(super) manager_id: Uuid,
    pub(super) effective_from: DateTime<Utc>,
    pub(super) effective_to: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
pub(super) struct DiaryCellRow {
    pub(super) id: Uuid,
    pub(super) user_id: Uuid,
    pub(super) entry_date: NaiveDate,
    pub(super) status: String,
}

#[derive(FromRow)]
pub(super) struct LeaveCellRow {
    pub(super) user_id: Uuid,
    pub(super) leave_date: NaiveDate,
    pub(super) leave_type: String,
}

#[derive(FromRow)]
pub(super) struct ActivityCountRow {
    pub(super) user_id: Uuid,
    pub(super) activity_date: NaiveDate,
    pub(super) cnt: i64,
}

#[derive(FromRow)]
pub(super) struct TeamBranchRowDb {
    pub(super) id: Uuid,
    pub(super) team_id: Option<Uuid>,
    pub(super) branch_id: Option<Uuid>,
    pub(super) activity_date: NaiveDate,
    pub(super) activity_type: String,
    pub(super) title: String,
    pub(super) activity_timestamp: DateTime<Utc>,
    pub(super) source_url: Option<String>,
}
