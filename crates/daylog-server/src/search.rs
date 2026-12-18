use std::collections::{HashMap, HashSet};

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc, Weekday};
use daylog_core::rbac::{
    authorize, resolve_active_subordinates, AccessDenied, DataScope, DenyReason, DiaryResource,
    DiaryStatus, Operation, ReportingEdge, ResourceTarget, Role, RoleAssignment, Subject,
    UserStatus,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{FromRow, PgPool};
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
struct SqlRbacScope {
    allow_global: bool,
    branch_ids: Vec<Uuid>,
    dept_ids: Vec<Uuid>,
    team_ids: Vec<Uuid>,
    subordinate_ids: Vec<Uuid>,
    self_user_id: Uuid,
}

fn compile_sql_rbac_scope(subject: &Subject) -> SqlRbacScope {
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
struct ReportingEdgeRow {
    employee_id: Uuid,
    manager_id: Uuid,
    effective_from: DateTime<Utc>,
    effective_to: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct SearchHitRow {
    id: Uuid,
    user_id: Option<Uuid>,
    entry_date: NaiveDate,
    snippet: String,
}

#[derive(FromRow)]
struct DiaryDayRow {
    id: Uuid,
    entry_date: NaiveDate,
    status: String,
}

#[derive(FromRow)]
struct LeaveDayRow {
    leave_date: NaiveDate,
    leave_type: String,
}

#[derive(FromRow)]
struct ActivityDayCountRow {
    activity_date: NaiveDate,
    cnt: i64,
}

pub struct SearchService<'a> {
    pool: &'a PgPool,
}

impl<'a> SearchService<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    async fn load_subject(&self, user_id: Uuid) -> Result<Subject, SearchError> {
        let status_str: Option<String> =
            sqlx::query_scalar("SELECT status FROM users WHERE id = $1")
                .bind(user_id)
                .fetch_optional(self.pool)
                .await?;
        let Some(status_str) = status_str else {
            return Err(SearchError::Unauthorized);
        };
        let status = if status_str == "active" {
            UserStatus::Active
        } else {
            UserStatus::Inactive
        };

        let role_rows: Vec<(String, String, Option<Uuid>)> = sqlx::query_as(
            r#"
            SELECT role_code, scope_type, scope_target_id
            FROM user_roles
            WHERE user_id = $1 AND is_active = TRUE AND revoked_at IS NULL
            "#,
        )
        .bind(user_id)
        .fetch_all(self.pool)
        .await?;

        let mut roles = Vec::with_capacity(role_rows.len());
        for (role_code, scope_type, scope_target_id) in role_rows {
            if let (Some(role), Ok(scope)) = (
                Role::from_db_code(&role_code),
                DataScope::from_db_scope(&scope_type, scope_target_id),
            ) {
                roles.push(RoleAssignment::new(role, scope));
            }
        }

        let team_ids: Vec<Uuid> = sqlx::query_scalar(
            r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#,
        )
        .bind(user_id)
        .fetch_all(self.pool)
        .await?;

        let edge_rows = sqlx::query_as::<_, ReportingEdgeRow>(
            "SELECT employee_id, manager_id, effective_from, effective_to FROM reporting_relationships",
        )
        .fetch_all(self.pool)
        .await?;
        let edges: Vec<ReportingEdge> = edge_rows
            .into_iter()
            .map(|r| ReportingEdge {
                employee_id: r.employee_id,
                manager_id: r.manager_id,
                effective_from: r.effective_from,
                effective_to: r.effective_to,
            })
            .collect();
        let active_subordinate_ids = resolve_active_subordinates(user_id, &edges, Utc::now());

        Ok(Subject {
            user_id,
            status,
            roles,
            active_team_ids: team_ids.into_iter().collect(),
            team_peer_read_enabled: true,
            active_subordinate_ids,
        })
    }

    /// Executes full-text search across diary entries (with comment & activity filters).
    /// RBAC filtering and draft privacy are enforced in SQL **before** `COUNT(*)`, pagination,
    /// and `ts_headline` snippet generation to guarantee zero leakage (FR-SRCH-001).
    pub async fn search(
        &self,
        actor_id: Uuid,
        query: SearchQuery,
    ) -> Result<SearchResponse, SearchError> {
        let subject = self.load_subject(actor_id).await?;
        if subject.status != UserStatus::Active {
            return Err(SearchError::AccessDenied(AccessDenied::forbidden(
                DenyReason::ActorInactive,
            )));
        }

        if !subject.roles.iter().any(|r| r.role != Role::Administrator) {
            return Err(SearchError::AccessDenied(AccessDenied::forbidden(
                DenyReason::AdminCannotReadDiaryContent,
            )));
        }

        let scope = compile_sql_rbac_scope(&subject);
        let page = query.page.max(1);
        let per_page = if query.per_page <= 0 {
            DEFAULT_PER_PAGE
        } else {
            query.per_page.clamp(1, MAX_PER_PAGE)
        };
        let offset = (page - 1) * per_page;

        let kw = query
            .keyword
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let tag_filter = query
            .tag
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        let source_filter = query
            .source_slug
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let total_count: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(DISTINCT de.id)::BIGINT
            FROM diary_entries de
            INNER JOIN users u ON u.id = de.user_id
            WHERE (de.status IN ('published', 'locked') OR de.user_id = $1)
              AND (
                  $2 = TRUE
                  OR de.user_id = $1
                  OR de.user_id = ANY($3)
                  OR u.primary_branch_id = ANY($4)
                  OR u.primary_dept_id = ANY($5)
                  OR EXISTS (
                      SELECT 1 FROM team_memberships tm
                      WHERE tm.user_id = de.user_id AND tm.team_id = ANY($6)
                  )
              )
              AND ($7::UUID IS NULL OR de.user_id = $7)
              AND ($8::DATE IS NULL OR de.entry_date >= $8)
              AND ($9::DATE IS NULL OR de.entry_date <= $9)
              AND ($10::UUID IS NULL OR u.primary_branch_id = $10)
              AND ($11::UUID IS NULL OR u.primary_dept_id = $11)
              AND (
                  $12::UUID IS NULL OR EXISTS (
                      SELECT 1 FROM team_memberships tm
                      WHERE tm.user_id = de.user_id AND tm.team_id = $12
                  )
              )
              AND (
                  $13::TEXT IS NULL OR EXISTS (
                      SELECT 1 FROM tags tg
                      WHERE tg.diary_entry_id = de.id AND tg.tag_name = $13
                  )
              )
              AND (
                  $14::TEXT IS NULL OR EXISTS (
                      SELECT 1 FROM activity_items ai
                      INNER JOIN integration_sources s ON s.id = ai.integration_source_id
                      WHERE ai.user_id = de.user_id
                        AND ai.activity_date = de.entry_date
                        AND ai.is_deleted = FALSE
                        AND s.slug = $14
                  )
              )
              AND (
                  $15::TEXT IS NULL
                  OR to_tsvector('simple', COALESCE(de.content_html, '')) @@ plainto_tsquery('simple', $15)
                  OR EXISTS (
                      SELECT 1 FROM comments c
                      WHERE c.diary_entry_id = de.id
                        AND to_tsvector('simple', COALESCE(c.body, '')) @@ plainto_tsquery('simple', $15)
                  )
                  OR EXISTS (
                      SELECT 1 FROM activity_items ai
                      WHERE ai.user_id = de.user_id
                        AND ai.activity_date = de.entry_date
                        AND ai.is_deleted = FALSE
                        AND to_tsvector('simple', COALESCE(ai.title, '') || ' ' || COALESCE(ai.description, ''))
                            @@ plainto_tsquery('simple', $15)
                  )
              )
            "#,
        )
        .bind(scope.self_user_id)
        .bind(scope.allow_global)
        .bind(&scope.subordinate_ids)
        .bind(&scope.branch_ids)
        .bind(&scope.dept_ids)
        .bind(&scope.team_ids)
        .bind(query.employee_id)
        .bind(query.date_from)
        .bind(query.date_to)
        .bind(query.branch_id)
        .bind(query.dept_id)
        .bind(query.team_id)
        .bind(tag_filter.as_deref())
        .bind(source_filter)
        .bind(kw)
        .fetch_one(self.pool)
        .await?;

        let rows = sqlx::query_as::<_, SearchHitRow>(
            r#"
            SELECT
                de.id,
                de.user_id,
                de.entry_date,
                CASE
                    WHEN $15::TEXT IS NOT NULL THEN
                        ts_headline('simple', COALESCE(de.content_html, ''), plainto_tsquery('simple', $15))
                    ELSE LEFT(COALESCE(de.content_html, ''), 180)
                END AS snippet
            FROM diary_entries de
            INNER JOIN users u ON u.id = de.user_id
            WHERE (de.status IN ('published', 'locked') OR de.user_id = $1)
              AND (
                  $2 = TRUE
                  OR de.user_id = $1
                  OR de.user_id = ANY($3)
                  OR u.primary_branch_id = ANY($4)
                  OR u.primary_dept_id = ANY($5)
                  OR EXISTS (
                      SELECT 1 FROM team_memberships tm
                      WHERE tm.user_id = de.user_id AND tm.team_id = ANY($6)
                  )
              )
              AND ($7::UUID IS NULL OR de.user_id = $7)
              AND ($8::DATE IS NULL OR de.entry_date >= $8)
              AND ($9::DATE IS NULL OR de.entry_date <= $9)
              AND ($10::UUID IS NULL OR u.primary_branch_id = $10)
              AND ($11::UUID IS NULL OR u.primary_dept_id = $11)
              AND (
                  $12::UUID IS NULL OR EXISTS (
                      SELECT 1 FROM team_memberships tm
                      WHERE tm.user_id = de.user_id AND tm.team_id = $12
                  )
              )
              AND (
                  $13::TEXT IS NULL OR EXISTS (
                      SELECT 1 FROM tags tg
                      WHERE tg.diary_entry_id = de.id AND tg.tag_name = $13
                  )
              )
              AND (
                  $14::TEXT IS NULL OR EXISTS (
                      SELECT 1 FROM activity_items ai
                      INNER JOIN integration_sources s ON s.id = ai.integration_source_id
                      WHERE ai.user_id = de.user_id
                        AND ai.activity_date = de.entry_date
                        AND ai.is_deleted = FALSE
                        AND s.slug = $14
                  )
              )
              AND (
                  $15::TEXT IS NULL
                  OR to_tsvector('simple', COALESCE(de.content_html, '')) @@ plainto_tsquery('simple', $15)
                  OR EXISTS (
                      SELECT 1 FROM comments c
                      WHERE c.diary_entry_id = de.id
                        AND to_tsvector('simple', COALESCE(c.body, '')) @@ plainto_tsquery('simple', $15)
                  )
                  OR EXISTS (
                      SELECT 1 FROM activity_items ai
                      WHERE ai.user_id = de.user_id
                        AND ai.activity_date = de.entry_date
                        AND ai.is_deleted = FALSE
                        AND to_tsvector('simple', COALESCE(ai.title, '') || ' ' || COALESCE(ai.description, ''))
                            @@ plainto_tsquery('simple', $15)
                  )
              )
            ORDER BY de.entry_date DESC, de.updated_at DESC
            LIMIT $16 OFFSET $17
            "#,
        )
        .bind(scope.self_user_id)
        .bind(scope.allow_global)
        .bind(&scope.subordinate_ids)
        .bind(&scope.branch_ids)
        .bind(&scope.dept_ids)
        .bind(&scope.team_ids)
        .bind(query.employee_id)
        .bind(query.date_from)
        .bind(query.date_to)
        .bind(query.branch_id)
        .bind(query.dept_id)
        .bind(query.team_id)
        .bind(tag_filter.as_deref())
        .bind(source_filter)
        .bind(kw)
        .bind(per_page)
        .bind(offset)
        .fetch_all(self.pool)
        .await?;

        let hits = rows
            .into_iter()
            .map(|r| SearchHit {
                kind: "diary_entry".to_string(),
                id: r.id,
                user_id: r.user_id,
                entry_date: r.entry_date,
                snippet: r.snippet,
            })
            .collect();

        Ok(SearchResponse {
            total_count,
            page,
            per_page,
            hits,
        })
    }

    /// Returns daily/weekly history for `target_user_id` (default 7 days ending at `end_date`),
    /// always including empty dates with leave/holiday/weekend statuses (FR-SRCH-001).
    pub async fn get_history(
        &self,
        actor_id: Uuid,
        target_user_id: Uuid,
        end_date: NaiveDate,
        days: Option<i64>,
    ) -> Result<UserHistoryResponse, SearchError> {
        let target_meta: Option<(Option<Uuid>, Option<Uuid>)> =
            sqlx::query_as("SELECT primary_branch_id, primary_dept_id FROM users WHERE id = $1")
                .bind(target_user_id)
                .fetch_optional(self.pool)
                .await?;
        let Some((branch_id, dept_id)) = target_meta else {
            return Err(SearchError::NotFound);
        };

        let target_teams: Vec<Uuid> = sqlx::query_scalar(
            r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#,
        )
        .bind(target_user_id)
        .fetch_all(self.pool)
        .await?;

        let subject = self.load_subject(actor_id).await?;
        let probe = DiaryResource {
            owner_id: target_user_id,
            owner_branch_id: branch_id,
            owner_dept_id: dept_id,
            owner_team_ids: target_teams.into_iter().collect(),
            status: DiaryStatus::Published,
        };
        authorize(
            &subject,
            Operation::ReadDiary,
            &ResourceTarget::Diary(probe),
        )?;

        let window = build_history_date_window(end_date, days.unwrap_or(DEFAULT_HISTORY_DAYS));
        let start_date = window[0];
        let last_date = window[window.len() - 1];

        let diary_rows = sqlx::query_as::<_, DiaryDayRow>(
            r#"
            SELECT id, entry_date, status
            FROM diary_entries
            WHERE user_id = $1 AND entry_date >= $2 AND entry_date <= $3
            "#,
        )
        .bind(target_user_id)
        .bind(start_date)
        .bind(last_date)
        .fetch_all(self.pool)
        .await?;
        let mut diary_map: HashMap<NaiveDate, DiaryDayRow> = HashMap::new();
        for d in diary_rows {
            diary_map.insert(d.entry_date, d);
        }

        let leave_rows = sqlx::query_as::<_, LeaveDayRow>(
            r#"
            SELECT leave_date, leave_type
            FROM leave_records
            WHERE user_id = $1 AND leave_date >= $2 AND leave_date <= $3 AND status = 'approved'
            "#,
        )
        .bind(target_user_id)
        .bind(start_date)
        .bind(last_date)
        .fetch_all(self.pool)
        .await?;
        let mut leave_map: HashMap<NaiveDate, String> = HashMap::new();
        for l in leave_rows {
            leave_map.insert(l.leave_date, l.leave_type);
        }

        let holidays: HashSet<NaiveDate> = sqlx::query_scalar(
            r#"
            SELECT calendar_date
            FROM work_calendars
            WHERE is_holiday = TRUE AND calendar_date >= $1 AND calendar_date <= $2
            "#,
        )
        .bind(start_date)
        .bind(last_date)
        .fetch_all(self.pool)
        .await?
        .into_iter()
        .collect();

        let act_rows = sqlx::query_as::<_, ActivityDayCountRow>(
            r#"
            SELECT activity_date, COUNT(*)::BIGINT AS cnt
            FROM activity_items
            WHERE user_id = $1
              AND is_deleted = FALSE
              AND activity_date >= $2 AND activity_date <= $3
            GROUP BY activity_date
            "#,
        )
        .bind(target_user_id)
        .bind(start_date)
        .bind(last_date)
        .fetch_all(self.pool)
        .await?;
        let mut act_map: HashMap<NaiveDate, i64> = HashMap::new();
        for a in act_rows {
            act_map.insert(a.activity_date, a.cnt);
        }

        let mut items = Vec::with_capacity(window.len());
        for date in window {
            let activity_count = act_map.get(&date).copied().unwrap_or(0);
            let leave_type = leave_map.get(&date).cloned();
            let (status, diary_entry_id) = if let Some(d) = diary_map.get(&date) {
                match d.status.as_str() {
                    "published" | "locked" => ("filled".to_string(), Some(d.id)),
                    "draft" => {
                        let visible = if actor_id == target_user_id {
                            Some(d.id)
                        } else {
                            None
                        };
                        ("draft_private".to_string(), visible)
                    }
                    _ => ("missing".to_string(), None),
                }
            } else if leave_type.is_some() {
                ("on_leave".to_string(), None)
            } else if holidays.contains(&date) {
                ("holiday".to_string(), None)
            } else if matches!(date.weekday(), Weekday::Sat | Weekday::Sun) {
                ("unscheduled".to_string(), None)
            } else if activity_count > 0 {
                ("integration_only".to_string(), None)
            } else {
                ("missing".to_string(), None)
            };

            items.push(HistoryDayItem {
                date,
                status,
                diary_entry_id,
                activity_count,
                leave_type,
            });
        }

        Ok(UserHistoryResponse {
            user_id: target_user_id,
            days: items,
        })
    }
}

