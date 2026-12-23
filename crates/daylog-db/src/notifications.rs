//! Repository queries for the `notifications` domain.
//!
//! Every static query here is checked against the schema at compile time
//! through the `sqlx::query*!` macros (offline cache in `.sqlx/`).

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct NotificationRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub notification_type: String,
    pub title: String,
    pub body: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<Uuid>,
    pub channel: String,
    pub email_status: String,
    pub is_read: bool,
    pub read_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct NotificationPreferencesInput<'a> {
    pub daily_reminder_enabled: bool,
    pub draft_reminder_enabled: bool,
    pub comment_mention_enabled: bool,
    pub email_enabled: bool,
    pub work_start_hour: i16,
    pub work_end_hour: i16,
    pub timezone: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub struct WorkCalendarDay {
    pub is_holiday: bool,
    pub is_workday: bool,
}

/// Active user evaluated for a daily reminder, with preference defaults applied.
#[derive(Debug, Clone)]
pub struct ReminderCandidateRow {
    pub id: Uuid,
    pub diary_status: Option<String>,
    pub is_on_leave: bool,
    pub daily_reminder_enabled: bool,
    pub email_enabled: bool,
    pub work_start_hour: i16,
    pub work_end_hour: i16,
    pub timezone: String,
}

#[derive(Debug, Clone)]
pub struct DailyReminderInsert<'a> {
    pub user_id: Uuid,
    pub title: &'a str,
    pub body: &'a str,
    pub email_status: &'a str,
    pub dedupe_key: &'a str,
}

#[derive(Debug, Clone)]
pub struct DraftReminderTargetRow {
    pub entry_id: Uuid,
    pub user_id: Uuid,
    pub email_enabled: bool,
}

#[derive(Debug, Clone)]
pub struct EntryReminderInsert<'a> {
    pub user_id: Uuid,
    pub notification_type: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub diary_entry_id: Uuid,
    pub email_status: &'a str,
    pub dedupe_key: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub struct CommentMentionPreferences {
    pub comment_mention_enabled: bool,
    pub email_enabled: bool,
}

#[derive(Debug, Clone)]
pub struct EntryNotificationInsert<'a> {
    pub user_id: Uuid,
    pub notification_type: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub diary_entry_id: Uuid,
    pub email_status: &'a str,
}

#[derive(Debug, Clone)]
pub struct PendingEmailRow {
    pub id: Uuid,
    pub title: String,
    pub body: String,
    pub email: String,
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

