use chrono::NaiveDate;
use daylog_db::notifications::{
    DailyReminderInsert, EntryNotificationInsert, EntryReminderInsert,
    NotificationPreferencesInput, NotificationsRepository,
};
use sqlx::PgPool;
use uuid::Uuid;

async fn insert_user(pool: &PgPool, nik: &str, name: &str) -> Uuid {
    sqlx::query_scalar!(
        "INSERT INTO users (nik, email, full_name) VALUES ($1, $2, $3) RETURNING id",
        nik,
        format!("{nik}@daylog.test"),
        name,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn insert_diary(pool: &PgPool, user_id: Uuid, date: NaiveDate, status: &str) -> Uuid {
    sqlx::query_scalar!(
        r#"
        INSERT INTO diary_entries (user_id, entry_date, content_html, status)
        VALUES ($1, $2, '<p>x</p>', $3)
        RETURNING id
        "#,
        user_id,
        date as _,
        status,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

fn d(day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, day).unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn notifications_repository_lists_and_marks_read(pool: PgPool) {
    let repo = NotificationsRepository::new(pool.clone());
    let alice = insert_user(&pool, "NTF-001", "Alice").await;
    let bob = insert_user(&pool, "NTF-002", "Bob").await;
    let entry_id = insert_diary(&pool, alice, d(1), "published").await;

    assert!(repo.list_unread(alice).await.unwrap().is_empty());
    assert!(repo.list_recent(alice).await.unwrap().is_empty());

    let first = repo
        .insert_entry_notification(&EntryNotificationInsert {
            user_id: alice,
            notification_type: "comment",
            title: "Komentar baru",
            body: "Bob berkomentar",
            diary_entry_id: entry_id,
            email_status: "pending",
        })
        .await
        .unwrap();
    let second = repo
        .insert_entry_notification(&EntryNotificationInsert {
            user_id: alice,
            notification_type: "mention",
            title: "Mention",
            body: "Bob menyebut Anda",
            diary_entry_id: entry_id,
            email_status: "skipped",
        })
        .await
        .unwrap();
    assert_ne!(first, second);

    let unread = repo.list_unread(alice).await.unwrap();
    assert_eq!(unread.len(), 2);
    let comment = unread.iter().find(|n| n.id == first).unwrap();
    assert_eq!(comment.user_id, alice);
    assert_eq!(comment.notification_type, "comment");
    assert_eq!(comment.title, "Komentar baru");
    assert_eq!(comment.body, "Bob berkomentar");
    assert_eq!(comment.reference_type.as_deref(), Some("diary_entry"));
    assert_eq!(comment.reference_id, Some(entry_id));
    assert_eq!(comment.channel, "in_app");
    assert_eq!(comment.email_status, "pending");
    assert!(!comment.is_read);
    assert!(comment.read_at.is_none());

    // Only the owner can mark a notification as read.
    assert_eq!(repo.mark_read(first, bob).await.unwrap(), 0);
    assert_eq!(repo.mark_read(first, alice).await.unwrap(), 1);

    let unread = repo.list_unread(alice).await.unwrap();
    assert_eq!(
        unread.iter().map(|n| n.id).collect::<Vec<_>>(),
        vec![second]
    );
    let all = repo.list_recent(alice).await.unwrap();
    assert_eq!(all.len(), 2);
    let read = all.iter().find(|n| n.id == first).unwrap();
    assert!(read.is_read);
    let read_at = read.read_at.expect("read_at set");
    assert!(read_at >= read.created_at);

    // Re-marking keeps the original read_at.
    assert_eq!(repo.mark_read(first, alice).await.unwrap(), 1);
    let again = repo.list_recent(alice).await.unwrap();
    let again = again.iter().find(|n| n.id == first).unwrap();
    assert_eq!(again.read_at, Some(read_at));
    assert!(repo.list_recent(bob).await.unwrap().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn notifications_repository_upserts_preferences(pool: PgPool) {
    let repo = NotificationsRepository::new(pool.clone());
    let alice = insert_user(&pool, "NTF-010", "Alice").await;

    assert!(repo
        .comment_mention_preferences(alice)
        .await
        .unwrap()
        .is_none());

    let mut prefs = NotificationPreferencesInput {
        daily_reminder_enabled: true,
        draft_reminder_enabled: false,
        comment_mention_enabled: false,
        email_enabled: true,
        work_start_hour: 9,
        work_end_hour: 18,
        timezone: "Asia/Makassar",
    };
    assert_eq!(repo.upsert_preferences(alice, &prefs).await.unwrap(), 1);
    let cm = repo
        .comment_mention_preferences(alice)
        .await
        .unwrap()
        .unwrap();
    assert!(!cm.comment_mention_enabled);
    assert!(cm.email_enabled);

    prefs.comment_mention_enabled = true;
    prefs.email_enabled = false;
    prefs.daily_reminder_enabled = false;
    assert_eq!(repo.upsert_preferences(alice, &prefs).await.unwrap(), 1);
    let cm = repo
        .comment_mention_preferences(alice)
        .await
        .unwrap()
        .unwrap();
    assert!(cm.comment_mention_enabled);
    assert!(!cm.email_enabled);

    let candidates = repo.reminder_candidates(d(5)).await.unwrap();
    let c = candidates.iter().find(|c| c.id == alice).unwrap();
    assert!(!c.daily_reminder_enabled);
    assert!(!c.email_enabled);
    assert_eq!(c.work_start_hour, 9);
    assert_eq!(c.work_end_hour, 18);
    assert_eq!(c.timezone, "Asia/Makassar");
}

#[sqlx::test(migrations = "./migrations")]
async fn notifications_repository_queues_reminders(pool: PgPool) {
    let repo = NotificationsRepository::new(pool.clone());
    let alice = insert_user(&pool, "NTF-020", "Alice").await;
    let bob = insert_user(&pool, "NTF-021", "Bob").await;
    let carol = insert_user(&pool, "NTF-022", "Carol").await;
    sqlx::query!("UPDATE users SET status = 'inactive' WHERE id = $1", carol)
        .execute(&pool)
        .await
        .unwrap();

    assert!(repo.work_calendar_day(d(25)).await.unwrap().is_none());
    sqlx::query!(
        "INSERT INTO work_calendars (calendar_date, is_holiday, is_workday) VALUES ($1, TRUE, FALSE)",
        d(25) as _,
    )
    .execute(&pool)
    .await
    .unwrap();
    let day = repo.work_calendar_day(d(25)).await.unwrap().unwrap();
    assert!(day.is_holiday);
    assert!(!day.is_workday);

    let alice_entry = insert_diary(&pool, alice, d(7), "draft").await;
    insert_diary(&pool, carol, d(7), "draft").await;
    sqlx::query!(
        "INSERT INTO leave_records (user_id, leave_date, leave_type) VALUES ($1, $2, 'annual')",
        bob,
        d(7) as _,
    )
    .execute(&pool)
    .await
    .unwrap();

    let candidates = repo.reminder_candidates(d(7)).await.unwrap();
    assert_eq!(candidates.len(), 2, "inactive users are excluded");
    let a = candidates.iter().find(|c| c.id == alice).unwrap();
    assert_eq!(a.diary_status.as_deref(), Some("draft"));
    assert!(!a.is_on_leave);
    assert!(a.daily_reminder_enabled);
    assert!(a.email_enabled);
    assert_eq!(a.work_start_hour, 8);
    assert_eq!(a.work_end_hour, 17);
    assert_eq!(a.timezone, "Asia/Jakarta");
    let b = candidates.iter().find(|c| c.id == bob).unwrap();
    assert_eq!(b.diary_status, None);
    assert!(b.is_on_leave);

    let reminder = DailyReminderInsert {
        user_id: bob,
        title: "Pengingat",
        body: "Isi diary",
        email_status: "pending",
        dedupe_key: "daily_reminder:bob:2026-12-07",
    };
    assert_eq!(repo.insert_daily_reminder(&reminder).await.unwrap(), 1);
    assert_eq!(repo.insert_daily_reminder(&reminder).await.unwrap(), 0);
    let bob_list = repo.list_recent(bob).await.unwrap();
    assert_eq!(bob_list.len(), 1);
    assert_eq!(bob_list[0].notification_type, "daily_reminder");
    assert_eq!(bob_list[0].reference_id, None);

    let targets = repo.draft_reminder_targets(d(7)).await.unwrap();
    assert_eq!(targets.len(), 1, "only active users' drafts");
    assert_eq!(targets[0].entry_id, alice_entry);
    assert_eq!(targets[0].user_id, alice);
    assert!(targets[0].email_enabled);

    let entry_reminder = EntryReminderInsert {
        user_id: alice,
        notification_type: "lock_deadline_h1",
        title: "Batas H+1",
        body: "Segera publikasikan",
        diary_entry_id: alice_entry,
        email_status: "skipped",
        dedupe_key: "lock_deadline_h1:alice:2026-12-07",
    };
    assert_eq!(
        repo.insert_entry_reminder(&entry_reminder).await.unwrap(),
        1
    );
    assert_eq!(
        repo.insert_entry_reminder(&entry_reminder).await.unwrap(),
        0
    );
    let alice_list = repo.list_recent(alice).await.unwrap();
    assert_eq!(alice_list.len(), 1);
    assert_eq!(alice_list[0].reference_id, Some(alice_entry));
    assert_eq!(alice_list[0].email_status, "skipped");

    sqlx::query!(
        "INSERT INTO notification_preferences (user_id, draft_reminder_enabled, email_enabled) VALUES ($1, FALSE, FALSE)",
        alice,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(repo.draft_reminder_targets(d(7)).await.unwrap().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn notifications_repository_dispatches_admin_alert_emails(pool: PgPool) {
    let repo = NotificationsRepository::new(pool.clone());
    let admin = insert_user(&pool, "NTF-030", "Admin").await;
    let revoked = insert_user(&pool, "NTF-031", "Revoked").await;
    insert_user(&pool, "NTF-032", "Member").await;
    sqlx::query!(
        "INSERT INTO user_roles (user_id, role_code, scope_type) VALUES ($1, 'admin', 'global')",
        admin,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO user_roles (user_id, role_code, scope_type, revoked_at) VALUES ($1, 'admin', 'global', NOW())",
        revoked,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(repo.active_admin_ids().await.unwrap(), vec![admin]);
    assert!(repo.pending_emails(10).await.unwrap().is_empty());

    assert_eq!(
        repo.insert_integration_failure(admin, "Alert Integrasi Gagal: jira", "timeout")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        repo.insert_integration_failure(admin, "Alert Integrasi Gagal: git", "401")
            .await
            .unwrap(),
        1
    );

    let pending = repo.pending_emails(10).await.unwrap();
    assert_eq!(pending.len(), 2);
    assert_eq!(pending[0].title, "Alert Integrasi Gagal: jira");
    assert_eq!(pending[0].body, "timeout");
    assert_eq!(pending[0].email, "NTF-030@daylog.test");
    assert_eq!(repo.pending_emails(1).await.unwrap().len(), 1);

    assert_eq!(repo.mark_email_sent(pending[0].id).await.unwrap(), 1);
    assert_eq!(
        repo.mark_email_failed(pending[1].id, "smtp down")
            .await
            .unwrap(),
        1
    );
    assert!(repo.pending_emails(10).await.unwrap().is_empty());

    let statuses = sqlx::query!(
        r#"SELECT id, email_status, error_message, sent_at IS NOT NULL AS "sent!" FROM notifications WHERE user_id = $1"#,
        admin,
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let sent = statuses.iter().find(|r| r.id == pending[0].id).unwrap();
    assert_eq!(sent.email_status, "sent");
    assert!(sent.sent);
    assert_eq!(sent.error_message, None);
    let failed = statuses.iter().find(|r| r.id == pending[1].id).unwrap();
    assert_eq!(failed.email_status, "failed");
    assert_eq!(failed.error_message.as_deref(), Some("smtp down"));
    assert!(!failed.sent);
}
