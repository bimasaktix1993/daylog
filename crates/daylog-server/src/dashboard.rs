use std::collections::{BTreeMap, BTreeSet};

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use chrono::{Datelike, NaiveDate, Weekday};
use daylog_core::compliance::{
    calculate_compliance, ComplianceSummary, DayComplianceInput, DiaryStatus,
};
use daylog_db::org::OrgRepository;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum DashboardError {
    #[error("unauthorized")]
    Unauthorized,
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("invalid date range: {0}")]
    InvalidRange(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

impl IntoResponse for DashboardError {
    fn into_response(self) -> Response {
        crate::error::AppError::from(self).into_response()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct DashboardQuery {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemberDashboardResponse {
    pub user_id: Uuid,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub compliance: ComplianceSummary,
    pub pending_draft_dates: Vec<NaiveDate>,
    pub integration_activity_days: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct TeamMemberCompliance {
    pub user_id: Uuid,
    pub full_name: String,
    pub compliance: ComplianceSummary,
}

#[derive(Debug, Clone, Serialize)]
pub struct ManagerDashboardResponse {
    pub manager_id: Uuid,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub team_compliance: ComplianceSummary,
    pub members: Vec<TeamMemberCompliance>,
    pub open_draft_count: usize,
    pub integration_only_day_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct AdminDashboardResponse {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub active_users_count: i64,
    pub published_or_locked_entries_count: i64,
    pub draft_entries_count: i64,
    pub aggregate_compliance: ComplianceSummary,
    pub integration_health: IntegrationHealthSummary,
}

#[derive(Debug, Clone, Serialize)]
pub struct IntegrationHealthSummary {
    pub failed_events_count: i64,
    pub queued_for_mapping_count: i64,
    pub latest_nusawork_sync_status: Option<String>,
    pub degraded_sync_runs_count: i64,
}

#[derive(Clone)]
pub struct DashboardService {
    pool: PgPool,
}

impl DashboardService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    fn repo(&self) -> OrgRepository {
        OrgRepository::new(self.pool.clone())
    }

    fn validate_range(from: NaiveDate, to: NaiveDate) -> Result<Vec<NaiveDate>, DashboardError> {
        if to < from {
            return Err(DashboardError::InvalidRange(
                "`to` must be greater than or equal to `from`".to_string(),
            ));
        }
        let span = (to - from).num_days();
        if span > 366 {
            return Err(DashboardError::InvalidRange(
                "date range cannot exceed 366 days".to_string(),
            ));
        }
        let mut dates = Vec::with_capacity((span + 1) as usize);
        let mut d = from;
        while d <= to {
            dates.push(d);
            match d.succ_opt() {
                Some(next) => d = next,
                None => break,
            }
        }
        Ok(dates)
    }

    async fn has_role(&self, user_id: Uuid, role_code: &str) -> Result<bool, DashboardError> {
        let exists = self.repo().has_active_role(user_id, role_code).await?;
        Ok(exists)
    }

    async fn build_user_days(
        &self,
        user_id: Uuid,
        dates: &[NaiveDate],
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<DayComplianceInput>, DashboardError> {
        let repo = self.repo();
        let cal_rows = repo.calendar_flags(from, to).await?;
        let mut calendar: BTreeMap<NaiveDate, (bool, bool)> = BTreeMap::new();
        for r in cal_rows {
            calendar.insert(r.calendar_date, (r.is_holiday, r.is_workday));
        }

        let leave_dates: BTreeSet<NaiveDate> = repo
            .approved_leave_dates(user_id, from, to)
            .await?
            .into_iter()
            .collect();

        let diary_rows = repo.diary_statuses(user_id, from, to).await?;
        let mut diaries: BTreeMap<NaiveDate, DiaryStatus> = BTreeMap::new();
        for r in diary_rows {
            if let Some(status) = DiaryStatus::from_db(&r.status) {
                diaries.insert(r.entry_date, status);
            }
        }

        let activity_dates: BTreeSet<NaiveDate> = repo
            .integration_activity_dates(user_id, from, to)
            .await?
            .into_iter()
            .collect();

        let unknown_dates: BTreeSet<NaiveDate> = repo
            .unknown_presence_dates(user_id, from, to)
            .await?
            .into_iter()
            .collect();

        let inputs = dates
            .iter()
            .copied()
            .map(|date| {
                let is_weekend = matches!(date.weekday(), Weekday::Sat | Weekday::Sun);
                let (is_holiday, is_unscheduled) = match calendar.get(&date) {
                    Some(&(holiday, workday)) => (holiday, !workday),
                    None => (false, is_weekend),
                };
                DayComplianceInput {
                    date,
                    is_holiday,
                    is_unscheduled,
                    is_on_leave: leave_dates.contains(&date),
                    is_status_unknown: unknown_dates.contains(&date),
                    diary_status: diaries.get(&date).copied(),
                    has_integration_activity: activity_dates.contains(&date),
                }
            })
            .collect();

        Ok(inputs)
    }

    pub async fn member_dashboard(
        &self,
        user_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<MemberDashboardResponse, DashboardError> {
        let dates = Self::validate_range(from, to)?;
        let days = self.build_user_days(user_id, &dates, from, to).await?;
        let pending_draft_dates = days
            .iter()
            .filter(|d| d.diary_status == Some(DiaryStatus::Draft))
            .map(|d| d.date)
            .collect();
        let integration_activity_days = days.iter().filter(|d| d.has_integration_activity).count();
        let compliance = calculate_compliance(&days);

        Ok(MemberDashboardResponse {
            user_id,
            from,
            to,
            compliance,
            pending_draft_dates,
            integration_activity_days,
        })
    }

    pub async fn manager_dashboard(
        &self,
        manager_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<ManagerDashboardResponse, DashboardError> {
        let is_manager = self.has_role(manager_id, "manager").await?;
        let is_viewer = self.has_role(manager_id, "viewer").await?;
        if !is_manager && !is_viewer {
            return Err(DashboardError::Forbidden(
                "manager or viewer role required".to_string(),
            ));
        }

        let dates = Self::validate_range(from, to)?;

        // Scope strictly to active direct/dotted/delegated reports and shared active teams.
        let member_rows = self.repo().manager_scope_members(manager_id).await?;

        let mut all_days = Vec::new();
        let mut members = Vec::with_capacity(member_rows.len());
        let mut open_draft_count = 0usize;
        let mut integration_only_day_count = 0usize;

        for row in member_rows {
            let member_id = row.id;
            let full_name = row.full_name;
            let days = self.build_user_days(member_id, &dates, from, to).await?;
            let compliance = calculate_compliance(&days);
            open_draft_count += compliance.draft_days;
            integration_only_day_count += compliance.integration_only_days;
            all_days.extend(days);
            members.push(TeamMemberCompliance {
                user_id: member_id,
                full_name,
                compliance,
            });
        }

        let team_compliance = calculate_compliance(&all_days);

        Ok(ManagerDashboardResponse {
            manager_id,
            from,
            to,
            team_compliance,
            members,
            open_draft_count,
            integration_only_day_count,
        })
    }

    /// Admin dashboard exposes ONLY aggregate compliance metadata and integration health.
    /// It never reads diary content (`content_html` / `content_json`) — RBAC Scenario 7.
    pub async fn admin_dashboard(
        &self,
        admin_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<AdminDashboardResponse, DashboardError> {
        if !self.has_role(admin_id, "admin").await? {
            return Err(DashboardError::Forbidden("admin role required".to_string()));
        }
        let dates = Self::validate_range(from, to)?;

        let repo = self.repo();
        let active_user_ids: Vec<Uuid> = repo.active_user_ids().await?;
        let active_users_count = active_user_ids.len() as i64;

        let mut all_days = Vec::new();
        for uid in active_user_ids {
            let days = self.build_user_days(uid, &dates, from, to).await?;
            all_days.extend(days);
        }
        let aggregate_compliance = calculate_compliance(&all_days);

        let published_or_locked_entries_count =
            repo.count_published_or_locked_entries(from, to).await?;

        let draft_entries_count = repo.count_draft_entries(from, to).await?;

        let failed_events_count = repo.count_failed_integration_events().await?;

        let queued_for_mapping_count = repo.count_queued_for_mapping_events().await?;

        let latest_nusawork_sync_status = repo.latest_nusawork_sync_status().await?;

        let degraded_sync_runs_count = repo.count_degraded_sync_runs().await?;

        Ok(AdminDashboardResponse {
            from,
            to,
            active_users_count,
            published_or_locked_entries_count,
            draft_entries_count,
            aggregate_compliance,
            integration_health: IntegrationHealthSummary {
                failed_events_count,
                queued_for_mapping_count,
                latest_nusawork_sync_status,
                degraded_sync_runs_count,
            },
        })
    }
}

fn extract_actor_id(headers: &HeaderMap) -> Result<Uuid, DashboardError> {
    headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(DashboardError::Unauthorized)
}

async fn get_member_dashboard(
    State(service): State<DashboardService>,
    headers: HeaderMap,
    Query(query): Query<DashboardQuery>,
) -> Result<Json<MemberDashboardResponse>, DashboardError> {
    let user_id = extract_actor_id(&headers)?;
    Ok(Json(
        service
            .member_dashboard(user_id, query.from, query.to)
            .await?,
    ))
}

async fn get_manager_dashboard(
    State(service): State<DashboardService>,
    headers: HeaderMap,
    Query(query): Query<DashboardQuery>,
) -> Result<Json<ManagerDashboardResponse>, DashboardError> {
    let manager_id = extract_actor_id(&headers)?;
    Ok(Json(
        service
            .manager_dashboard(manager_id, query.from, query.to)
            .await?,
    ))
}

async fn get_admin_dashboard(
    State(service): State<DashboardService>,
    headers: HeaderMap,
    Query(query): Query<DashboardQuery>,
) -> Result<Json<AdminDashboardResponse>, DashboardError> {
    let admin_id = extract_actor_id(&headers)?;
    Ok(Json(
        service
            .admin_dashboard(admin_id, query.from, query.to)
            .await?,
    ))
}

pub fn dashboard_router(service: DashboardService) -> Router {
    Router::new()
        .route("/api/v1/dashboard/member", get(get_member_dashboard))
        .route("/api/v1/dashboard/manager", get(get_manager_dashboard))
        .route("/api/v1/dashboard/admin", get(get_admin_dashboard))
        .with_state(service)
}
