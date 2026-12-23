use super::*;
use daylog_db::notifications::{
    DailyReminderInsert, EntryNotificationInsert, EntryReminderInsert,
    NotificationPreferencesInput, NotificationRow, NotificationsRepository,
};

impl From<NotificationRow> for NotificationRecord {
    fn from(r: NotificationRow) -> Self {
        Self {
            id: r.id,
            user_id: r.user_id,
            notification_type: r.notification_type,
            title: r.title,
            body: r.body,
            reference_type: r.reference_type,
            reference_id: r.reference_id,
            channel: r.channel,
            email_status: r.email_status,
            is_read: r.is_read,
            read_at: r.read_at,
            created_at: r.created_at,
        }
    }
}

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

    fn repo(&self) -> NotificationsRepository {
        NotificationsRepository::new(self.pool.clone())
    }

    pub async fn list_notifications(
        &self,
        user_id: Uuid,
        unread_only: bool,
    ) -> Result<Vec<NotificationRecord>, NotificationError> {
        let rows = if unread_only {
            self.repo().list_unread(user_id).await?
        } else {
            self.repo().list_recent(user_id).await?
        };

        Ok(rows.into_iter().map(NotificationRecord::from).collect())
    }

    pub async fn mark_as_read(
        &self,
        user_id: Uuid,
        notification_id: Uuid,
    ) -> Result<(), NotificationError> {
        let affected = self.repo().mark_read(notification_id, user_id).await?;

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

        self.repo()
            .upsert_preferences(
                user_id,
                &NotificationPreferencesInput {
                    daily_reminder_enabled: prefs.daily_reminder_enabled,
                    draft_reminder_enabled: prefs.draft_reminder_enabled,
                    comment_mention_enabled: prefs.comment_mention_enabled,
                    email_enabled: prefs.email_enabled,
                    work_start_hour: prefs.work_start_hour,
                    work_end_hour: prefs.work_end_hour,
                    timezone: &prefs.timezone,
                },
            )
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

        let cal = self.repo().work_calendar_day(target_date).await?;
        let is_weekend = matches!(target_date.weekday(), Weekday::Sat | Weekday::Sun);
        let (is_holiday, is_unscheduled) = match cal {
            Some(day) => (day.is_holiday, !day.is_workday),
            None => (false, is_weekend),
        };

        let users = self.repo().reminder_candidates(target_date).await?;

        for row in users {
            let user_id: Uuid = row.id;
            let diary_status = row.diary_status.as_deref().and_then(DiaryStatus::from_db);
            let is_on_leave = row.is_on_leave;
            let daily_reminder_enabled = row.daily_reminder_enabled;
            let email_enabled = row.email_enabled;
            let work_start_hour: i16 = row.work_start_hour;
            let work_end_hour: i16 = row.work_end_hour;
            let tz_name: String = row.timezone;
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
            let title = format!("Pengingat Diary {target_date}");
            let body = format!(
                "Jangan lupa lengkapi dan publikasikan Daylog Anda untuk tanggal {target_date}."
            );
            let inserted = self
                .repo()
                .insert_daily_reminder(&DailyReminderInsert {
                    user_id,
                    title: &title,
                    body: &body,
                    email_status,
                    dedupe_key: &dedupe_key,
                })
                .await?;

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
        let rows = self.repo().draft_reminder_targets(target_date).await?;

        let mut queued = 0usize;
        for row in rows {
            let entry_id: Uuid = row.entry_id;
            let user_id: Uuid = row.user_id;
            let email_enabled = row.email_enabled;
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
            let affected = self
                .repo()
                .insert_entry_reminder(&EntryReminderInsert {
                    user_id,
                    notification_type,
                    title: &title,
                    body: &body,
                    diary_entry_id: entry_id,
                    email_status,
                    dedupe_key: &dedupe_key,
                })
                .await?;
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

        let prefs = self
            .repo()
            .comment_mention_preferences(recipient_id)
            .await?;

        let (enabled, email_enabled) = match prefs {
            Some(p) => (p.comment_mention_enabled, p.email_enabled),
            None => (true, true),
        };
        if !enabled {
            return Ok(None);
        }

        let email_status = if email_enabled { "pending" } else { "skipped" };
        let id: Uuid = self
            .repo()
            .insert_entry_notification(&EntryNotificationInsert {
                user_id: recipient_id,
                notification_type,
                title,
                body,
                diary_entry_id,
                email_status,
            })
            .await?;

        Ok(Some(id))
    }

    pub async fn notify_admins_integration_failure(
        &self,
        source_name: &str,
        error_summary: &str,
    ) -> Result<usize, NotificationError> {
        let repo = self.repo();
        let admin_ids: Vec<Uuid> = repo.active_admin_ids().await?;

        let mut count = 0usize;
        for admin_id in admin_ids {
            repo.insert_integration_failure(
                admin_id,
                &format!("Alert Integrasi Gagal: {source_name}"),
                error_summary,
            )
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

        let repo = self.repo();
        let rows = repo.pending_emails(limit).await?;

        let mut sent_count = 0usize;
        let mut failed_count = 0usize;

        for row in rows {
            let id: Uuid = row.id;
            let email = OutboundEmail {
                to: row.email,
                subject: row.title,
                body: row.body,
            };

            match sender.send(email).await {
                Ok(()) => {
                    repo.mark_email_sent(id).await?;
                    sent_count += 1;
                }
                Err(err) => {
                    repo.mark_email_failed(id, &err.to_string()).await?;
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
