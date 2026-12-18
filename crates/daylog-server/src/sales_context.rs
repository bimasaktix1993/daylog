use std::collections::HashSet;
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Days, NaiveDate, Utc};
use daylog_core::rbac::{
    authorize, resolve_active_subordinates, AccessDenied, DataScope, DiaryResource, DiaryStatus,
    Operation, ReportingEdge, ResourceTarget, Role, RoleAssignment, Subject, UserStatus,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as JsonValue};
use sqlx::{FromRow, PgPool};
use thiserror::Error;
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

pub const DEFAULT_DAYS_AHEAD: i64 = 7;
pub const MAX_DAYS_AHEAD: i64 = 30;

#[derive(Debug, Error)]
pub enum SalesContextError {
    #[error("access denied: {0}")]
    AccessDenied(#[from] AccessDenied),
    #[error("unauthorized")]
    Unauthorized,
    #[error("sales employee not found")]
    NotFound,
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
}

impl IntoResponse for SalesContextError {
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

#[derive(Debug, Clone)]
pub struct CrmClientConfig {
    pub base_url: String,
    pub timeout: Duration,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SalesContextItem {
    pub source: String,
    pub external_id: String,
    pub activity_type: String,
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    pub scheduled_at: DateTime<Utc>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub metadata: JsonValue,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SalesContextResponse {
    pub nik: String,
    pub window_start: NaiveDate,
    pub window_end: NaiveDate,
    pub days_ahead: i64,
    pub read_only: bool,
    pub crm_status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
    pub new_leads: Vec<SalesContextItem>,
    pub activity_logs: Vec<SalesContextItem>,
    pub upcoming_plans: Vec<SalesContextItem>,
}

#[derive(Debug, Clone, Deserialize)]
struct RemoteCrmItem {
    external_id: String,
    activity_type: String,
    title: String,
    #[serde(default)]
    description: Option<String>,
    scheduled_at: String,
    #[serde(default)]
    source_url: Option<String>,
    #[serde(default)]
    metadata: JsonValue,
}

#[derive(Debug, Clone, Deserialize)]
struct RemoteCrmPayload {
    #[serde(default)]
    new_leads: Vec<RemoteCrmItem>,
    #[serde(default)]
    activity_logs: Vec<RemoteCrmItem>,
    #[serde(default)]
    upcoming_plans: Vec<RemoteCrmItem>,
}

#[derive(FromRow)]
struct SalesUserRow {
    id: Uuid,
    nik: String,
    primary_branch_id: Option<Uuid>,
    primary_dept_id: Option<Uuid>,
}

#[derive(FromRow)]
struct LocalActivityRow {
    external_id: String,
    activity_type: String,
    title: String,
    description: Option<String>,
    activity_date: NaiveDate,
    activity_timestamp: DateTime<Utc>,
    source_url: Option<String>,
    status: String,
    metadata: JsonValue,
}

#[derive(FromRow)]
struct ReportingEdgeRow {
    employee_id: Uuid,
    manager_id: Uuid,
    effective_from: DateTime<Utc>,
    effective_to: Option<DateTime<Utc>>,
}

fn is_within_window(date: NaiveDate, start: NaiveDate, end: NaiveDate) -> bool {
    date >= start && date <= end
}

fn is_lead_type(activity_type: &str) -> bool {
    let lower = activity_type.to_ascii_lowercase();
    lower.contains("lead") || lower.contains("prospect")
}

fn is_plan_type(activity_type: &str, status: &str) -> bool {
    let lower_type = activity_type.to_ascii_lowercase();
    let lower_status = status.to_ascii_lowercase();
    lower_status == "scheduled" || lower_type.contains("plan") || lower_type.contains("upcoming")
}

fn convert_remote_item(raw: RemoteCrmItem) -> Option<SalesContextItem> {
    let parsed = DateTime::parse_from_rfc3339(raw.scheduled_at.trim())
        .ok()?
        .with_timezone(&Utc);
    Some(SalesContextItem {
        source: "crm_live".to_string(),
        external_id: raw.external_id,
        activity_type: raw.activity_type,
        title: raw.title,
        description: raw.description,
        scheduled_at: parsed,
        source_url: raw.source_url,
        metadata: raw.metadata,
    })
}

pub struct SalesContextService<'a> {
    pool: &'a PgPool,
    crm: Option<CrmClientConfig>,
}

impl<'a> SalesContextService<'a> {
    pub fn new(pool: &'a PgPool, crm: Option<CrmClientConfig>) -> Self {
        Self { pool, crm }
    }