#[derive(Debug, Deserialize)]
struct SearchHttpQuery {
    q: Option<String>,
    employee_id: Option<Uuid>,
    date_from: Option<NaiveDate>,
    date_to: Option<NaiveDate>,
    team_id: Option<Uuid>,
    dept_id: Option<Uuid>,
    branch_id: Option<Uuid>,
    tag: Option<String>,
    source: Option<String>,
    page: Option<i64>,
    per_page: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct HistoryHttpQuery {
    end_date: Option<NaiveDate>,
    days: Option<i64>,
}

async fn api_search(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Query(q): Query<SearchHttpQuery>,
) -> Result<Json<SearchResponse>, SearchError> {
    let actor_id = headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s.trim()).ok())
        .ok_or(SearchError::Unauthorized)?;

    let svc = SearchService::new(&pool);
    let res = svc
        .search(
            actor_id,
            SearchQuery {
                keyword: q.q,
                employee_id: q.employee_id,
                date_from: q.date_from,
                date_to: q.date_to,
                team_id: q.team_id,
                dept_id: q.dept_id,
                branch_id: q.branch_id,
                tag: q.tag,
                source_slug: q.source,
                page: q.page.unwrap_or(1),
                per_page: q.per_page.unwrap_or(DEFAULT_PER_PAGE),
            },
        )
        .await?;
    Ok(Json(res))
}

async fn api_history(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(user_id): Path<Uuid>,
    Query(q): Query<HistoryHttpQuery>,
) -> Result<Json<UserHistoryResponse>, SearchError> {
    let actor_id = headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s.trim()).ok())
        .ok_or(SearchError::Unauthorized)?;

    let end_date = q.end_date.unwrap_or_else(|| Utc::now().date_naive());
    let svc = SearchService::new(&pool);
    let res = svc.get_history(actor_id, user_id, end_date, q.days).await?;
    Ok(Json(res))
}

pub fn build_search_router(pool: PgPool) -> Router {
    Router::new()
        .route("/api/v1/search", get(api_search))
        .route("/api/v1/history/:user_id", get(api_history))
        .with_state(pool)
}
