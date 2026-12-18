use std::collections::HashMap;
use std::sync::Arc;

use apalis::prelude::Storage;
use apalis_sql::postgres::PostgresStorage;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use daylog_db::{ReportingRelationship, Team, TeamMembership};
use daylog_integrations::nusawork::NusaworkConnector;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use thiserror::Error;
use tower_sessions_sqlx_store::PostgresStore;
use uuid::Uuid;

use crate::auth::{AuthError, AuthPolicy, AuthService};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncTriggerKind {
    Scheduled,
    Manual,
}

impl SyncTriggerKind {
    fn as_str(self) -> &'static str {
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

pub async fn init_apalis_sync_storage(
    pool: &PgPool,
) -> Result<PostgresStorage<NusaworkSyncJob>, OrgSyncError> {
    let mut migrator = PostgresStorage::migrations();
    migrator.set_ignore_missing(true);
    migrator
        .run(pool)
        .await
        .map_err(|e| OrgSyncError::Apalis(e.to_string()))?;
    Ok(PostgresStorage::new(pool.clone()))
}

pub async fn enqueue_nusawork_sync_job(
    storage: &mut PostgresStorage<NusaworkSyncJob>,
    job: NusaworkSyncJob,
) -> Result<(), OrgSyncError> {
    storage
        .push(job)
        .await
        .map(|_| ())
        .map_err(|e| OrgSyncError::Apalis(e.to_string()))
}

struct AdminSyncState<C> {
    pool: PgPool,
    session_store: PostgresStore,
    connector: Arc<C>,
}

async fn handle_manual_sync<C: NusaworkConnector + 'static>(
    State(state): State<Arc<AdminSyncState<C>>>,
) -> Result<(StatusCode, Json<SyncReport>), StatusCode> {
    let service = NusaworkSyncService::new(&state.pool, &state.session_store);
    let report = service
        .sync_once(state.connector.as_ref(), SyncTriggerKind::Manual)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((StatusCode::OK, Json(report)))
}

pub fn admin_org_sync_router<C>(
    pool: PgPool,
    session_store: PostgresStore,
    connector: Arc<C>,
) -> Router
where
    C: NusaworkConnector + 'static,
{
    let state = Arc::new(AdminSyncState {
        pool,
        session_store,
        connector,
    });
    Router::new()
        .route(
            "/api/admin/integrations/nusawork/sync",
            post(handle_manual_sync::<C>),
        )
        .with_state(state)
}

pub struct NusaworkSyncService<'a> {
    pool: &'a PgPool,
    session_store: &'a PostgresStore,
}

impl<'a> NusaworkSyncService<'a> {
    pub fn new(pool: &'a PgPool, session_store: &'a PostgresStore) -> Self {
        Self {
            pool,
            session_store,
        }
    }

