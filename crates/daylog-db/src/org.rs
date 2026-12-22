//! Repository queries and SQL definitions for the `org` domain.

use sqlx::PgPool;

use sqlx::{
    postgres::PgArguments,
    query::{Query, QueryAs, QueryScalar},
    FromRow, Postgres,
};

#[inline]
pub fn query<'q>(sql: &'q str) -> Query<'q, Postgres, PgArguments> {
    sqlx::query(sql)
}

#[inline]
pub fn query_as<'q, DB, O>(sql: &'q str) -> QueryAs<'q, DB, O, DB::Arguments<'q>>
where
    DB: sqlx::Database,
    O: for<'r> FromRow<'r, DB::Row>,
{
    sqlx::query_as(sql)
}

#[inline]
pub fn query_scalar<'q, DB, O>(sql: &'q str) -> QueryScalar<'q, DB, O, DB::Arguments<'q>>
where
    DB: sqlx::Database,
    (O,): for<'r> FromRow<'r, DB::Row>,
{
    sqlx::query_scalar(sql)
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
}

pub const SQL_ORG_SYNC_01: &str = r#"
            INSERT INTO organizational_units (external_id, type, name, status)
            VALUES ($1, $2, $3, 'active')
            ON CONFLICT (type, external_id) DO UPDATE SET
                name = EXCLUDED.name,
                status = 'active'
            RETURNING id
            "#;

pub const SQL_ORG_SYNC_02: &str = r#"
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
            "#;

pub const SQL_ORG_SYNC_03: &str =
    "SELECT provider_subject, user_id FROM user_identities WHERE provider = 'nusawork'";

pub const SQL_ORG_SYNC_04: &str = r#"
                    UPDATE users
                    SET nik = $2,
                        email = $3,
                        full_name = $4,
                        job_title = $5,
                        timezone = $6,
                        primary_branch_id = COALESCE($7, primary_branch_id),
                        primary_dept_id = COALESCE($8, primary_dept_id)
                    WHERE id = $1
                    "#;

pub const SQL_ORG_SYNC_05: &str = r#"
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
                    "#;

pub const SQL_ORG_SYNC_06: &str = r#"
                    INSERT INTO user_identities (user_id, provider, provider_subject, is_active)
                    VALUES ($1, 'nusawork', $2, TRUE)
                    ON CONFLICT (provider, provider_subject) DO NOTHING
                    "#;

pub const SQL_ORG_SYNC_07: &str = "UPDATE users SET status = 'active' WHERE id = $1";

pub const SQL_ORG_SYNC_08: &str = r#"
                SELECT id, manager_id
                FROM reporting_relationships
                WHERE employee_id = $1
                  AND relationship_type = 'direct'
                  AND source = 'nusawork'
                  AND effective_to IS NULL
                ORDER BY effective_from DESC
                LIMIT 1
                "#;

pub const SQL_ORG_SYNC_09: &str =
    "UPDATE reporting_relationships SET effective_to = NOW() WHERE id = $1";

pub const SQL_ORG_SYNC_10: &str = r#"
                        INSERT INTO reporting_relationships (
                            employee_id,
                            manager_id,
                            relationship_type,
                            source,
                            effective_from
                        )
                        VALUES ($1, $2, 'direct', 'nusawork', NOW())
                        "#;

pub const SQL_ORG_SYNC_11: &str =
    "UPDATE reporting_relationships SET effective_to = NOW() WHERE id = $1";

pub const SQL_ORG_SYNC_12: &str = r#"
                        INSERT INTO reporting_relationships (
                            employee_id,
                            manager_id,
                            relationship_type,
                            source,
                            effective_from
                        )
                        VALUES ($1, $2, 'direct', 'nusawork', NOW())
                        "#;

pub const SQL_ORG_SYNC_13: &str = r#"
                    INSERT INTO leave_records (user_id, leave_date, leave_type, status, source)
                    VALUES ($1, $2, $3, $4, 'nusawork')
                    ON CONFLICT (user_id, leave_date, leave_type) DO UPDATE SET
                        status = EXCLUDED.status
                    "#;

pub const SQL_ORG_SYNC_14: &str = r#"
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
                    "#;

pub const SQL_ORG_SYNC_15: &str = r#"
            INSERT INTO teams (name, slug, description)
            VALUES ($1, $2, $3)
            RETURNING id, name, slug, description, status, created_at, updated_at
            "#;

