//! Repository queries for the `org` domain (Nusawork sync, teams, work calendar,
//! dashboard aggregates and admin settings/logs).
//!
//! Every static query here is checked against the schema at compile time
//! through the `sqlx::query*!` macros (offline cache in `.sqlx/`). The only
//! exceptions are [`OrgRepository::list_integration_sources`] and
//! [`OrgRepository::set_integration_source_active`]; see their docs.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{ReportingRelationship, Team, TeamMembership};

/// One `work_calendars` row.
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

/// Holiday/workday flags of one calendar date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarFlagsRow {
    pub calendar_date: NaiveDate,
    pub is_holiday: bool,
    pub is_workday: bool,
}

/// Status of one diary entry on a date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiaryStatusRow {
    pub entry_date: NaiveDate,
    pub status: String,
}

/// A user inside a manager's or team lead's dashboard scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopedMemberRow {
    pub id: Uuid,
    pub full_name: String,
}

/// One finished Nusawork sync run to record.
#[derive(Debug, Clone, Copy)]
pub struct SyncRunRecord<'a> {
    pub trigger_kind: &'a str,
    pub status: &'a str,
    pub employees_synced: i32,
    pub employees_deactivated: i32,
    pub leaves_synced: i32,
    pub presences_synced: i32,
    pub error_summary: Option<&'a str>,
}

/// User attributes synced from Nusawork.
#[derive(Debug, Clone, Copy)]
pub struct SyncedUser<'a> {
    pub nik: &'a str,
    pub email: &'a str,
    pub full_name: &'a str,
    pub job_title: Option<&'a str>,
    pub timezone: &'a str,
    pub primary_branch_id: Option<Uuid>,
    pub primary_dept_id: Option<Uuid>,
}