    async fn upsert_unit(
        &self,
        unit_type: &str,
        external_id: &str,
        name: &str,
    ) -> Result<Uuid, OrgSyncError> {
        let id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO organizational_units (external_id, type, name, status)
            VALUES ($1, $2, $3, 'active')
            ON CONFLICT (type, external_id) DO UPDATE SET
                name = EXCLUDED.name,
                status = 'active'
            RETURNING id
            "#,
        )
        .bind(external_id)
        .bind(unit_type)
        .bind(name)
        .fetch_one(self.pool)
        .await?;
        Ok(id)
    }

    async fn record_sync_run(
        &self,
        trigger: SyncTriggerKind,
        report: &SyncReport,
    ) -> Result<(), OrgSyncError> {
        let status_str = match report.status {
            SyncStatus::Succeeded => "succeeded",
            SyncStatus::Degraded => "degraded",
            SyncStatus::Failed => "failed",
        };
        sqlx::query(
            r#"
            INSERT INTO nusawork_sync_runs (
                trigger_kind,
                status,
                employees_synced,
                employees_deactivated,
                leaves_synced,
                presences_synced,
                error_summary,
                finished_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
            "#,
        )
        .bind(trigger.as_str())
        .bind(status_str)
        .bind(report.employees_synced)
        .bind(report.employees_deactivated)
        .bind(report.leaves_synced)
        .bind(report.presences_synced)
        .bind(&report.error_summary)
        .execute(self.pool)
        .await?;
        Ok(())
    }

    pub async fn sync_once<C: NusaworkConnector>(
        &self,
        connector: &C,
        trigger: SyncTriggerKind,
    ) -> Result<SyncReport, OrgSyncError> {
        let snapshot = match connector.fetch_snapshot().await {
            Ok(snap) => snap,
            Err(err) => {
                // Edge Case #15: graceful degradation — keep local cached data intact.
                let report = SyncReport {
                    status: SyncStatus::Degraded,
                    using_cached_data: true,
                    employees_synced: 0,
                    employees_deactivated: 0,
                    leaves_synced: 0,
                    presences_synced: 0,
                    error_summary: Some(err.to_string()),
                };
                self.record_sync_run(trigger, &report).await?;
                return Ok(report);
            }
        };

        let mut ext_to_user_id: HashMap<String, Uuid> = HashMap::new();
        let mut employees_synced = 0i32;
        let mut employees_deactivated = 0i32;

        // Preload existing nusawork external_id mappings so incremental syncs can resolve managers/leaves.
        let existing_mappings: Vec<(String, Uuid)> = sqlx::query_as(
            "SELECT provider_subject, user_id FROM user_identities WHERE provider = 'nusawork'",
        )
        .fetch_all(self.pool)
        .await?;
        for (ext_id, uid) in existing_mappings {
            ext_to_user_id.insert(ext_id, uid);
        }

        let auth_service = AuthService::new(self.pool, self.session_store, AuthPolicy::default());

        for emp in &snapshot.employees {
            let branch_id = match (&emp.branch_external_id, &emp.branch_name) {
                (Some(ext), Some(name)) => Some(self.upsert_unit("branch", ext, name).await?),
                _ => None,
            };
            let dept_id = match (&emp.department_external_id, &emp.department_name) {
                (Some(ext), Some(name)) => Some(self.upsert_unit("department", ext, name).await?),
                _ => None,
            };

            let normalized_status = if emp.status.eq_ignore_ascii_case("active") {
                "active"
            } else {
                "inactive"
            };
            let tz = emp.timezone.as_deref().unwrap_or("Asia/Jakarta");

            let user_id = if let Some(&existing_uid) = ext_to_user_id.get(&emp.external_id) {
                sqlx::query(
                    r#"
                    UPDATE users
                    SET nik = $2,
                        email = $3,
                        full_name = $4,
                        job_title = $5,
                        timezone = $6,
                        primary_branch_id = COALESCE($7, primary_branch_id),
                        primary_dept_id = COALESCE($8, primary_dept_id)
                    WHERE id = $1
                    "#,
                )
                .bind(existing_uid)
                .bind(&emp.nik)
                .bind(emp.email.to_ascii_lowercase())
                .bind(&emp.full_name)
                .bind(&emp.job_title)
                .bind(tz)
                .bind(branch_id)
                .bind(dept_id)
                .execute(self.pool)
                .await?;
                existing_uid
            } else {
                let uid: Uuid = sqlx::query_scalar(
                    r#"
                    INSERT INTO users (
                        nik,
                        email,
                        full_name,
                        job_title,
                        status,
                        timezone,
                        primary_branch_id,
                        primary_dept_id
                    )
                    VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                    ON CONFLICT (nik) DO UPDATE SET
                        email = EXCLUDED.email,
                        full_name = EXCLUDED.full_name,
                        job_title = EXCLUDED.job_title,
                        timezone = EXCLUDED.timezone,
                        primary_branch_id = COALESCE(EXCLUDED.primary_branch_id, users.primary_branch_id),
                        primary_dept_id = COALESCE(EXCLUDED.primary_dept_id, users.primary_dept_id)
                    RETURNING id
                    "#,
                )
                .bind(&emp.nik)
                .bind(emp.email.to_ascii_lowercase())
                .bind(&emp.full_name)
                .bind(&emp.job_title)
                .bind(normalized_status)
                .bind(tz)
                .bind(branch_id)
                .bind(dept_id)
                .fetch_one(self.pool)
                .await?;

                sqlx::query(
                    r#"
                    INSERT INTO user_identities (user_id, provider, provider_subject, is_active)
                    VALUES ($1, 'nusawork', $2, TRUE)
                    ON CONFLICT (provider, provider_subject) DO NOTHING
                    "#,
                )
                .bind(uid)
                .bind(&emp.external_id)
                .execute(self.pool)
                .await?;

                ext_to_user_id.insert(emp.external_id.clone(), uid);
                uid
            };

            if normalized_status == "inactive" {
                auth_service.deactivate_user(user_id).await?;
                employees_deactivated += 1;
            } else {
                sqlx::query("UPDATE users SET status = 'active' WHERE id = $1")
                    .bind(user_id)
                    .execute(self.pool)
                    .await?;
            }

            employees_synced += 1;
        }

        // Sync reporting relationships (BR-009: close old manager link, open new one)
        for emp in &snapshot.employees {
            let Some(&employee_id) = ext_to_user_id.get(&emp.external_id) else {
                continue;
            };
            let new_manager_id = emp
                .manager_external_id
                .as_ref()
                .and_then(|mgr_ext| ext_to_user_id.get(mgr_ext).copied())
                .filter(|&mgr_id| mgr_id != employee_id);

            let current_active: Option<(Uuid, Uuid)> = sqlx::query_as(
                r#"
                SELECT id, manager_id
                FROM reporting_relationships
                WHERE employee_id = $1
                  AND relationship_type = 'direct'
                  AND source = 'nusawork'
                  AND effective_to IS NULL
                ORDER BY effective_from DESC
                LIMIT 1
                "#,
            )
            .bind(employee_id)
            .fetch_optional(self.pool)
            .await?;

            match (current_active, new_manager_id) {
                (Some((_, cur_mgr)), Some(new_mgr)) if cur_mgr == new_mgr => {}
                (Some((rel_id, _)), Some(new_mgr)) => {
                    sqlx::query(
                        "UPDATE reporting_relationships SET effective_to = NOW() WHERE id = $1",
                    )
                    .bind(rel_id)
                    .execute(self.pool)
                    .await?;

                    sqlx::query(
                        r#"
                        INSERT INTO reporting_relationships (
                            employee_id,
                            manager_id,
                            relationship_type,
                            source,
                            effective_from
                        )
                        VALUES ($1, $2, 'direct', 'nusawork', NOW())
                        "#,
                    )
                    .bind(employee_id)
                    .bind(new_mgr)
                    .execute(self.pool)
                    .await?;
                }
                (Some((rel_id, _)), None) => {
                    sqlx::query(
                        "UPDATE reporting_relationships SET effective_to = NOW() WHERE id = $1",
                    )
                    .bind(rel_id)
                    .execute(self.pool)
                    .await?;
                }
                (None, Some(new_mgr)) => {
                    sqlx::query(
                        r#"
                        INSERT INTO reporting_relationships (
                            employee_id,
                            manager_id,
                            relationship_type,
                            source,
                            effective_from
                        )
                        VALUES ($1, $2, 'direct', 'nusawork', NOW())
                        "#,
                    )
                    .bind(employee_id)
                    .bind(new_mgr)
                    .execute(self.pool)
                    .await?;
                }
                (None, None) => {}
            }
        }

        // Sync leave_records
        let mut leaves_synced = 0i32;
        for leave in &snapshot.leaves {
            if let Some(&user_id) = ext_to_user_id.get(&leave.employee_external_id) {
                sqlx::query(
                    r#"
                    INSERT INTO leave_records (user_id, leave_date, leave_type, status, source)
                    VALUES ($1, $2, $3, $4, 'nusawork')
                    ON CONFLICT (user_id, leave_date, leave_type) DO UPDATE SET
                        status = EXCLUDED.status
                    "#,
                )
                .bind(user_id)
                .bind(leave.leave_date)
                .bind(&leave.leave_type)
                .bind(&leave.status)
                .execute(self.pool)
                .await?;
                leaves_synced += 1;
            }
        }

        // Sync presence_records
        let mut presences_synced = 0i32;
        for presence in &snapshot.presences {
            if let Some(&user_id) = ext_to_user_id.get(&presence.employee_external_id) {
                sqlx::query(
                    r#"
                    INSERT INTO presence_records (
                        user_id,
                        presence_date,
                        presence_status,
                        check_in_at,
                        check_out_at
                    )
                    VALUES ($1, $2, $3, $4, $5)
                    ON CONFLICT (user_id, presence_date) DO UPDATE SET
                        presence_status = EXCLUDED.presence_status,
                        check_in_at = EXCLUDED.check_in_at,
                        check_out_at = EXCLUDED.check_out_at
                    "#,
                )
                .bind(user_id)
                .bind(presence.presence_date)
                .bind(&presence.presence_status)
                .bind(presence.check_in_at)
                .bind(presence.check_out_at)
                .execute(self.pool)
                .await?;
                presences_synced += 1;
            }
        }

        let report = SyncReport {
            status: SyncStatus::Succeeded,
            using_cached_data: false,
            employees_synced,
            employees_deactivated,
            leaves_synced,
            presences_synced,
            error_summary: None,
        };
        self.record_sync_run(trigger, &report).await?;
        Ok(report)
    }
}

