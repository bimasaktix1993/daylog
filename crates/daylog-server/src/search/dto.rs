use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use daylog_core::rbac::{AccessDenied, DataScope, Role, Subject};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use thiserror::Error;
use uuid::Uuid;

pub const DEFAULT_HISTORY_DAYS: i64 = 7;
pub const MAX_HISTORY_DAYS: i64 = 31;
pub const DEFAULT_PER_PAGE: i64 = 20;
pub const MAX_PER_PAGE: i64 = 100;

#[derive(Debug, Error)]

pub enum SearchError {
    #[error("access denied: {0}")]
    AccessDenied(#[from] AccessDenied),
    #[error("unauthorized")]
    Unauthorized,
    #[error("user not found")]
    NotFound,
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
}

impl IntoResponse for SearchError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            Self::AccessDenied(_) => (StatusCode::FORBIDDEN, "FORBIDDEN"),
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "UNAUTHORIZED"),
            Self::NotFound => (StatusCode::NOT_FOUND, "NOT_FOUND"),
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

#[derive(Debug, Clone, Default)]
pub struct SearchQuery {
    pub keyword: Option<String>,
    pub employee_id: Option<Uuid>,
    pub date_from: Option<NaiveDate>,
    pub date_to: Option<NaiveDate>,
    pub team_id: Option<Uuid>,
    pub dept_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub tag: Option<String>,
    pub source_slug: Option<String>,
    pub page: i64,
    pub per_page: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub kind: String,
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub entry_date: NaiveDate,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResponse {
    pub total_count: i64,
    pub page: i64,
    pub per_page: i64,
    pub hits: Vec<SearchHit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryDayItem {
    pub date: NaiveDate,
    pub status: String,
    pub diary_entry_id: Option<Uuid>,
    pub activity_count: i64,
    pub leave_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserHistoryResponse {
    pub user_id: Uuid,
    pub days: Vec<HistoryDayItem>,
}

/// Builds a consecutive chronological date window ending at `end_date` with length `days`
/// (default 7 days for weekly history view, always including empty dates).
pub fn build_history_date_window(end_date: NaiveDate, days: i64) -> Vec<NaiveDate> {
    let clamped = days.clamp(1, MAX_HISTORY_DAYS);
    let mut out = Vec::with_capacity(clamped as usize);
    for offset in (0..clamped).rev() {
        out.push(end_date - Duration::days(offset));
    }
    out
}

#[derive(Default)]
pub(super) struct SqlRbacScope {
    pub(super) allow_global: bool,
    pub(super) branch_ids: Vec<Uuid>,
    pub(super) dept_ids: Vec<Uuid>,
    pub(super) team_ids: Vec<Uuid>,
    pub(super) subordinate_ids: Vec<Uuid>,
    pub(super) self_user_id: Uuid,
}

pub(super) fn compile_sql_rbac_scope(subject: &Subject) -> SqlRbacScope {
    let mut scope = SqlRbacScope {
        self_user_id: subject.user_id,
        ..Default::default()
    };

    for assignment in &subject.roles {
        if assignment.role == Role::Administrator {
            continue;
        }
        match &assignment.scope {
            DataScope::OrgWide => scope.allow_global = true,
            DataScope::Branch(bid) => scope.branch_ids.push(*bid),
            DataScope::Department(did) => scope.dept_ids.push(*did),
            DataScope::AssignedTeams(tids) => scope.team_ids.extend(tids.iter().copied()),
            DataScope::DirectTeam if subject.team_peer_read_enabled => scope
                .team_ids
                .extend(subject.active_team_ids.iter().copied()),
            DataScope::OrgHierarchy => {
                scope
                    .subordinate_ids
                    .extend(subject.active_subordinate_ids.iter().copied());
            }
            _ => {}
        }
    }

    scope
}

#[derive(FromRow)]
pub(super) struct ReportingEdgeRow {
    pub(super) employee_id: Uuid,
    pub(super) manager_id: Uuid,
    pub(super) effective_from: DateTime<Utc>,
    pub(super) effective_to: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
pub(super) struct SearchHitRow {
    pub(super) id: Uuid,
    pub(super) user_id: Option<Uuid>,
    pub(super) entry_date: NaiveDate,
    pub(super) snippet: String,
}

#[derive(FromRow)]
pub(super) struct DiaryDayRow {
    pub(super) id: Uuid,
    pub(super) entry_date: NaiveDate,
    pub(super) status: String,
}

#[derive(FromRow)]
pub(super) struct LeaveDayRow {
    pub(super) leave_date: NaiveDate,
    pub(super) leave_type: String,
}

#[derive(FromRow)]
pub(super) struct ActivityDayCountRow {
    pub(super) activity_date: NaiveDate,
    pub(super) cnt: i64,
}