    /// Latest 100 unread notifications of a user, newest first.
    pub async fn list_unread(&self, user_id: Uuid) -> Result<Vec<NotificationRow>, sqlx::Error> {
        sqlx::query_as!(
            NotificationRow,
            r#"
            SELECT id, user_id, notification_type, title, body, reference_type, reference_id,
                   channel, email_status, is_read,
                   read_at AS "read_at?: DateTime<Utc>",
                   created_at AS "created_at: DateTime<Utc>"
            FROM notifications
            WHERE user_id = $1 AND is_read = FALSE
            ORDER BY created_at DESC
            LIMIT 100
            "#,
            user_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    /// Latest 100 notifications of a user (read or unread), newest first.
    pub async fn list_recent(&self, user_id: Uuid) -> Result<Vec<NotificationRow>, sqlx::Error> {
        sqlx::query_as!(
            NotificationRow,
            r#"
            SELECT id, user_id, notification_type, title, body, reference_type, reference_id,
                   channel, email_status, is_read,
                   read_at AS "read_at?: DateTime<Utc>",
                   created_at AS "created_at: DateTime<Utc>"
            FROM notifications
            WHERE user_id = $1
            ORDER BY created_at DESC
            LIMIT 100
            "#,
            user_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn mark_read(
        &self,
        notification_id: Uuid,
        user_id: Uuid,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE notifications
            SET is_read = TRUE, read_at = COALESCE(read_at, NOW())
            WHERE id = $1 AND user_id = $2
            "#,
            notification_id,
            user_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn upsert_preferences(
        &self,
        user_id: Uuid,
        prefs: &NotificationPreferencesInput<'_>,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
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
            "#,
            user_id,
            prefs.daily_reminder_enabled,
            prefs.draft_reminder_enabled,
            prefs.comment_mention_enabled,
            prefs.email_enabled,
            prefs.work_start_hour,
            prefs.work_end_hour,
            prefs.timezone,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn work_calendar_day(
        &self,
        calendar_date: NaiveDate,
    ) -> Result<Option<WorkCalendarDay>, sqlx::Error> {
        sqlx::query_as!(
            WorkCalendarDay,
            "SELECT is_holiday, is_workday FROM work_calendars WHERE calendar_date = $1",
            calendar_date as _,
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// Active users with their diary status, approved leave flag and
    /// notification preferences (defaults applied) for `target_date`.
    pub async fn reminder_candidates(
        &self,
        target_date: NaiveDate,
    ) -> Result<Vec<ReminderCandidateRow>, sqlx::Error> {
        sqlx::query_as!(
            ReminderCandidateRow,
            r#"
            SELECT
                u.id,
                d.status AS "diary_status?",
                EXISTS(
                    SELECT 1 FROM leave_records lr
                    WHERE lr.user_id = u.id
                      AND lr.leave_date = $1
                      AND lr.status = 'approved'
                ) AS "is_on_leave!",
                COALESCE(p.daily_reminder_enabled, TRUE) AS "daily_reminder_enabled!",
                COALESCE(p.email_enabled, TRUE) AS "email_enabled!",
                COALESCE(p.work_start_hour, 8::SMALLINT) AS "work_start_hour!",
                COALESCE(p.work_end_hour, 17::SMALLINT) AS "work_end_hour!",
                COALESCE(p.timezone, 'Asia/Jakarta') AS "timezone!"
            FROM users u
            LEFT JOIN diary_entries d
                ON d.user_id = u.id AND d.entry_date = $1
            LEFT JOIN notification_preferences p
                ON p.user_id = u.id
            WHERE u.status = 'active'
            "#,
            target_date as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    /// Inserts a deduplicated daily reminder; returns 0 when the dedupe key exists.
    pub async fn insert_daily_reminder(
        &self,
        reminder: &DailyReminderInsert<'_>,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            INSERT INTO notifications (
                user_id, notification_type, title, body,
                channel, email_status, dedupe_key
            )
            VALUES ($1, 'daily_reminder', $2, $3, 'in_app', $4, $5)
            ON CONFLICT (dedupe_key) WHERE dedupe_key IS NOT NULL DO NOTHING
            "#,
            reminder.user_id,
            reminder.title,
            reminder.body,
            reminder.email_status,
            reminder.dedupe_key,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    /// Draft entries of active users on `target_date` whose owners keep draft reminders on.
    pub async fn draft_reminder_targets(
        &self,
        target_date: NaiveDate,
    ) -> Result<Vec<DraftReminderTargetRow>, sqlx::Error> {
        sqlx::query_as!(
            DraftReminderTargetRow,
            r#"
            SELECT d.id AS entry_id, d.user_id, COALESCE(p.email_enabled, TRUE) AS "email_enabled!"
            FROM diary_entries d
            JOIN users u ON u.id = d.user_id AND u.status = 'active'
            LEFT JOIN notification_preferences p ON p.user_id = d.user_id
            WHERE d.entry_date = $1
              AND d.status = 'draft'
              AND COALESCE(p.draft_reminder_enabled, TRUE) = TRUE
            "#,
            target_date as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    /// Inserts a deduplicated diary-entry reminder; returns 0 when the dedupe key exists.
    pub async fn insert_entry_reminder(
        &self,
        reminder: &EntryReminderInsert<'_>,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            INSERT INTO notifications (
                user_id, notification_type, title, body,
                reference_type, reference_id, channel, email_status, dedupe_key
            )
            VALUES ($1, $2, $3, $4, 'diary_entry', $5, 'in_app', $6, $7)
            ON CONFLICT (dedupe_key) WHERE dedupe_key IS NOT NULL DO NOTHING
            "#,
            reminder.user_id,
            reminder.notification_type,
            reminder.title,
            reminder.body,
            reminder.diary_entry_id,
            reminder.email_status,
            reminder.dedupe_key,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn comment_mention_preferences(
        &self,
        user_id: Uuid,
    ) -> Result<Option<CommentMentionPreferences>, sqlx::Error> {
        sqlx::query_as!(
            CommentMentionPreferences,
            r#"
            SELECT comment_mention_enabled, email_enabled
            FROM notification_preferences
            WHERE user_id = $1
            "#,
            user_id,
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn insert_entry_notification(
        &self,
        notification: &EntryNotificationInsert<'_>,
    ) -> Result<Uuid, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            INSERT INTO notifications (
                user_id, notification_type, title, body,
                reference_type, reference_id, channel, email_status
            )
            VALUES ($1, $2, $3, $4, 'diary_entry', $5, 'in_app', $6)
            RETURNING id
            "#,
            notification.user_id,
            notification.notification_type,
            notification.title,
            notification.body,
            notification.diary_entry_id,
            notification.email_status,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn active_admin_ids(&self) -> Result<Vec<Uuid>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT DISTINCT ur.user_id
            FROM user_roles ur
            JOIN users u ON u.id = ur.user_id AND u.status = 'active'
            WHERE ur.role_code = 'admin'
              AND ur.is_active = TRUE
              AND ur.revoked_at IS NULL
            "#,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn insert_integration_failure(
        &self,
        admin_id: Uuid,
        title: &str,
        body: &str,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            INSERT INTO notifications (
                user_id, notification_type, title, body, channel, email_status
            )
            VALUES ($1, 'integration_failure', $2, $3, 'in_app', 'pending')
            "#,
            admin_id,
            title,
            body,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    /// Oldest pending e-mail notifications of active users.
    pub async fn pending_emails(&self, limit: i64) -> Result<Vec<PendingEmailRow>, sqlx::Error> {
        sqlx::query_as!(
            PendingEmailRow,
            r#"
            SELECT n.id, n.title, n.body, u.email
            FROM notifications n
            JOIN users u ON u.id = n.user_id
            WHERE n.email_status = 'pending'
              AND u.status = 'active'
            ORDER BY n.created_at ASC
            LIMIT $1
            "#,
            limit,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn mark_email_sent(&self, notification_id: Uuid) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            "UPDATE notifications SET email_status = 'sent', sent_at = NOW(), error_message = NULL WHERE id = $1",
            notification_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn mark_email_failed(
        &self,
        notification_id: Uuid,
        error_message: &str,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            "UPDATE notifications SET email_status = 'failed', error_message = $2 WHERE id = $1",
            notification_id,
            error_message,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }
}
