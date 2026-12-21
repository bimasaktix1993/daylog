use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use chrono::{DateTime, Datelike, NaiveDate, Timelike, Utc, Weekday};
use chrono_tz::Tz;
use daylog_core::compliance::{
    should_send_daily_reminder, DiaryStatus, ReminderCheckInput, ReminderDecision,
};
use lettre::{
    message::Mailbox, transport::smtp::authentication::Credentials, AsyncSmtpTransport,
    AsyncTransport, Message, Tokio1Executor,
};
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Row};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum NotificationError {
    #[error("unauthorized")]
    Unauthorized,
    #[error("not found")]
    NotFound,
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("email error: {0}")]
    Email(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

impl IntoResponse for NotificationError {
    fn into_response(self) -> Response {
        let (status, msg) = match &self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, self.to_string()),
            Self::NotFound => (StatusCode::NOT_FOUND, self.to_string()),
            Self::InvalidInput(_) => (StatusCode::BAD_REQUEST, self.to_string()),
            Self::Email(_) | Self::Database(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, self.to_string())
            }
        };
        (status, Json(serde_json::json!({ "error": msg }))).into_response()
    }
}

#[derive(Debug, Clone)]
pub struct OutboundEmail {
    pub to: String,
    pub subject: String,
    pub body: String,
}

pub trait EmailSender: Send + Sync + 'static {
    fn send(
        &self,
        email: OutboundEmail,
    ) -> Pin<Box<dyn Future<Output = Result<(), NotificationError>> + Send + '_>>;
}

#[derive(Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    pub from_address: String,
}