pub const SQL_ORG_SYNC_16: &str = r#"
            UPDATE teams
            SET name = $2, description = $3
            WHERE id = $1
            RETURNING id, name, slug, description, status, created_at, updated_at
            "#;

pub const SQL_ORG_SYNC_17: &str = r#"
            UPDATE teams
            SET status = 'archived'
            WHERE id = $1
            RETURNING id, name, slug, description, status, created_at, updated_at
            "#;

pub const SQL_ORG_SYNC_18: &str = r#"
            INSERT INTO team_memberships (team_id, user_id, team_role)
            VALUES ($1, $2, $3)
            RETURNING id, team_id, user_id, team_role, created_at, updated_at
            "#;

pub const SQL_ORG_SYNC_19: &str =
    "DELETE FROM team_memberships WHERE team_id = $1 AND user_id = $2";

pub const SQL_ORG_SYNC_20: &str = r#"
            SELECT t.id, t.name, t.slug, t.description, t.status, t.created_at, t.updated_at
            FROM teams t
            INNER JOIN team_memberships tm ON tm.team_id = t.id
            WHERE tm.user_id = $1 AND t.status = 'active'
            ORDER BY t.name ASC
            "#;

pub const SQL_ORG_SYNC_21: &str = r#"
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
            "#;

pub const SQL_ORG_SYNC_22: &str = r#"
            SELECT DISTINCT employee_id
            FROM reporting_relationships
            WHERE manager_id = $1
              AND effective_from <= $2
              AND (effective_to IS NULL OR effective_to > $2)
            "#;

pub const SQL_ORG_SYNC_23: &str = r#"
            INSERT INTO work_calendars (calendar_date, is_holiday, is_workday, label)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (calendar_date) DO UPDATE SET
                is_holiday = EXCLUDED.is_holiday,
                is_workday = EXCLUDED.is_workday,
                label = EXCLUDED.label
            RETURNING id, calendar_date, is_holiday, is_workday, label, created_at, updated_at
            "#;

pub const SQL_ORG_SYNC_24: &str = r#"
            SELECT id, calendar_date, is_holiday, is_workday, label, created_at, updated_at
            FROM work_calendars
            WHERE calendar_date >= $1 AND calendar_date <= $2
            ORDER BY calendar_date ASC
            "#;

pub const SQL_DASHBOARD_01: &str = r#"
            SELECT EXISTS(
                SELECT 1
                FROM user_roles
                WHERE user_id = $1
                  AND role_code = $2
                  AND is_active = TRUE
                  AND revoked_at IS NULL
            )
            "#;

pub const SQL_DASHBOARD_02: &str = r#"
            SELECT calendar_date, is_holiday, is_workday
            FROM work_calendars
            WHERE calendar_date BETWEEN $1 AND $2
            "#;

pub const SQL_DASHBOARD_03: &str = r#"
            SELECT DISTINCT leave_date
            FROM leave_records
            WHERE user_id = $1
              AND leave_date BETWEEN $2 AND $3
              AND status = 'approved'
            "#;

pub const SQL_DASHBOARD_04: &str = r#"
            SELECT entry_date, status
            FROM diary_entries
            WHERE user_id = $1
              AND entry_date BETWEEN $2 AND $3
            "#;

pub const SQL_DASHBOARD_05: &str = r#"
            SELECT DISTINCT activity_date
            FROM activity_items
            WHERE user_id = $1
              AND activity_date BETWEEN $2 AND $3
              AND is_deleted = FALSE
            "#;

pub const SQL_DASHBOARD_06: &str = r#"
            SELECT DISTINCT presence_date
            FROM presence_records
            WHERE user_id = $1
              AND presence_date BETWEEN $2 AND $3
              AND presence_status = 'unknown'
            "#;

pub const SQL_DASHBOARD_07: &str = r#"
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
            "#;

pub const SQL_DASHBOARD_08: &str =
    r#"SELECT id FROM users WHERE status = 'active' ORDER BY created_at ASC"#;

pub const SQL_DASHBOARD_09: &str = r#"
            SELECT COUNT(*)
            FROM diary_entries
            WHERE entry_date BETWEEN $1 AND $2
              AND status IN ('published', 'locked')
            "#;

pub const SQL_DASHBOARD_10: &str = r#"
            SELECT COUNT(*)
            FROM diary_entries
            WHERE entry_date BETWEEN $1 AND $2
              AND status = 'draft'
            "#;