pub struct OrgManagementService<'a> {
    pool: &'a PgPool,
}

impl<'a> OrgManagementService<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub async fn create_team(
        &self,
        name: &str,
        slug: &str,
        description: Option<&str>,
    ) -> Result<Team, OrgSyncError> {
        let team = sqlx::query_as::<_, Team>(
            r#"
            INSERT INTO teams (name, slug, description)
            VALUES ($1, $2, $3)
            RETURNING id, name, slug, description, status, created_at, updated_at
            "#,
        )
        .bind(name)
        .bind(slug)
        .bind(description)
        .fetch_one(self.pool)
        .await?;
        Ok(team)
    }

    pub async fn update_team(
        &self,
        team_id: Uuid,
        name: &str,
        description: Option<&str>,
    ) -> Result<Team, OrgSyncError> {
        let team = sqlx::query_as::<_, Team>(
            r#"
            UPDATE teams
            SET name = $2, description = $3
            WHERE id = $1
            RETURNING id, name, slug, description, status, created_at, updated_at
            "#,
        )
        .bind(team_id)
        .bind(name)
        .bind(description)
        .fetch_one(self.pool)
        .await?;
        Ok(team)
    }

    pub async fn archive_team(&self, team_id: Uuid) -> Result<Team, OrgSyncError> {
        let team = sqlx::query_as::<_, Team>(
            r#"
            UPDATE teams
            SET status = 'archived'
            WHERE id = $1
            RETURNING id, name, slug, description, status, created_at, updated_at
            "#,
        )
        .bind(team_id)
        .fetch_one(self.pool)
        .await?;
        Ok(team)
    }

    pub async fn add_team_member(
        &self,
        team_id: Uuid,
        user_id: Uuid,
        team_role: &str,
    ) -> Result<TeamMembership, OrgSyncError> {
        let membership = sqlx::query_as::<_, TeamMembership>(
            r#"
            INSERT INTO team_memberships (team_id, user_id, team_role)
            VALUES ($1, $2, $3)
            RETURNING id, team_id, user_id, team_role, created_at, updated_at
            "#,
        )
        .bind(team_id)
        .bind(user_id)
        .bind(team_role)
        .fetch_one(self.pool)
        .await?;
        Ok(membership)
    }

    pub async fn remove_team_member(
        &self,
        team_id: Uuid,
        user_id: Uuid,
    ) -> Result<(), OrgSyncError> {
        sqlx::query("DELETE FROM team_memberships WHERE team_id = $1 AND user_id = $2")
            .bind(team_id)
            .bind(user_id)
            .execute(self.pool)
            .await?;
        Ok(())
    }

    pub async fn list_user_teams(&self, user_id: Uuid) -> Result<Vec<Team>, OrgSyncError> {
        let teams = sqlx::query_as::<_, Team>(
            r#"
            SELECT t.id, t.name, t.slug, t.description, t.status, t.created_at, t.updated_at
            FROM teams t
            INNER JOIN team_memberships tm ON tm.team_id = t.id
            WHERE tm.user_id = $1 AND t.status = 'active'
            ORDER BY t.name ASC
            "#,
        )
        .bind(user_id)
        .fetch_all(self.pool)
        .await?;
        Ok(teams)
    }

    pub async fn create_delegation(
        &self,
        employee_id: Uuid,
        delegate_manager_id: Uuid,
        effective_from: DateTime<Utc>,
        effective_to: DateTime<Utc>,
    ) -> Result<ReportingRelationship, OrgSyncError> {
        if effective_to <= effective_from || employee_id == delegate_manager_id {
            return Err(OrgSyncError::InvalidDateRange);
        }

        let rel = sqlx::query_as::<_, ReportingRelationship>(
            r#"
            INSERT INTO reporting_relationships (
                employee_id,
                manager_id,
                relationship_type,
                source,
                effective_from,
                effective_to
            )
            VALUES ($1, $2, 'delegation', 'admin_override', $3, $4)
            RETURNING
                id,
                employee_id,
                manager_id,
                relationship_type,
                source,
                effective_from,
                effective_to,
                created_at,
                updated_at
            "#,
        )
        .bind(employee_id)
        .bind(delegate_manager_id)
        .bind(effective_from)
        .bind(effective_to)
        .fetch_one(self.pool)
        .await?;
        Ok(rel)
    }

    pub async fn list_active_subordinates_at(
        &self,
        manager_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, OrgSyncError> {
        let ids: Vec<Uuid> = sqlx::query_scalar(
            r#"
            SELECT DISTINCT employee_id
            FROM reporting_relationships
            WHERE manager_id = $1
              AND effective_from <= $2
              AND (effective_to IS NULL OR effective_to > $2)
            "#,
        )
        .bind(manager_id)
        .bind(at)
        .fetch_all(self.pool)
        .await?;
        Ok(ids)
    }

    pub async fn upsert_work_calendar_day(
        &self,
        calendar_date: NaiveDate,
        is_holiday: bool,
        is_workday: bool,
        label: Option<&str>,
    ) -> Result<WorkCalendarDay, OrgSyncError> {
        let day = sqlx::query_as::<_, WorkCalendarDay>(
            r#"
            INSERT INTO work_calendars (calendar_date, is_holiday, is_workday, label)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (calendar_date) DO UPDATE SET
                is_holiday = EXCLUDED.is_holiday,
                is_workday = EXCLUDED.is_workday,
                label = EXCLUDED.label
            RETURNING id, calendar_date, is_holiday, is_workday, label, created_at, updated_at
            "#,
        )
        .bind(calendar_date)
        .bind(is_holiday)
        .bind(is_workday)
        .bind(label)
        .fetch_one(self.pool)
        .await?;
        Ok(day)
    }

    pub async fn list_work_calendar_range(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<WorkCalendarDay>, OrgSyncError> {
        let days = sqlx::query_as::<_, WorkCalendarDay>(
            r#"
            SELECT id, calendar_date, is_holiday, is_workday, label, created_at, updated_at
            FROM work_calendars
            WHERE calendar_date >= $1 AND calendar_date <= $2
            ORDER BY calendar_date ASC
            "#,
        )
        .bind(from)
        .bind(to)
        .fetch_all(self.pool)
        .await?;
        Ok(days)
    }
}
