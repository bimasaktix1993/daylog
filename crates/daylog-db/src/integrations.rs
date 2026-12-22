//! Repository queries and SQL definitions for the `integrations` domain.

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
pub struct IntegrationsRepository {
    pool: PgPool,
}

impl IntegrationsRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

pub const SQL_INTEGRATIONS_API_01: &str = r#"
            INSERT INTO integration_sources (slug, name, auth_type, api_key_hash, webhook_secret, status)
            VALUES ($1, $2, $3, $4, $5, 'active')
            RETURNING id, slug, name, auth_type, status, created_at, updated_at
            "#;

pub const SQL_INTEGRATIONS_API_02: &str = r#"
            SELECT id, slug, name, auth_type, status, created_at, updated_at
            FROM integration_sources
            WHERE status = 'active'
              AND (api_key_hash = $1 OR previous_api_key_hash = $1)
            LIMIT 1
            "#;

pub const SQL_INTEGRATIONS_API_03: &str = r#"
            INSERT INTO external_identity_mappings (integration_source_id, external_user_id, user_id)
            VALUES ($1, $2, $3)
            ON CONFLICT (integration_source_id, external_user_id) DO UPDATE SET
                user_id = EXCLUDED.user_id
            "#;

pub const SQL_INTEGRATIONS_API_04: &str = r#"
                SELECT u.id
                FROM external_identity_mappings m
                INNER JOIN users u ON u.id = m.user_id
                WHERE m.integration_source_id = $1
                  AND m.external_user_id = $2
                  AND u.status = 'active'
                LIMIT 1
                "#;

pub const SQL_INTEGRATIONS_API_05: &str =
    "SELECT id FROM users WHERE nik = $1 AND status = 'active' LIMIT 1";

pub const SQL_INTEGRATIONS_API_06: &str =
    "SELECT id FROM users WHERE LOWER(email) = LOWER($1) AND status = 'active' LIMIT 1";

pub const SQL_INTEGRATIONS_API_07: &str = r#"
                            INSERT INTO integration_events
                                (batch_id, integration_source_id, external_id, event_type, payload, payload_status, error_message)
                            VALUES ($1, $2, $3, 'activity_upsert', $4, 'queued_for_mapping', 'Employee mapping not found or inactive')
                            "#;

pub const SQL_INTEGRATIONS_API_08: &str =
    "SELECT status FROM diary_entries WHERE user_id = $1 AND entry_date = $2 LIMIT 1";

pub const SQL_INTEGRATIONS_API_09: &str = r#"
            INSERT INTO activity_items (
                integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description, activity_date, activity_timestamp,
                received_timestamp, source_url, status, is_late, is_deleted,
                source_updated_at, metadata
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW(), $11, $12, $13, FALSE, $14, $15)
            ON CONFLICT (integration_source_id, external_id) DO UPDATE SET
                user_id = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.user_id ELSE activity_items.user_id END,
                team_id = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.team_id ELSE activity_items.team_id END,
                branch_id = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.branch_id ELSE activity_items.branch_id END,
                activity_type = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.activity_type ELSE activity_items.activity_type END,
                title = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.title ELSE activity_items.title END,
                description = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.description ELSE activity_items.description END,
                source_url = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.source_url ELSE activity_items.source_url END,
                status = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.status ELSE activity_items.status END,
                metadata = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.metadata ELSE activity_items.metadata END,
                source_updated_at = GREATEST(activity_items.source_updated_at, EXCLUDED.source_updated_at),
                is_late = activity_items.is_late OR EXCLUDED.is_late
            RETURNING
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description, activity_date, activity_timestamp,
                received_timestamp, source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted, source_updated_at, metadata, created_at, updated_at
            "#;

pub const SQL_INTEGRATIONS_API_10: &str = r#"
                SELECT batch_id
                FROM integration_events
                WHERE integration_source_id = $1 AND idempotency_key = $2
                LIMIT 1
                "#;

pub const SQL_INTEGRATIONS_API_11: &str = r#"
                INSERT INTO integration_events
                    (batch_id, integration_source_id, idempotency_key, event_type, payload, payload_status)
                VALUES ($1, $2, $3, 'activity_batch', $4, 'processed')
                "#;

