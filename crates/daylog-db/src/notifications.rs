//! Repository queries and SQL definitions for the `notifications` domain.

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
pub struct NotificationsRepository {
    pool: PgPool,
}

impl NotificationsRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

pub const SQL_NOTIFICATIONS_01: &str = r#"
                SELECT id, user_id, notification_type, title, body, reference_type, reference_id,
                       channel, email_status, is_read, read_at, created_at
                FROM notifications
                WHERE user_id = $1 AND is_read = FALSE
                ORDER BY created_at DESC
                LIMIT 100
                "#;

pub const SQL_NOTIFICATIONS_02: &str = r#"
                SELECT id, user_id, notification_type, title, body, reference_type, reference_id,
                       channel, email_status, is_read, read_at, created_at
                FROM notifications
                WHERE user_id = $1
                ORDER BY created_at DESC
                LIMIT 100
                "#;

pub const SQL_NOTIFICATIONS_03: &str = r#"
            UPDATE notifications
            SET is_read = TRUE, read_at = COALESCE(read_at, NOW())
            WHERE id = $1 AND user_id = $2
            "#;

pub const SQL_NOTIFICATIONS_04: &str = r#"
            INSERT INTO notification_preferences (
                user_id, daily_reminder_enabled, draft_reminder_enabled,
                comment_mention_enabled, email_enabled, work_start_hour,
                work_end_hour, timezone
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            ON CONFLICT (user_id) DO UPDATE SET
                daily_reminder_enabled = EXCLUDED.daily_reminder_enabled,
                draft_reminder_enabled = EXCLUDED.draft_reminder_enabled,
                comment_mention_enabled = EXCLUDED.comment_mention_enabled,
                email_enabled = EXCLUDED.email_enabled,
                work_start_hour = EXCLUDED.work_start_hour,
                work_end_hour = EXCLUDED.work_end_hour,
                timezone = EXCLUDED.timezone
            "#;

pub const SQL_NOTIFICATIONS_05: &str =
    r#"SELECT is_holiday, is_workday FROM work_calendars WHERE calendar_date = $1"#;

pub const SQL_NOTIFICATIONS_06: &str = r#"
            SELECT
                u.id,
                d.status AS diary_status,
                EXISTS(
                    SELECT 1 FROM leave_records lr
                    WHERE lr.user_id = u.id
                      AND lr.leave_date = $1
                      AND lr.status = 'approved'
                ) AS is_on_leave,
                COALESCE(p.daily_reminder_enabled, TRUE) AS daily_reminder_enabled,
                COALESCE(p.email_enabled, TRUE) AS email_enabled,
                COALESCE(p.work_start_hour, 8::SMALLINT) AS work_start_hour,
                COALESCE(p.work_end_hour, 17::SMALLINT) AS work_end_hour,
                COALESCE(p.timezone, 'Asia/Jakarta') AS timezone
            FROM users u
            LEFT JOIN diary_entries d
                ON d.user_id = u.id AND d.entry_date = $1
            LEFT JOIN notification_preferences p
                ON p.user_id = u.id
            WHERE u.status = 'active'
            "#;

pub const SQL_NOTIFICATIONS_07: &str = r#"
                INSERT INTO notifications (
                    user_id, notification_type, title, body,
                    channel, email_status, dedupe_key
                )
                VALUES ($1, 'daily_reminder', $2, $3, 'in_app', $4, $5)
                ON CONFLICT (dedupe_key) WHERE dedupe_key IS NOT NULL DO NOTHING
                "#;

pub const SQL_NOTIFICATIONS_08: &str = r#"
            SELECT d.id AS entry_id, d.user_id, COALESCE(p.email_enabled, TRUE) AS email_enabled
            FROM diary_entries d
            JOIN users u ON u.id = d.user_id AND u.status = 'active'
            LEFT JOIN notification_preferences p ON p.user_id = d.user_id
            WHERE d.entry_date = $1
              AND d.status = 'draft'
              AND COALESCE(p.draft_reminder_enabled, TRUE) = TRUE
            "#;

pub const SQL_NOTIFICATIONS_09: &str = r#"
                INSERT INTO notifications (
                    user_id, notification_type, title, body,
                    reference_type, reference_id, channel, email_status, dedupe_key
                )
                VALUES ($1, $2, $3, $4, 'diary_entry', $5, 'in_app', $6, $7)
                ON CONFLICT (dedupe_key) WHERE dedupe_key IS NOT NULL DO NOTHING
                "#;

pub const SQL_NOTIFICATIONS_10: &str = r#"
            SELECT comment_mention_enabled, email_enabled
            FROM notification_preferences
            WHERE user_id = $1
            "#;

pub const SQL_NOTIFICATIONS_11: &str = r#"
            INSERT INTO notifications (
                user_id, notification_type, title, body,
                reference_type, reference_id, channel, email_status
            )
            VALUES ($1, $2, $3, $4, 'diary_entry', $5, 'in_app', $6)
            RETURNING id
            "#;

pub const SQL_NOTIFICATIONS_12: &str = r#"
            SELECT DISTINCT ur.user_id
            FROM user_roles ur
            JOIN users u ON u.id = ur.user_id AND u.status = 'active'
            WHERE ur.role_code = 'admin'
              AND ur.is_active = TRUE
              AND ur.revoked_at IS NULL
            "#;

pub const SQL_NOTIFICATIONS_13: &str = r#"
                INSERT INTO notifications (
                    user_id, notification_type, title, body, channel, email_status
                )
                VALUES ($1, 'integration_failure', $2, $3, 'in_app', 'pending')
                "#;

pub const SQL_NOTIFICATIONS_14: &str = r#"
            SELECT n.id, n.title, n.body, u.email
            FROM notifications n
            JOIN users u ON u.id = n.user_id
            WHERE n.email_status = 'pending'
              AND u.status = 'active'
            ORDER BY n.created_at ASC
            LIMIT $1
            "#;

pub const SQL_NOTIFICATIONS_15: &str = r#"UPDATE notifications SET email_status = 'sent', sent_at = NOW(), error_message = NULL WHERE id = $1"#;

pub const SQL_NOTIFICATIONS_16: &str =
    r#"UPDATE notifications SET email_status = 'failed', error_message = $2 WHERE id = $1"#;
