use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use chrono::{NaiveDate, TimeZone, Utc};
use daylog_server::dashboard::DashboardService;
use daylog_server::notifications::{
    EmailSender, NotificationError, NotificationService, OutboundEmail,
};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Default, Clone)]
struct RecordingEmailSender {
    sent: Arc<Mutex<Vec<OutboundEmail>>>,
}

impl EmailSender for RecordingEmailSender {
    fn send(
        &self,
        email: OutboundEmail,
    ) -> Pin<Box<dyn Future<Output = Result<(), NotificationError>> + Send + '_>> {
        let sent = self.sent.clone();
        Box::pin(async move {
            sent.lock().expect("lock").push(email);
            Ok(())
        })
    }
}

async fn insert_user(pool: &PgPool, nik: &str, name: &str, email: &str) -> Uuid {
    sqlx::query_scalar::<_, Uuid>(
        r#"
        INSERT INTO users (employee_code, full_name, email, is_active)
        VALUES ($1, $2, $3, TRUE)
        RETURNING id
        "#,
    )
    .bind(nik)
    .bind(name)
    .bind(email)
    .fetch_one(pool)
    .await
    .expect("insert user")
}

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn daily_reminder_skips_employees_on_leave_or_already_published(pool: PgPool) {
    let target_date = NaiveDate::from_ymd_opt(2026, 12, 16).expect("valid date"); // Wednesday
                                                                                  // 09:00 UTC = 16:00 Asia/Jakarta (inside 08:00..17:00 working hours)
    let now_utc = Utc.with_ymd_and_hms(2026, 12, 16, 9, 0, 0).unwrap();

    sqlx::query(
        r#"
        INSERT INTO work_calendars (calendar_date, is_holiday, is_workday, label)
        VALUES ($1, FALSE, TRUE, 'Regular Workday')
        ON CONFLICT (calendar_date) DO UPDATE SET is_holiday = FALSE, is_workday = TRUE
        "#,
    )
    .bind(target_date)
    .execute(&pool)
    .await
    .unwrap();

    let u_missing = insert_user(&pool, "NIK-101", "Alice Missing", "alice@example.com").await;
    let u_published = insert_user(&pool, "NIK-102", "Bob Published", "bob@example.com").await;
    let u_leave = insert_user(&pool, "NIK-103", "Carol Leave", "carol@example.com").await;
    let u_draft = insert_user(&pool, "NIK-104", "Dave Draft", "dave@example.com").await;

    // Bob already published
    sqlx::query(
        r#"
        INSERT INTO diary_entries (user_id, entry_date, content_html, status, version, published_at)
        VALUES ($1, $2, '<p>Done</p>', 'published', 1, NOW())
        "#,
    )
    .bind(u_published)
    .bind(target_date)
    .execute(&pool)
    .await
    .unwrap();

    // Dave has a draft
    sqlx::query(
        r#"
        INSERT INTO diary_entries (user_id, entry_date, content_html, status, version)
        VALUES ($1, $2, '<p>WIP</p>', 'draft', 1)
        "#,
    )
    .bind(u_draft)
    .bind(target_date)
    .execute(&pool)
    .await
    .unwrap();

    // Carol is on approved leave
    sqlx::query(
        r#"
        INSERT INTO leave_records (user_id, leave_date, leave_type, status)
        VALUES ($1, $2, 'annual', 'approved')
        "#,
    )
    .bind(u_leave)
    .bind(target_date)
    .execute(&pool)
    .await
    .unwrap();

    let sender = RecordingEmailSender::default();
    let notif_service = NotificationService::new(pool.clone(), Some(Arc::new(sender.clone())));

    let report = notif_service
        .queue_daily_reminders(target_date, now_utc, false)
        .await
        .unwrap();

    assert_eq!(report.queued_count, 2); // Alice (missing) + Dave (draft)
    assert_eq!(report.skipped_already_submitted, 1); // Bob
    assert_eq!(report.skipped_excused_day, 1); // Carol

    let missing_notifs = notif_service
        .list_notifications(u_missing, true)
        .await
        .unwrap();
    let draft_notifs = notif_service
        .list_notifications(u_draft, true)
        .await
        .unwrap();
    let published_notifs = notif_service
        .list_notifications(u_published, false)
        .await
        .unwrap();
    let leave_notifs = notif_service
        .list_notifications(u_leave, false)
        .await
        .unwrap();

    assert_eq!(missing_notifs.len(), 1);
    assert_eq!(draft_notifs.len(), 1);
    assert!(published_notifs.is_empty());
    assert!(leave_notifs.is_empty());

    // Running twice must not duplicate reminders (dedupe_key)
    let report_second = notif_service
        .queue_daily_reminders(target_date, now_utc, false)
        .await
        .unwrap();
    assert_eq!(report_second.queued_count, 0);
    assert_eq!(report_second.skipped_duplicate, 2);

    // Process pending emails via mock sender
    let dispatch = notif_service.process_pending_emails(10).await.unwrap();
    assert_eq!(dispatch.sent_count, 2);
    assert_eq!(dispatch.failed_count, 0);
    assert_eq!(sender.sent.lock().unwrap().len(), 2);

    // Verify member dashboard reflects fair compliance (Carol on leave has None rate / 0 required)
    let dashboard = DashboardService::new(pool);
    let bob_dash = dashboard
        .member_dashboard(u_published, target_date, target_date)
        .await
        .unwrap();
    assert_eq!(bob_dash.compliance.required_workdays, 1);
    assert_eq!(bob_dash.compliance.compliant_days, 1);
    assert_eq!(bob_dash.compliance.compliance_rate_percent, Some(100.0));

    let carol_dash = dashboard
        .member_dashboard(u_leave, target_date, target_date)
        .await
        .unwrap();
    assert_eq!(carol_dash.compliance.required_workdays, 0);
    assert_eq!(carol_dash.compliance.on_leave_days, 1);
    assert_eq!(carol_dash.compliance.compliance_rate_percent, None);
}
