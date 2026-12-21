use std::collections::{BTreeMap, BTreeSet};

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use chrono::{Datelike, NaiveDate, Weekday};
use daylog_core::compliance::{
    calculate_compliance, ComplianceSummary, DayComplianceInput, DiaryStatus,
};
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Row};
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
        let (status, msg) = match &self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, self.to_string()),
            Self::Forbidden(_) => (StatusCode::FORBIDDEN, self.to_string()),
            Self::InvalidRange(_) => (StatusCode::BAD_REQUEST, self.to_string()),
            Self::Database(_) => (StatusCode::INTERNAL_SERVER_ERROR, self.to_string()),
        };
        (status, Json(serde_json::json!({ "error": msg }))).into_response()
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
        let exists = sqlx::query_scalar::<_, bool>(
            r#"
            SELECT EXISTS(
                SELECT 1
                FROM user_roles
                WHERE user_id = $1
                  AND role_code = $2
                  AND is_active = TRUE
                  AND revoked_at IS NULL
            )
            "#,
        )
        .bind(user_id)
        .bind(role_code)
        .fetch_one(&self.pool)
        .await?;
        Ok(exists)
    }

    async fn build_user_days(
        &self,
        user_id: Uuid,
        dates: &[NaiveDate],
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<DayComplianceInput>, DashboardError> {
        let cal_rows = sqlx::query(
            r#"
            SELECT calendar_date, is_holiday, is_workday
            FROM work_calendars
            WHERE calendar_date BETWEEN $1 AND $2
            "#,
        )
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        let mut calendar: BTreeMap<NaiveDate, (bool, bool)> = BTreeMap::new();
        for r in cal_rows {
            let d: NaiveDate = r.get("calendar_date");
            calendar.insert(d, (r.get("is_holiday"), r.get("is_workday")));
        }

        let leave_rows = sqlx::query(
            r#"
            SELECT DISTINCT leave_date
            FROM leave_records
            WHERE user_id = $1
              AND leave_date BETWEEN $2 AND $3
              AND status = 'approved'
            "#,
        )
        .bind(user_id)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        let leave_dates: BTreeSet<NaiveDate> = leave_rows
            .into_iter()
            .map(|r| r.get("leave_date"))
            .collect();

        let diary_rows = sqlx::query(
            r#"
            SELECT entry_date, status
            FROM diary_entries
            WHERE user_id = $1
              AND entry_date BETWEEN $2 AND $3
            "#,
        )
        .bind(user_id)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        let mut diaries: BTreeMap<NaiveDate, DiaryStatus> = BTreeMap::new();
        for r in diary_rows {
            let d: NaiveDate = r.get("entry_date");
            let s: String = r.get("status");
            if let Some(status) = DiaryStatus::from_db(&s) {
                diaries.insert(d, status);
            }
        }

        let act_rows = sqlx::query(
            r#"
            SELECT DISTINCT activity_date
            FROM activity_items
            WHERE user_id = $1
              AND activity_date BETWEEN $2 AND $3
              AND is_deleted = FALSE
            "#,
        )
        .bind(user_id)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        let activity_dates: BTreeSet<NaiveDate> = act_rows
            .into_iter()
            .map(|r| r.get("activity_date"))
            .collect();

        let unknown_rows = sqlx::query(
            r#"
            SELECT DISTINCT presence_date
            FROM presence_records
            WHERE user_id = $1
              AND presence_date BETWEEN $2 AND $3
              AND presence_status = 'unknown'
            "#,
        )
        .bind(user_id)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        let unknown_dates: BTreeSet<NaiveDate> = unknown_rows
            .into_iter()
            .map(|r| r.get("presence_date"))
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
        let member_rows = sqlx::query(
            r#"
            SELECT DISTINCT u.id, u.full_name
            FROM users u
            WHERE u.status = 'active'
              AND (
                u.id IN (
                    SELECT employee_id
                    FROM reporting_relationships
                    WHERE manager_id = $1
                      AND effective_to IS NULL
                )
                OR u.id IN (
                    SELECT tm2.user_id
                    FROM team_memberships tm1
                    JOIN team_memberships tm2 ON tm1.team_id = tm2.team_id
                    JOIN teams t ON t.id = tm1.team_id
                    WHERE tm1.user_id = $1
                      AND tm1.team_role IN ('lead', 'viewer')
                      AND t.status = 'active'
                )
              )
            ORDER BY u.full_name ASC
            "#,
        )
        .bind(manager_id)
        .fetch_all(&self.pool)
        .await?;

        let mut all_days = Vec::new();
        let mut members = Vec::with_capacity(member_rows.len());
        let mut open_draft_count = 0usize;
        let mut integration_only_day_count = 0usize;

        for row in member_rows {
            let member_id: Uuid = row.get("id");
            let full_name: String = row.get("full_name");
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

        let active_user_ids: Vec<Uuid> = sqlx::query_scalar(
            r#"SELECT id FROM users WHERE status = 'active' ORDER BY created_at ASC"#,
        )
        .fetch_all(&self.pool)
        .await?;
        let active_users_count = active_user_ids.len() as i64;

        let mut all_days = Vec::new();
        for uid in active_user_ids {
            let days = self.build_user_days(uid, &dates, from, to).await?;
            all_days.extend(days);
        }
        let aggregate_compliance = calculate_compliance(&all_days);

        let published_or_locked_entries_count: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
            FROM diary_entries
            WHERE entry_date BETWEEN $1 AND $2
              AND status IN ('published', 'locked')
            "#,
        )
        .bind(from)
        .bind(to)
        .fetch_one(&self.pool)
        .await?;

        let draft_entries_count: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
            FROM diary_entries
            WHERE entry_date BETWEEN $1 AND $2
              AND status = 'draft'
            "#,
        )
        .bind(from)
        .bind(to)
        .fetch_one(&self.pool)
        .await?;

        let failed_events_count: i64 = sqlx::query_scalar(
            r#"SELECT COUNT(*) FROM integration_events WHERE payload_status = 'failed'"#,
        )
        .fetch_one(&self.pool)
        .await?;

        let queued_for_mapping_count: i64 = sqlx::query_scalar(
            r#"SELECT COUNT(*) FROM integration_events WHERE payload_status = 'queued_for_mapping'"#,
        )
        .fetch_one(&self.pool)
        .await?;

        let latest_nusawork_sync_status: Option<String> = sqlx::query_scalar(
            r#"SELECT status FROM nusawork_sync_runs ORDER BY started_at DESC LIMIT 1"#,
        )
        .fetch_optional(&self.pool)
        .await?;

        let degraded_sync_runs_count: i64 = sqlx::query_scalar(
            r#"SELECT COUNT(*) FROM nusawork_sync_runs WHERE status IN ('degraded', 'failed')"#,
        )
        .fetch_one(&self.pool)
        .await?;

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