#[derive(Clone)]
pub struct LettreSmtpSender {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl LettreSmtpSender {
    pub fn new(config: &SmtpConfig) -> Result<Self, NotificationError> {
        let from: Mailbox = config
            .from_address
            .parse()
            .map_err(|e| NotificationError::InvalidInput(format!("invalid from address: {e}")))?;

        let mut builder = AsyncSmtpTransport::<Tokio1Executor>::relay(&config.host)
            .map_err(|e| NotificationError::Email(format!("smtp relay init failed: {e}")))?
            .port(config.port);

        if let (Some(u), Some(p)) = (&config.username, &config.password) {
            builder = builder.credentials(Credentials::new(u.clone(), p.clone()));
        }

        Ok(Self {
            transport: builder.build(),
            from,
        })
    }
}

impl EmailSender for LettreSmtpSender {
    fn send(
        &self,
        email: OutboundEmail,
    ) -> Pin<Box<dyn Future<Output = Result<(), NotificationError>> + Send + '_>> {
        let from = self.from.clone();
        let transport = self.transport.clone();
        Box::pin(async move {
            let to: Mailbox = email
                .to
                .parse()
                .map_err(|e| NotificationError::InvalidInput(format!("invalid recipient: {e}")))?;
            let msg = Message::builder()
                .from(from)
                .to(to)
                .subject(email.subject)
                .body(email.body)
                .map_err(|e| NotificationError::Email(format!("build message failed: {e}")))?;
            transport
                .send(msg)
                .await
                .map_err(|e| NotificationError::Email(format!("smtp send failed: {e}")))?;
            Ok(())
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct NotificationRecord {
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

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct NotificationPreferences {
    pub daily_reminder_enabled: bool,
    pub draft_reminder_enabled: bool,
    pub comment_mention_enabled: bool,
    pub email_enabled: bool,
    pub work_start_hour: i16,
    pub work_end_hour: i16,
    pub timezone: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ListNotificationsQuery {
    #[serde(default)]
    pub unread_only: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReminderRunReport {
    pub target_date: NaiveDate,
    pub queued_count: usize,
    pub skipped_already_submitted: usize,
    pub skipped_excused_day: usize,
    pub skipped_outside_work_hours: usize,
    pub skipped_user_preference: usize,
    pub skipped_duplicate: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct EmailDispatchReport {
    pub sent_count: usize,
    pub failed_count: usize,
}

pub struct NotificationService {
    pool: PgPool,
    email_sender: Option<Arc<dyn EmailSender>>,
}

impl Clone for NotificationService {
    fn clone(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            email_sender: self.email_sender.clone(),
        }
    }
}

impl NotificationService {
    pub fn new(pool: PgPool, email_sender: Option<Arc<dyn EmailSender>>) -> Self {
        Self { pool, email_sender }
    }

    pub async fn list_notifications(
        &self,
        user_id: Uuid,
        unread_only: bool,
    ) -> Result<Vec<NotificationRecord>, NotificationError> {
        let rows = if unread_only {
            sqlx::query(
                r#"
                SELECT id, user_id, notification_type, title, body, reference_type, reference_id,
                       channel, email_status, is_read, read_at, created_at
                FROM notifications
                WHERE user_id = $1 AND is_read = FALSE
                ORDER BY created_at DESC
                LIMIT 100
                "#,
            )
            .bind(user_id)
            .fetch_all(&self.pool)
            .await?
        } else {
            sqlx::query(
                r#"
                SELECT id, user_id, notification_type, title, body, reference_type, reference_id,
                       channel, email_status, is_read, read_at, created_at
                FROM notifications
                WHERE user_id = $1
                ORDER BY created_at DESC
                LIMIT 100
                "#,
            )
            .bind(user_id)
            .fetch_all(&self.pool)
            .await?
        };

        Ok(rows
            .into_iter()
            .map(|r| NotificationRecord {
                id: r.get("id"),
                user_id: r.get("user_id"),
                notification_type: r.get("notification_type"),
                title: r.get("title"),
                body: r.get("body"),
                reference_type: r.get("reference_type"),
                reference_id: r.get("reference_id"),
                channel: r.get("channel"),
                email_status: r.get("email_status"),
                is_read: r.get("is_read"),
                read_at: r.get("read_at"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn mark_as_read(
        &self,
        user_id: Uuid,
        notification_id: Uuid,
    ) -> Result<(), NotificationError> {
        let affected = sqlx::query(
            r#"
            UPDATE notifications
            SET is_read = TRUE, read_at = COALESCE(read_at, NOW())
            WHERE id = $1 AND user_id = $2
            "#,
        )
        .bind(notification_id)
        .bind(user_id)
        .execute(&self.pool)
        .await?
        .rows_affected();

        if affected == 0 {
            return Err(NotificationError::NotFound);
        }
        Ok(())
    }

    pub async fn upsert_preferences(
        &self,
        user_id: Uuid,
        prefs: &NotificationPreferences,
    ) -> Result<NotificationPreferences, NotificationError> {
        if prefs.work_start_hour < 0
            || prefs.work_start_hour > 23
            || prefs.work_end_hour < 1
            || prefs.work_end_hour > 24
            || prefs.work_start_hour >= prefs.work_end_hour
        {
            return Err(NotificationError::InvalidInput(
                "work_start_hour must be < work_end_hour within 0..24".to_string(),
            ));
        }
        prefs
            .timezone
            .parse::<Tz>()
            .map_err(|_| NotificationError::InvalidInput("invalid IANA timezone".to_string()))?;

        sqlx::query(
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
        )
        .bind(user_id)
        .bind(prefs.daily_reminder_enabled)
        .bind(prefs.draft_reminder_enabled)
        .bind(prefs.comment_mention_enabled)
        .bind(prefs.email_enabled)
        .bind(prefs.work_start_hour)
        .bind(prefs.work_end_hour)
        .bind(&prefs.timezone)
        .execute(&self.pool)
        .await?;

        Ok(prefs.clone())
    }

    /// Evaluates active users against `work_calendars`, `leave_records`, `diary_entries`,
    /// and local working hours to queue anti-spam daily reminders (PRD Section 9.6, BR-005).
    pub async fn queue_daily_reminders(
        &self,
        target_date: NaiveDate,
        now_utc: DateTime<Utc>,
        org_mandatory_reminder: bool,
    ) -> Result<ReminderRunReport, NotificationError> {
        let mut report = ReminderRunReport {
            target_date,
            queued_count: 0,
            skipped_already_submitted: 0,
            skipped_excused_day: 0,
            skipped_outside_work_hours: 0,
            skipped_user_preference: 0,
            skipped_duplicate: 0,
        };

        let cal = sqlx::query(
            r#"SELECT is_holiday, is_workday FROM work_calendars WHERE calendar_date = $1"#,
        )
        .bind(target_date)
        .fetch_optional(&self.pool)
        .await?;
        let is_weekend = matches!(target_date.weekday(), Weekday::Sat | Weekday::Sun);
        let (is_holiday, is_unscheduled) = match cal {
            Some(row) => (
                row.get::<bool, _>("is_holiday"),
                !row.get::<bool, _>("is_workday"),
            ),
            None => (false, is_weekend),
        };

        let users = sqlx::query(
            r#"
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
            "#,
        )
        .bind(target_date)
        .fetch_all(&self.pool)
        .await?;

        for row in users {
            let user_id: Uuid = row.get("id");
            let diary_status_str: Option<String> = row.get("diary_status");
            let diary_status = diary_status_str.as_deref().and_then(DiaryStatus::from_db);
            let is_on_leave: bool = row.get("is_on_leave");
            let daily_reminder_enabled: bool = row.get("daily_reminder_enabled");
            let email_enabled: bool = row.get("email_enabled");
            let work_start_hour: i16 = row.get("work_start_hour");
            let work_end_hour: i16 = row.get("work_end_hour");
            let tz_name: String = row.get("timezone");
            let tz: Tz = tz_name.parse().unwrap_or(chrono_tz::Asia::Jakarta);
            let local_hour = now_utc.with_timezone(&tz).hour() as u8;

            let decision = should_send_daily_reminder(&ReminderCheckInput {
                diary_status,
                is_on_leave,
                is_holiday,
                is_unscheduled,
                local_hour,
                work_start_hour: work_start_hour as u8,
                work_end_hour: work_end_hour as u8,
                user_reminders_enabled: daily_reminder_enabled,
                org_mandatory_reminder,
            });

            match decision {
                ReminderDecision::SkipAlreadySubmitted => {
                    report.skipped_already_submitted += 1;
                    continue;
                }
                ReminderDecision::SkipExcusedDay => {
                    report.skipped_excused_day += 1;
                    continue;
                }
                ReminderDecision::SkipOutsideWorkHours => {
                    report.skipped_outside_work_hours += 1;
                    continue;
                }
                ReminderDecision::SkipUserPreference => {
                    report.skipped_user_preference += 1;
                    continue;
                }
                ReminderDecision::Send => {}
            }

            let dedupe_key = format!("daily_reminder:{user_id}:{target_date}");
            let email_status = if email_enabled { "pending" } else { "skipped" };
            let inserted = sqlx::query(
                r#"
                INSERT INTO notifications (
                    user_id, notification_type, title, body,
                    channel, email_status, dedupe_key
                )
                VALUES ($1, 'daily_reminder', $2, $3, 'in_app', $4, $5)
                ON CONFLICT (dedupe_key) WHERE dedupe_key IS NOT NULL DO NOTHING
                "#,
            )
            .bind(user_id)
            .bind(format!("Pengingat Diary {target_date}"))
            .bind(format!(
                "Jangan lupa lengkapi dan publikasikan Daylog Anda untuk tanggal {target_date}."
            ))
            .bind(email_status)
            .bind(dedupe_key)
            .execute(&self.pool)
            .await?
            .rows_affected();

            if inserted == 1 {
                report.queued_count += 1;
            } else {
                report.skipped_duplicate += 1;
            }
        }

        Ok(report)
    }

    /// Sends notification for a draft reminder or H+1 lock deadline.
    pub async fn queue_draft_or_lock_reminders(
        &self,
        target_date: NaiveDate,
        notification_type: &str,
    ) -> Result<usize, NotificationError> {
        if !matches!(notification_type, "draft_reminder" | "lock_deadline_h1") {
            return Err(NotificationError::InvalidInput(
                "notification_type must be draft_reminder or lock_deadline_h1".to_string(),
            ));
        }
        let rows = sqlx::query(
            r#"
            SELECT d.id AS entry_id, d.user_id, COALESCE(p.email_enabled, TRUE) AS email_enabled
            FROM diary_entries d
            JOIN users u ON u.id = d.user_id AND u.status = 'active'
            LEFT JOIN notification_preferences p ON p.user_id = d.user_id
            WHERE d.entry_date = $1
              AND d.status = 'draft'
              AND COALESCE(p.draft_reminder_enabled, TRUE) = TRUE
            "#,
        )
        .bind(target_date)
        .fetch_all(&self.pool)
        .await?;

        let mut queued = 0usize;
        for row in rows {
            let entry_id: Uuid = row.get("entry_id");
            let user_id: Uuid = row.get("user_id");
            let email_enabled: bool = row.get("email_enabled");
            let dedupe_key = format!("{notification_type}:{user_id}:{target_date}");
            let (title, body) = if notification_type == "lock_deadline_h1" {
                (
                    format!("Batas Perubahan H+1 Diary {target_date}"),
                    format!(
                        "Diary {target_date} akan segera terkunci otomatis. Segera publikasikan."
                    ),
                )
            } else {
                (
                    format!("Draft Diary Belum Dipublikasikan ({target_date})"),
                    format!("Anda masih memiliki draft Daylog untuk {target_date}."),
                )
            };
            let email_status = if email_enabled { "pending" } else { "skipped" };
            let affected = sqlx::query(
                r#"
                INSERT INTO notifications (
                    user_id, notification_type, title, body,
                    reference_type, reference_id, channel, email_status, dedupe_key
                )
                VALUES ($1, $2, $3, $4, 'diary_entry', $5, 'in_app', $6, $7)
                ON CONFLICT (dedupe_key) WHERE dedupe_key IS NOT NULL DO NOTHING
                "#,
            )
            .bind(user_id)
            .bind(notification_type)
            .bind(title)
            .bind(body)
            .bind(entry_id)
            .bind(email_status)
            .bind(dedupe_key)
            .execute(&self.pool)
            .await?
            .rows_affected();
            queued += affected as usize;
        }
        Ok(queued)
    }

    pub async fn notify_comment_or_mention(
        &self,
        recipient_id: Uuid,
        notification_type: &str,
        title: &str,
        body: &str,
        diary_entry_id: Uuid,
    ) -> Result<Option<Uuid>, NotificationError> {
        if !matches!(notification_type, "comment" | "mention") {
            return Err(NotificationError::InvalidInput(
                "notification_type must be comment or mention".to_string(),
            ));
        }

        let prefs = sqlx::query(
            r#"
            SELECT comment_mention_enabled, email_enabled
            FROM notification_preferences
            WHERE user_id = $1
            "#,
        )
        .bind(recipient_id)
        .fetch_optional(&self.pool)
        .await?;

        let (enabled, email_enabled) = match prefs {
            Some(row) => (
                row.get::<bool, _>("comment_mention_enabled"),
                row.get::<bool, _>("email_enabled"),
            ),
            None => (true, true),
        };
        if !enabled {
            return Ok(None);
        }

        let email_status = if email_enabled { "pending" } else { "skipped" };
        let id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO notifications (
                user_id, notification_type, title, body,
                reference_type, reference_id, channel, email_status
            )
            VALUES ($1, $2, $3, $4, 'diary_entry', $5, 'in_app', $6)
            RETURNING id
            "#,
        )
        .bind(recipient_id)
        .bind(notification_type)
        .bind(title)
        .bind(body)
        .bind(diary_entry_id)
        .bind(email_status)
        .fetch_one(&self.pool)
        .await?;

        Ok(Some(id))
    }

    pub async fn notify_admins_integration_failure(
        &self,
        source_name: &str,
        error_summary: &str,
    ) -> Result<usize, NotificationError> {
        let admin_ids: Vec<Uuid> = sqlx::query_scalar(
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
        .await?;

        let mut count = 0usize;
        for admin_id in admin_ids {
            sqlx::query(
                r#"
                INSERT INTO notifications (
                    user_id, notification_type, title, body, channel, email_status
                )
                VALUES ($1, 'integration_failure', $2, $3, 'in_app', 'pending')
                "#,
            )
            .bind(admin_id)
            .bind(format!("Alert Integrasi Gagal: {source_name}"))
            .bind(error_summary)
            .execute(&self.pool)
            .await?;
            count += 1;
        }
        Ok(count)
    }

    pub async fn process_pending_emails(
        &self,
        limit: i64,
    ) -> Result<EmailDispatchReport, NotificationError> {
        let Some(sender) = &self.email_sender else {
            return Ok(EmailDispatchReport {
                sent_count: 0,
                failed_count: 0,
            });
        };

        let rows = sqlx::query(
            r#"
            SELECT n.id, n.title, n.body, u.email
            FROM notifications n
            JOIN users u ON u.id = n.user_id
            WHERE n.email_status = 'pending'
              AND u.status = 'active'
            ORDER BY n.created_at ASC
            LIMIT $1
            "#,
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        let mut sent_count = 0usize;
        let mut failed_count = 0usize;

        for row in rows {
            let id: Uuid = row.get("id");
            let email = OutboundEmail {
                to: row.get("email"),
                subject: row.get("title"),
                body: row.get("body"),
            };

            match sender.send(email).await {
                Ok(()) => {
                    sqlx::query(
                        r#"UPDATE notifications SET email_status = 'sent', sent_at = NOW(), error_message = NULL WHERE id = $1"#,
                    )
                    .bind(id)
                    .execute(&self.pool)
                    .await?;
                    sent_count += 1;
                }
                Err(err) => {
                    sqlx::query(
                        r#"UPDATE notifications SET email_status = 'failed', error_message = $2 WHERE id = $1"#,
                    )
                    .bind(id)
                    .bind(err.to_string())
                    .execute(&self.pool)
                    .await?;
                    failed_count += 1;
                }
            }
        }

        Ok(EmailDispatchReport {
            sent_count,
            failed_count,
        })
    }
}

fn extract_actor_id(headers: &HeaderMap) -> Result<Uuid, NotificationError> {
    headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(NotificationError::Unauthorized)
}

async fn list_notifications_handler(
    State(service): State<NotificationService>,
    headers: HeaderMap,
    Query(query): Query<ListNotificationsQuery>,
) -> Result<Json<Vec<NotificationRecord>>, NotificationError> {
    let user_id = extract_actor_id(&headers)?;
    Ok(Json(
        service
            .list_notifications(user_id, query.unread_only)
            .await?,
    ))
}

async fn mark_read_handler(
    State(service): State<NotificationService>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, NotificationError> {
    let user_id = extract_actor_id(&headers)?;
    service.mark_as_read(user_id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn update_preferences_handler(
    State(service): State<NotificationService>,
    headers: HeaderMap,
    Json(prefs): Json<NotificationPreferences>,
) -> Result<Json<NotificationPreferences>, NotificationError> {
    let user_id = extract_actor_id(&headers)?;
    Ok(Json(service.upsert_preferences(user_id, &prefs).await?))
}

pub fn notifications_router(service: NotificationService) -> Router {
    Router::new()
        .route("/api/v1/notifications", get(list_notifications_handler))
        .route("/api/v1/notifications/:id/read", post(mark_read_handler))
        .route(
            "/api/v1/notifications/preferences",
            put(update_preferences_handler),
        )
        .with_state(service)
}