pub const SQL_DASHBOARD_11: &str =
    r#"SELECT COUNT(*) FROM integration_events WHERE payload_status = 'failed'"#;

pub const SQL_DASHBOARD_12: &str =
    r#"SELECT COUNT(*) FROM integration_events WHERE payload_status = 'queued_for_mapping'"#;

pub const SQL_DASHBOARD_13: &str =
    r#"SELECT status FROM nusawork_sync_runs ORDER BY started_at DESC LIMIT 1"#;

pub const SQL_DASHBOARD_14: &str =
    r#"SELECT COUNT(*) FROM nusawork_sync_runs WHERE status IN ('degraded', 'failed')"#;

pub const SQL_ADMIN_01: &str = r#"
                    SELECT EXISTS(
                        SELECT 1 FROM user_roles
                        WHERE user_id = $1
                          AND role_code = $2
                          AND scope_type = $3
                          AND is_active = TRUE
                          AND revoked_at IS NULL
                    )
                    "#;

pub const SQL_ADMIN_02: &str = r#"
                    SELECT EXISTS(
                        SELECT 1 FROM user_roles
                        WHERE user_id = $1
                          AND role_code = $2
                          AND is_active = TRUE
                          AND revoked_at IS NULL
                    )
                    "#;

pub const SQL_ADMIN_03: &str = r#"
            INSERT INTO audit_logs (
                actor_user_id, category, action, entity_type, entity_id, metadata
            )
            VALUES ($1, $2, $3, $4, $5, $6)
            "#;

pub const SQL_ADMIN_04: &str = r#"
            SELECT organization_name, default_timezone, identity_mode, google_sso_enabled,
                   google_allowed_domains, local_auth_enabled, edit_lock_hours_after_day_end,
                   work_days, diary_retention_days, audit_log_retention_days,
                   ai_daily_quota_per_user, settings_json
            FROM installation_settings
            WHERE singleton_key = TRUE
            "#;

pub const SQL_ADMIN_05: &str = r#"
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
            "#;

pub const SQL_ADMIN_06: &str = r#"
            INSERT INTO work_calendars (calendar_date, is_holiday, is_workday, label)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (calendar_date) DO UPDATE SET
                is_holiday = EXCLUDED.is_holiday,
                is_workday = EXCLUDED.is_workday,
                label = EXCLUDED.label
            RETURNING id
            "#;

pub const SQL_ADMIN_07: &str = r#"
            INSERT INTO user_roles (user_id, role_code, scope_type, scope_target_id, is_active)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (user_id, role_code, scope_type, scope_target_id) DO UPDATE SET
                is_active = EXCLUDED.is_active,
                revoked_at = CASE WHEN EXCLUDED.is_active THEN NULL ELSE NOW() END
            RETURNING id
            "#;

pub const SQL_ADMIN_08: &str = r#"
            SELECT id, name, source_type, is_active, created_at
            FROM integration_sources
            ORDER BY name ASC
            "#;

pub const SQL_ADMIN_09: &str = r#"UPDATE integration_sources SET is_active = $2 WHERE id = $1"#;

pub const SQL_ADMIN_10: &str = r#"
            SELECT id, diary_entry_id, version_number, edited_by, edit_reason, created_at
            FROM diary_entry_versions
            ORDER BY created_at DESC
            LIMIT $1
            "#;

pub const SQL_ADMIN_11: &str = r#"
            SELECT id, actor_user_id, category, action, entity_type, entity_id, metadata, created_at
            FROM audit_logs
            WHERE category = ANY($1)
            ORDER BY created_at DESC
            LIMIT $2
            "#;

pub const SQL_ADMIN_12: &str = r#"
            SELECT id, batch_id, integration_source_id, external_id, event_type,
                   payload_status, error_message, retry_count, created_at
            FROM integration_events
            ORDER BY created_at DESC
            LIMIT $1
            "#;

pub const SQL_ADMIN_13: &str = r#"
            SELECT id, user_id, feature, provider, model, prompt_tokens,
                   completion_tokens, redaction_count, status, created_at
            FROM ai_generations
            ORDER BY created_at DESC
            LIMIT $1
            "#;

pub const SQL_ADMIN_14: &str =
    r#"SELECT content_html FROM diary_entries WHERE id = $1 AND status IN ('published', 'locked')"#;