    async fn load_subject(&self, user_id: Uuid) -> Result<Subject, SalesContextError> {
        let status_str: Option<String> =
            sqlx::query_scalar("SELECT status FROM users WHERE id = $1")
                .bind(user_id)
                .fetch_optional(self.pool)
                .await?;
        let Some(status_str) = status_str else {
            return Err(SalesContextError::NotFound);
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

    async fn fetch_remote_crm(
        &self,
        cfg: &CrmClientConfig,
        nik: &str,
        days_ahead: i64,
    ) -> Result<RemoteCrmPayload, String> {
        let client = reqwest::Client::builder()
            .timeout(cfg.timeout)
            .build()
            .map_err(|e| format!("CRM client error: {e}"))?;
        let url = format!(
            "{}/api/sales/{}/context?days_ahead={}",
            cfg.base_url.trim_end_matches('/'),
            nik,
            days_ahead
        );
        let resp = client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("CRM unreachable: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("CRM returned HTTP {}", resp.status()));
        }
        resp.json::<RemoteCrmPayload>()
            .await
            .map_err(|e| format!("Invalid CRM payload: {e}"))
    }

    /// Returns the read-only Sales external context panel for `nik` covering
    /// `[reference_date, reference_date + days_ahead]`. Never mutates `diary_entries`.
    pub async fn get_context_for_nik(
        &self,
        actor_id: Uuid,
        nik: &str,
        reference_date: NaiveDate,
        days_ahead: Option<i64>,
    ) -> Result<SalesContextResponse, SalesContextError> {
        let days = days_ahead
            .unwrap_or(DEFAULT_DAYS_AHEAD)
            .clamp(1, MAX_DAYS_AHEAD);
        let window_end = reference_date
            .checked_add_days(Days::new(days as u64))
            .unwrap_or(reference_date);

        let target_user = sqlx::query_as::<_, SalesUserRow>(
            r#"
            SELECT id, nik, primary_branch_id, primary_dept_id
            FROM users
            WHERE nik = $1 AND status = 'active'
            LIMIT 1
            "#,
        )
        .bind(nik)
        .fetch_optional(self.pool)
        .await?
        .ok_or(SalesContextError::NotFound)?;

        let owner_teams: Vec<Uuid> = sqlx::query_scalar(
            r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#,
        )
        .bind(target_user.id)
        .fetch_all(self.pool)
        .await?;

        let subject = self.load_subject(actor_id).await?;
        let resource = DiaryResource {
            owner_id: target_user.id,
            owner_branch_id: target_user.primary_branch_id,
            owner_dept_id: target_user.primary_dept_id,
            owner_team_ids: owner_teams.into_iter().collect(),
            status: DiaryStatus::Published,
        };
        authorize(
            &subject,
            Operation::ReadDiary,
            &ResourceTarget::Diary(resource),
        )?;

        let local_rows = sqlx::query_as::<_, LocalActivityRow>(
            r#"
            SELECT
                external_id, activity_type, title, description,
                activity_date, activity_timestamp, source_url, status, metadata
            FROM activity_items
            WHERE user_id = $1
              AND is_deleted = FALSE
              AND activity_date >= $2
              AND activity_date <= $3
            ORDER BY activity_timestamp ASC
            "#,
        )
        .bind(target_user.id)
        .bind(reference_date)
        .bind(window_end)
        .fetch_all(self.pool)
        .await?;

        let mut new_leads = Vec::new();
        let mut activity_logs = Vec::new();
        let mut upcoming_plans = Vec::new();
        let mut seen_ids = HashSet::new();

        for row in local_rows {
            seen_ids.insert(row.external_id.clone());
            let item = SalesContextItem {
                source: "local_integration".to_string(),
                external_id: row.external_id,
                activity_type: row.activity_type.clone(),
                title: row.title,
                description: row.description,
                scheduled_at: row.activity_timestamp,
                source_url: row.source_url,
                metadata: row.metadata,
            };
            if is_plan_type(&row.activity_type, &row.status) && row.activity_date >= reference_date
            {
                upcoming_plans.push(item);
            } else if is_lead_type(&row.activity_type) {
                new_leads.push(item);
            } else {
                activity_logs.push(item);
            }
        }

        let (crm_status, notice) = match &self.crm {
            None => ("not_configured".to_string(), None),
            Some(cfg) => match self.fetch_remote_crm(cfg, &target_user.nik, days).await {
                Ok(remote) => {
                    for lead in remote.new_leads.into_iter().filter_map(convert_remote_item) {
                        if seen_ids.insert(lead.external_id.clone()) {
                            new_leads.push(lead);
                        }
                    }
                    for log in remote
                        .activity_logs
                        .into_iter()
                        .filter_map(convert_remote_item)
                    {
                        if seen_ids.insert(log.external_id.clone()) {
                            activity_logs.push(log);
                        }
                    }
                    for plan in remote
                        .upcoming_plans
                        .into_iter()
                        .filter_map(convert_remote_item)
                    {
                        let plan_date = plan.scheduled_at.date_naive();
                        if is_within_window(plan_date, reference_date, window_end)
                            && seen_ids.insert(plan.external_id.clone())
                        {
                            upcoming_plans.push(plan);
                        }
                    }
                    ("ok".to_string(), None)
                }
                Err(_) => (
                    "degraded".to_string(),
                    Some(
                        "Sumber CRM sedang tidak merespons; menampilkan data aktivitas lokal terakhir."
                            .to_string(),
                    ),
                ),
            },
        };

        Ok(SalesContextResponse {
            nik: target_user.nik,
            window_start: reference_date,
            window_end,
            days_ahead: days,
            read_only: true,
            crm_status,
            notice,
            new_leads,
            activity_logs,
            upcoming_plans,
        })
    }
}

#[derive(Clone)]
struct SalesContextState {
    pool: PgPool,
    crm: Option<CrmClientConfig>,
}

#[derive(Debug, Deserialize)]
struct SalesContextQuery {
    days_ahead: Option<i64>,
    date: Option<NaiveDate>,
}

#[utoipa::path(
    get,
    path = "/api/v1/integrations/context/sales/{nik}",
    params(
        ("nik" = String, Path, description = "Employee NIK"),
        ("days_ahead" = Option<i64>, Query, description = "Forward lookahead window in days (default 7, max 30)")
    ),
    responses(
        (status = 200, description = "Read-only Sales external context panel", body = SalesContextResponse),
        (status = 401, description = "Unauthorized"),
        (status = 403, description = "Forbidden"),
        (status = 404, description = "Sales employee not found")
    )
)]
async fn api_get_sales_context(
    State(state): State<SalesContextState>,
    headers: HeaderMap,
    Path(nik): Path<String>,
    Query(query): Query<SalesContextQuery>,
) -> Result<Json<SalesContextResponse>, SalesContextError> {
    let actor_id = headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s.trim()).ok())
        .ok_or(SalesContextError::Unauthorized)?;

    let ref_date = query.date.unwrap_or_else(|| Utc::now().date_naive());
    let svc = SalesContextService::new(&state.pool, state.crm);
    let res = svc
        .get_context_for_nik(actor_id, &nik, ref_date, query.days_ahead)
        .await?;
    Ok(Json(res))
}

pub fn build_sales_context_router(pool: PgPool, crm: Option<CrmClientConfig>) -> Router {
    Router::new()
        .route(
            "/api/v1/integrations/context/sales/:nik",
            get(api_get_sales_context),
        )
        .with_state(SalesContextState { pool, crm })
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Daylog Sales Context API",
        version = "1.0.0",
        description = "Read-only external CRM context panel for Sales employees (FR-DIARY-006, DEC-05, US-04)."
    ),
    paths(api_get_sales_context),
    components(schemas(SalesContextItem, SalesContextResponse))
)]
struct SalesContextOpenApiDoc;

pub fn build_sales_context_openapi_spec() -> utoipa::openapi::OpenApi {
    SalesContextOpenApiDoc::openapi()
}
