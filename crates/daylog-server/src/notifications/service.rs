use super::*;

pub struct NotificationService {
    pub(super) pool: PgPool,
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
            daylog_db::notifications::query(daylog_db::notifications::SQL_NOTIFICATIONS_01)
                .bind(user_id)
                .fetch_all(&self.pool)
                .await?
        } else {
            daylog_db::notifications::query(daylog_db::notifications::SQL_NOTIFICATIONS_02)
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
        let affected =
            daylog_db::notifications::query(daylog_db::notifications::SQL_NOTIFICATIONS_03)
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

        daylog_db::notifications::query(daylog_db::notifications::SQL_NOTIFICATIONS_04)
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

        let cal = daylog_db::notifications::query(daylog_db::notifications::SQL_NOTIFICATIONS_05)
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

        let users = daylog_db::notifications::query(daylog_db::notifications::SQL_NOTIFICATIONS_06)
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
            let inserted =
                daylog_db::notifications::query(daylog_db::notifications::SQL_NOTIFICATIONS_07)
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
        let rows = daylog_db::notifications::query(daylog_db::notifications::SQL_NOTIFICATIONS_08)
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
            let affected =
                daylog_db::notifications::query(daylog_db::notifications::SQL_NOTIFICATIONS_09)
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

        let prefs = daylog_db::notifications::query(daylog_db::notifications::SQL_NOTIFICATIONS_10)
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
        let id: Uuid =
            daylog_db::notifications::query_scalar(daylog_db::notifications::SQL_NOTIFICATIONS_11)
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
        let admin_ids: Vec<Uuid> =
            daylog_db::notifications::query_scalar(daylog_db::notifications::SQL_NOTIFICATIONS_12)
                .fetch_all(&self.pool)
                .await?;

        let mut count = 0usize;
        for admin_id in admin_ids {
            daylog_db::notifications::query(daylog_db::notifications::SQL_NOTIFICATIONS_13)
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

        let rows = daylog_db::notifications::query(daylog_db::notifications::SQL_NOTIFICATIONS_14)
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
                    daylog_db::notifications::query(daylog_db::notifications::SQL_NOTIFICATIONS_15)
                        .bind(id)
                        .execute(&self.pool)
                        .await?;
                    sent_count += 1;
                }
                Err(err) => {
                    daylog_db::notifications::query(daylog_db::notifications::SQL_NOTIFICATIONS_16)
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

pub(super) fn extract_actor_id(headers: &HeaderMap) -> Result<Uuid, NotificationError> {
    headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(NotificationError::Unauthorized)
}