pub const SQL_INTEGRATIONS_API_12: &str = r#"
            UPDATE activity_items
            SET
                title = CASE WHEN $3 >= source_updated_at THEN COALESCE($4, title) ELSE title END,
                description = CASE WHEN $3 >= source_updated_at THEN COALESCE($5, description) ELSE description END,
                status = CASE WHEN $3 >= source_updated_at THEN COALESCE($6, status) ELSE status END,
                source_url = CASE WHEN $3 >= source_updated_at THEN COALESCE($7, source_url) ELSE source_url END,
                metadata = CASE WHEN $3 >= source_updated_at THEN COALESCE($8, metadata) ELSE metadata END,
                source_updated_at = GREATEST(source_updated_at, $3)
            WHERE integration_source_id = $1 AND external_id = $2
            RETURNING
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description, activity_date, activity_timestamp,
                received_timestamp, source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted, source_updated_at, metadata, created_at, updated_at
            "#;

pub const SQL_INTEGRATIONS_API_13: &str = r#"
            UPDATE activity_items
            SET
                is_deleted = CASE WHEN $3 >= source_updated_at THEN TRUE ELSE is_deleted END,
                status = CASE WHEN $3 >= source_updated_at THEN 'deleted' ELSE status END,
                source_updated_at = GREATEST(source_updated_at, $3)
            WHERE integration_source_id = $1 AND external_id = $2
            RETURNING
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description, activity_date, activity_timestamp,
                received_timestamp, source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted, source_updated_at, metadata, created_at, updated_at
            "#;

pub const SQL_INTEGRATIONS_API_14: &str = r#"
            SELECT id, batch_id, integration_source_id, idempotency_key, external_id,
                   event_type, payload, payload_status, error_message, retry_count,
                   created_at, updated_at
            FROM integration_events
            WHERE integration_source_id = $1
              AND payload_status IN ('queued_for_mapping', 'failed')
            ORDER BY created_at ASC
            "#;

pub const SQL_INTEGRATIONS_API_15: &str = r#"
            SELECT id, batch_id, integration_source_id, idempotency_key, external_id,
                   event_type, payload, payload_status, error_message, retry_count,
                   created_at, updated_at
            FROM integration_events
            WHERE id = $1
            "#;

pub const SQL_INTEGRATIONS_API_16: &str = r#"
            UPDATE integration_events
            SET payload_status = $2, retry_count = retry_count + 1
            WHERE id = $1
            "#;

pub const SQL_INTEGRATIONS_API_17: &str = "SELECT user_id FROM activity_items WHERE id = $1";

pub const SQL_INTEGRATIONS_API_18: &str = r#"
            UPDATE activity_items
            SET is_hidden_by_user = $2
            WHERE id = $1
            RETURNING
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description, activity_date, activity_timestamp,
                received_timestamp, source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted, source_updated_at, metadata, created_at, updated_at
            "#;

pub const SQL_INTEGRATIONS_API_19: &str = r#"
            SELECT
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description, activity_date, activity_timestamp,
                received_timestamp, source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted, source_updated_at, metadata, created_at, updated_at
            FROM activity_items
            WHERE user_id = $1
              AND activity_date = $2
              AND is_deleted = FALSE
              AND ($3 = TRUE OR is_hidden_by_user = FALSE)
            ORDER BY activity_timestamp ASC
            "#;

pub const SQL_INTEGRATIONS_API_20: &str = "SELECT id, webhook_secret FROM integration_sources WHERE slug = $1 AND status = 'active' LIMIT 1";

pub const SQL_SALES_CONTEXT_01: &str = "SELECT status FROM users WHERE id = $1";

pub const SQL_SALES_CONTEXT_02: &str = r#"
            SELECT role_code, scope_type, scope_target_id
            FROM user_roles
            WHERE user_id = $1 AND is_active = TRUE AND revoked_at IS NULL
            "#;

pub const SQL_SALES_CONTEXT_03: &str = r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#;

pub const SQL_SALES_CONTEXT_04: &str =
    "SELECT employee_id, manager_id, effective_from, effective_to FROM reporting_relationships";

pub const SQL_SALES_CONTEXT_05: &str = r#"
            SELECT id, nik, primary_branch_id, primary_dept_id
            FROM users
            WHERE nik = $1 AND status = 'active'
            LIMIT 1
            "#;

pub const SQL_SALES_CONTEXT_06: &str = r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#;

pub const SQL_SALES_CONTEXT_07: &str = r#"
            SELECT
                external_id, activity_type, title, description,
                activity_date, activity_timestamp, source_url, status, metadata
            FROM activity_items
            WHERE user_id = $1
              AND is_deleted = FALSE
              AND activity_date >= $2
              AND activity_date <= $3
            ORDER BY activity_timestamp ASC
            "#;