/// The editable `installation_settings` values.
#[derive(Debug, Clone, PartialEq)]
pub struct InstallationSettingsValues {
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
    pub settings_json: JsonValue,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct IntegrationSourceRow {
    pub id: Uuid,
    pub name: String,
    pub source_type: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

/// Diary version metadata (never the content snapshot).
#[derive(Debug, Clone)]
pub struct DiaryVersionLogRow {
    pub id: Uuid,
    pub diary_entry_id: Uuid,
    pub version_number: i32,
    pub edited_by: Uuid,
    pub edit_reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct AuditLogEntryRow {
    pub id: Uuid,
    pub actor_user_id: Option<Uuid>,
    pub category: String,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub metadata: JsonValue,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct IntegrationEventLogRow {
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

/// AI usage metadata (never the output text).
#[derive(Debug, Clone)]
pub struct AiUsageLogRow {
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

#[derive(Debug, Clone)]
pub struct OrgRepository {
    pool: PgPool,
}

impl OrgRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    // ---------------------------------------------------------------------
    // Nusawork sync
    // ---------------------------------------------------------------------

    pub async fn upsert_unit(
        &self,
        unit_type: &str,
        external_id: &str,
        name: &str,
    ) -> Result<Uuid, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            INSERT INTO organizational_units (external_id, type, name, status)
            VALUES ($1, $2, $3, 'active')
            ON CONFLICT (type, external_id) DO UPDATE SET
                name = EXCLUDED.name,
                status = 'active'
            RETURNING id
            "#,
            external_id,
            unit_type,
            name,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn record_sync_run(&self, run: &SyncRunRecord<'_>) -> Result<(), sqlx::Error> {
        sqlx::query!(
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
            run.trigger_kind,
            run.status,
            run.employees_synced,
            run.employees_deactivated,
            run.leaves_synced,
            run.presences_synced,
            run.error_summary,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// `(provider_subject, user_id)` of every Nusawork identity.
    pub async fn nusawork_identity_mappings(&self) -> Result<Vec<(String, Uuid)>, sqlx::Error> {
        let rows = sqlx::query!(
            "SELECT provider_subject, user_id FROM user_identities WHERE provider = 'nusawork'"
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.provider_subject, r.user_id))
            .collect())
    }

    pub async fn update_synced_user(
        &self,
        user_id: Uuid,
        user: &SyncedUser<'_>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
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
            user_id,
            user.nik,
            user.email,
            user.full_name,
            user.job_title,
            user.timezone,
            user.primary_branch_id,
            user.primary_dept_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn upsert_synced_user(
        &self,
        user: &SyncedUser<'_>,
        status: &str,
    ) -> Result<Uuid, sqlx::Error> {
        sqlx::query_scalar!(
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
            user.nik,
            user.email,
            user.full_name,
            user.job_title,
            status,
            user.timezone,
            user.primary_branch_id,
            user.primary_dept_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn link_nusawork_identity(
        &self,
        user_id: Uuid,
        external_id: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO user_identities (user_id, provider, provider_subject, is_active)
            VALUES ($1, 'nusawork', $2, TRUE)
            ON CONFLICT (provider, provider_subject) DO NOTHING
            "#,
            user_id,
            external_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn activate_user(&self, user_id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query!("UPDATE users SET status = 'active' WHERE id = $1", user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// `(relationship_id, manager_id)` of the open direct Nusawork manager link.
    pub async fn current_direct_manager_link(
        &self,
        employee_id: Uuid,
    ) -> Result<Option<(Uuid, Uuid)>, sqlx::Error> {
        let row = sqlx::query!(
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
            employee_id,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| (r.id, r.manager_id)))
    }

    pub async fn close_reporting_relationship(
        &self,
        relationship_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "UPDATE reporting_relationships SET effective_to = NOW() WHERE id = $1",
            relationship_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn open_direct_manager_link(
        &self,
        employee_id: Uuid,
        manager_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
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
            employee_id,
            manager_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn upsert_leave_record(
        &self,
        user_id: Uuid,
        leave_date: NaiveDate,
        leave_type: &str,
        status: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO leave_records (user_id, leave_date, leave_type, status, source)
            VALUES ($1, $2, $3, $4, 'nusawork')
            ON CONFLICT (user_id, leave_date, leave_type) DO UPDATE SET
                status = EXCLUDED.status
            "#,
            user_id,
            leave_date as _,
            leave_type,
            status,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn upsert_presence_record(
        &self,
        user_id: Uuid,
        presence_date: NaiveDate,
        presence_status: &str,
        check_in_at: Option<DateTime<Utc>>,
        check_out_at: Option<DateTime<Utc>>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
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
            user_id,
            presence_date as _,
            presence_status,
            check_in_at as _,
            check_out_at as _,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Teams, delegation and work calendar management
    // ---------------------------------------------------------------------

    pub async fn create_team(
        &self,
        name: &str,
        slug: &str,
        description: Option<&str>,
    ) -> Result<Team, sqlx::Error> {
        sqlx::query_as!(
            Team,
            r#"
            INSERT INTO teams (name, slug, description)
            VALUES ($1, $2, $3)
            RETURNING
                id,
                name,
                slug,
                description,
                status,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            "#,
            name,
            slug,
            description,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn update_team(
        &self,
        team_id: Uuid,
        name: &str,
        description: Option<&str>,
    ) -> Result<Team, sqlx::Error> {
        sqlx::query_as!(
            Team,
            r#"
            UPDATE teams
            SET name = $2, description = $3
            WHERE id = $1
            RETURNING
                id,
                name,
                slug,
                description,
                status,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            "#,
            team_id,
            name,
            description,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn archive_team(&self, team_id: Uuid) -> Result<Team, sqlx::Error> {
        sqlx::query_as!(
            Team,
            r#"
            UPDATE teams
            SET status = 'archived'
            WHERE id = $1
            RETURNING
                id,
                name,
                slug,
                description,
                status,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            "#,
            team_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn add_team_member(
        &self,
        team_id: Uuid,
        user_id: Uuid,
        team_role: &str,
    ) -> Result<TeamMembership, sqlx::Error> {
        sqlx::query_as!(
            TeamMembership,
            r#"
            INSERT INTO team_memberships (team_id, user_id, team_role)
            VALUES ($1, $2, $3)
            RETURNING
                id,
                team_id,
                user_id,
                team_role,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            "#,
            team_id,
            user_id,
            team_role,
        )
        .fetch_one(&self.pool)
        .await
    }

    /// Returns the number of memberships removed.
    pub async fn remove_team_member(
        &self,
        team_id: Uuid,
        user_id: Uuid,
    ) -> Result<u64, sqlx::Error> {
        let result = sqlx::query!(
            "DELETE FROM team_memberships WHERE team_id = $1 AND user_id = $2",
            team_id,
            user_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected())
    }

    pub async fn list_user_active_teams(&self, user_id: Uuid) -> Result<Vec<Team>, sqlx::Error> {
        sqlx::query_as!(
            Team,
            r#"
            SELECT
                t.id,
                t.name,
                t.slug,
                t.description,
                t.status,
                t.created_at AS "created_at: DateTime<Utc>",
                t.updated_at AS "updated_at: DateTime<Utc>"
            FROM teams t
            INNER JOIN team_memberships tm ON tm.team_id = t.id
            WHERE tm.user_id = $1 AND t.status = 'active'
            ORDER BY t.name ASC
            "#,
            user_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn create_delegation(
        &self,
        employee_id: Uuid,
        delegate_manager_id: Uuid,
        effective_from: DateTime<Utc>,
        effective_to: DateTime<Utc>,
    ) -> Result<ReportingRelationship, sqlx::Error> {
        sqlx::query_as!(
            ReportingRelationship,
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
                effective_from AS "effective_from: DateTime<Utc>",
                effective_to AS "effective_to?: DateTime<Utc>",
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            "#,
            employee_id,
            delegate_manager_id,
            effective_from as _,
            effective_to as _,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn active_subordinate_ids_at(
        &self,
        manager_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT DISTINCT employee_id AS "employee_id!"
            FROM reporting_relationships
            WHERE manager_id = $1
              AND effective_from <= $2
              AND (effective_to IS NULL OR effective_to > $2)
            "#,
            manager_id,
            at as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn upsert_work_calendar_day(
        &self,
        calendar_date: NaiveDate,
        is_holiday: bool,
        is_workday: bool,
        label: Option<&str>,
    ) -> Result<WorkCalendarDay, sqlx::Error> {
        sqlx::query_as!(
            WorkCalendarDay,
            r#"
            INSERT INTO work_calendars (calendar_date, is_holiday, is_workday, label)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (calendar_date) DO UPDATE SET
                is_holiday = EXCLUDED.is_holiday,
                is_workday = EXCLUDED.is_workday,
                label = EXCLUDED.label
            RETURNING
                id,
                calendar_date AS "calendar_date: NaiveDate",
                is_holiday,
                is_workday,
                label,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            "#,
            calendar_date as _,
            is_holiday,
            is_workday,
            label,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn work_calendar_range(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<WorkCalendarDay>, sqlx::Error> {
        sqlx::query_as!(
            WorkCalendarDay,
            r#"
            SELECT
                id,
                calendar_date AS "calendar_date: NaiveDate",
                is_holiday,
                is_workday,
                label,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            FROM work_calendars
            WHERE calendar_date >= $1 AND calendar_date <= $2
            ORDER BY calendar_date ASC
            "#,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    // ---------------------------------------------------------------------
    // Dashboard reads
    // ---------------------------------------------------------------------

    /// Whether the user holds an active, unrevoked role with this code in any scope.
    pub async fn has_active_role(
        &self,
        user_id: Uuid,
        role_code: &str,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT EXISTS(
                SELECT 1
                FROM user_roles
                WHERE user_id = $1
                  AND role_code = $2
                  AND is_active = TRUE
                  AND revoked_at IS NULL
            ) AS "exists!"
            "#,
            user_id,
            role_code,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn calendar_flags(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<CalendarFlagsRow>, sqlx::Error> {
        sqlx::query_as!(
            CalendarFlagsRow,
            r#"
            SELECT calendar_date AS "calendar_date: NaiveDate", is_holiday, is_workday
            FROM work_calendars
            WHERE calendar_date BETWEEN $1 AND $2
            "#,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn approved_leave_dates(
        &self,
        user_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<NaiveDate>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT DISTINCT leave_date AS "leave_date!: NaiveDate"
            FROM leave_records
            WHERE user_id = $1
              AND leave_date BETWEEN $2 AND $3
              AND status = 'approved'
            "#,
            user_id,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn diary_statuses(
        &self,
        user_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<DiaryStatusRow>, sqlx::Error> {
        sqlx::query_as!(
            DiaryStatusRow,
            r#"
            SELECT entry_date AS "entry_date: NaiveDate", status
            FROM diary_entries
            WHERE user_id = $1
              AND entry_date BETWEEN $2 AND $3
            "#,
            user_id,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn integration_activity_dates(
        &self,
        user_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<NaiveDate>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT DISTINCT activity_date AS "activity_date!: NaiveDate"
            FROM activity_items
            WHERE user_id = $1
              AND activity_date BETWEEN $2 AND $3
              AND is_deleted = FALSE
            "#,
            user_id,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn unknown_presence_dates(
        &self,
        user_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<NaiveDate>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT DISTINCT presence_date AS "presence_date!: NaiveDate"
            FROM presence_records
            WHERE user_id = $1
              AND presence_date BETWEEN $2 AND $3
              AND presence_status = 'unknown'
            "#,
            user_id,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    /// Active users reporting to the manager (open links) or sharing an active
    /// team where the manager is `lead`/`viewer`, ordered by name.
    pub async fn manager_scope_members(
        &self,
        manager_id: Uuid,
    ) -> Result<Vec<ScopedMemberRow>, sqlx::Error> {
        sqlx::query_as!(
            ScopedMemberRow,
            r#"
            SELECT DISTINCT u.id AS "id!", u.full_name AS "full_name!"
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
            manager_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn active_user_ids(&self) -> Result<Vec<Uuid>, sqlx::Error> {
        sqlx::query_scalar!("SELECT id FROM users WHERE status = 'active' ORDER BY created_at ASC")
            .fetch_all(&self.pool)
            .await
    }

    pub async fn count_published_or_locked_entries(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!"
            FROM diary_entries
            WHERE entry_date BETWEEN $1 AND $2
              AND status IN ('published', 'locked')
            "#,
            from as _,
            to as _,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn count_draft_entries(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!"
            FROM diary_entries
            WHERE entry_date BETWEEN $1 AND $2
              AND status = 'draft'
            "#,
            from as _,
            to as _,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn count_failed_integration_events(&self) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "count!" FROM integration_events WHERE payload_status = 'failed'"#
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn count_queued_for_mapping_events(&self) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "count!" FROM integration_events WHERE payload_status = 'queued_for_mapping'"#
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn latest_nusawork_sync_status(&self) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar!(
            "SELECT status FROM nusawork_sync_runs ORDER BY started_at DESC LIMIT 1"
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn count_degraded_sync_runs(&self) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "count!" FROM nusawork_sync_runs WHERE status IN ('degraded', 'failed')"#
        )
        .fetch_one(&self.pool)
        .await
    }

    // ---------------------------------------------------------------------
    // Admin
    // ---------------------------------------------------------------------

    pub async fn has_active_role_with_scope(
        &self,
        user_id: Uuid,
        role_code: &str,
        scope_type: &str,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT EXISTS(
                SELECT 1 FROM user_roles
                WHERE user_id = $1
                  AND role_code = $2
                  AND scope_type = $3
                  AND is_active = TRUE
                  AND revoked_at IS NULL
            ) AS "exists!"
            "#,
            user_id,
            role_code,
            scope_type,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn insert_audit_log(
        &self,
        actor_user_id: Uuid,
        category: &str,
        action: &str,
        entity_type: &str,
        entity_id: Option<Uuid>,
        metadata: JsonValue,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO audit_logs (
                actor_user_id, category, action, entity_type, entity_id, metadata
            )
            VALUES ($1, $2, $3, $4, $5, $6)
            "#,
            actor_user_id,
            category,
            action,
            entity_type,
            entity_id,
            metadata,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn installation_settings(
        &self,
    ) -> Result<Option<InstallationSettingsValues>, sqlx::Error> {
        sqlx::query_as!(
            InstallationSettingsValues,
            r#"
            SELECT organization_name, default_timezone, identity_mode, google_sso_enabled,
                   google_allowed_domains, local_auth_enabled, edit_lock_hours_after_day_end,
                   work_days, diary_retention_days, audit_log_retention_days,
                   ai_daily_quota_per_user, settings_json
            FROM installation_settings
            WHERE singleton_key = TRUE
            "#,
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn upsert_installation_settings(
        &self,
        values: &InstallationSettingsValues,
    ) -> Result<Uuid, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            INSERT INTO installation_settings (
                singleton_key, organization_name, default_timezone, identity_mode,
                google_sso_enabled, google_allowed_domains, local_auth_enabled,
                edit_lock_hours_after_day_end, work_days, diary_retention_days,
                audit_log_retention_days, ai_daily_quota_per_user, settings_json
            )
            VALUES (TRUE, $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            ON CONFLICT (singleton_key) DO UPDATE SET
                organization_name = EXCLUDED.organization_name,
                default_timezone = EXCLUDED.default_timezone,
                identity_mode = EXCLUDED.identity_mode,
                google_sso_enabled = EXCLUDED.google_sso_enabled,
                google_allowed_domains = EXCLUDED.google_allowed_domains,
                local_auth_enabled = EXCLUDED.local_auth_enabled,
                edit_lock_hours_after_day_end = EXCLUDED.edit_lock_hours_after_day_end,
                work_days = EXCLUDED.work_days,
                diary_retention_days = EXCLUDED.diary_retention_days,
                audit_log_retention_days = EXCLUDED.audit_log_retention_days,
                ai_daily_quota_per_user = EXCLUDED.ai_daily_quota_per_user,
                settings_json = EXCLUDED.settings_json
            RETURNING id
            "#,
            values.organization_name,
            values.default_timezone,
            values.identity_mode,
            values.google_sso_enabled,
            &values.google_allowed_domains[..],
            values.local_auth_enabled,
            values.edit_lock_hours_after_day_end,
            &values.work_days[..],
            values.diary_retention_days,
            values.audit_log_retention_days,
            values.ai_daily_quota_per_user,
            values.settings_json,
        )
        .fetch_one(&self.pool)
        .await
    }

    /// Upserts a work calendar day and returns only its id.
    pub async fn upsert_calendar_day_id(
        &self,
        calendar_date: NaiveDate,
        is_holiday: bool,
        is_workday: bool,
        label: Option<&str>,
    ) -> Result<Uuid, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            INSERT INTO work_calendars (calendar_date, is_holiday, is_workday, label)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (calendar_date) DO UPDATE SET
                is_holiday = EXCLUDED.is_holiday,
                is_workday = EXCLUDED.is_workday,
                label = EXCLUDED.label
            RETURNING id
            "#,
            calendar_date as _,
            is_holiday,
            is_workday,
            label,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn upsert_user_role(
        &self,
        user_id: Uuid,
        role_code: &str,
        scope_type: &str,
        scope_target_id: Option<Uuid>,
        is_active: bool,
    ) -> Result<Uuid, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            INSERT INTO user_roles (user_id, role_code, scope_type, scope_target_id, is_active)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (user_id, role_code, scope_type, scope_target_id) DO UPDATE SET
                is_active = EXCLUDED.is_active,
                revoked_at = CASE WHEN EXCLUDED.is_active THEN NULL ELSE NOW() END
            RETURNING id
            "#,
            user_id,
            role_code,
            scope_type,
            scope_target_id,
            is_active,
        )
        .fetch_one(&self.pool)
        .await
    }

    /// Runtime-checked on purpose: the `integration_sources` table has no
    /// `source_type` or `is_active` column (it has `auth_type` and `status`),
    /// so `sqlx::query_as!` rejects this SQL at compile time. It is kept
    /// verbatim to preserve the endpoint's current behaviour until the schema
    /// or the query is fixed.
    pub async fn list_integration_sources(&self) -> Result<Vec<IntegrationSourceRow>, sqlx::Error> {
        sqlx::query_as::<_, IntegrationSourceRow>(
            r#"
            SELECT id, name, source_type, is_active, created_at
            FROM integration_sources
            ORDER BY name ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await
    }

    /// Runtime-checked on purpose for the same reason as
    /// [`Self::list_integration_sources`]: `integration_sources.is_active`
    /// does not exist. Returns rows affected.
    pub async fn set_integration_source_active(
        &self,
        source_id: Uuid,
        is_active: bool,
    ) -> Result<u64, sqlx::Error> {
        let result = sqlx::query("UPDATE integration_sources SET is_active = $2 WHERE id = $1")
            .bind(source_id)
            .bind(is_active)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected())
    }

    pub async fn diary_version_logs(
        &self,
        limit: i64,
    ) -> Result<Vec<DiaryVersionLogRow>, sqlx::Error> {
        sqlx::query_as!(
            DiaryVersionLogRow,
            r#"
            SELECT id, diary_entry_id, version_number, edited_by, edit_reason,
                   created_at AS "created_at: DateTime<Utc>"
            FROM diary_entry_versions
            ORDER BY created_at DESC
            LIMIT $1
            "#,
            limit,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn audit_logs_by_categories(
        &self,
        categories: &[String],
        limit: i64,
    ) -> Result<Vec<AuditLogEntryRow>, sqlx::Error> {
        sqlx::query_as!(
            AuditLogEntryRow,
            r#"
            SELECT id, actor_user_id, category, action, entity_type, entity_id, metadata,
                   created_at AS "created_at: DateTime<Utc>"
            FROM audit_logs
            WHERE category = ANY($1)
            ORDER BY created_at DESC
            LIMIT $2
            "#,
            categories,
            limit,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn integration_event_logs(
        &self,
        limit: i64,
    ) -> Result<Vec<IntegrationEventLogRow>, sqlx::Error> {
        sqlx::query_as!(
            IntegrationEventLogRow,
            r#"
            SELECT id, batch_id, integration_source_id, external_id, event_type,
                   payload_status, error_message, retry_count,
                   created_at AS "created_at: DateTime<Utc>"
            FROM integration_events
            ORDER BY created_at DESC
            LIMIT $1
            "#,
            limit,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn ai_usage_logs(&self, limit: i64) -> Result<Vec<AiUsageLogRow>, sqlx::Error> {
        sqlx::query_as!(
            AiUsageLogRow,
            r#"
            SELECT id, user_id, feature, provider, model, prompt_tokens,
                   completion_tokens, redaction_count, status,
                   created_at AS "created_at: DateTime<Utc>"
            FROM ai_generations
            ORDER BY created_at DESC
            LIMIT $1
            "#,
            limit,
        )
        .fetch_all(&self.pool)
        .await
    }

    /// `content_html` of a published or locked diary entry.
    pub async fn published_diary_content(
        &self,
        diary_entry_id: Uuid,
    ) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar!(
            "SELECT content_html FROM diary_entries WHERE id = $1 AND status IN ('published', 'locked')",
            diary_entry_id,
        )
        .fetch_optional(&self.pool)
        .await
    }
}
