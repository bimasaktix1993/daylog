use apalis::prelude::Storage;
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use chrono::{NaiveDate, TimeZone, Utc};
use daylog_db::{CreateUser, UserRepository};
use daylog_server::diary::{
    diary_router, init_apalis_autolock_storage, sanitize_diary_html, AutoLockDiaryJob, DiaryError,
    DiaryService,
};
use serde_json::json;
use sqlx::PgPool;
use tower::ServiceExt;

#[test]
fn ammonia_sanitizer_blocks_xss_payloads_and_preserves_safe_formatting() {
    let dirty = r#"
        <p>Selesai <strong>implementasi</strong> fitur.</p>
        <script>alert('xss')</script>
        <img src="x" onerror="alert(1)" />
        <a href="javascript:alert('steal')">Klik</a>
        <a href="https://github.com/wardix/daylog">PR Link</a>
    "#;

    let clean = sanitize_diary_html(dirty);
    assert!(clean.contains("<p>Selesai <strong>implementasi</strong> fitur.</p>"));
    assert!(clean.contains("https://github.com/wardix/daylog"));
    assert!(
        !clean.contains("<script>"),
        "script tag must be stripped: {clean}"
    );
    assert!(
        !clean.contains("onerror"),
        "onerror handler must be stripped: {clean}"
    );
    assert!(
        !clean.contains("javascript:"),
        "javascript: URI must be stripped: {clean}"
    );
}

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn diary_unique_user_date_draft_privacy_and_optimistic_409_conflict(pool: PgPool) {
    let users = UserRepository::new(&pool);
    let owner = users
        .create(CreateUser {
            nik: "D-001".to_string(),
            email: "owner@daylog.co.id".to_string(),
            full_name: "Owner User".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .unwrap();
    let manager = users
        .create(CreateUser {
            nik: "D-002".to_string(),
            email: "manager@daylog.co.id".to_string(),
            full_name: "Manager User".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .unwrap();

    let svc = DiaryService::new(&pool);
    let date = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();

    let draft = svc
        .create_draft(
            owner.id,
            date,
            "<p>Draft awal</p><script>bad()</script>",
            json!({"type": "doc"}),
        )
        .await
        .expect("create draft");
    assert_eq!(draft.status, "draft");
    assert_eq!(draft.version, 1);
    assert!(!draft.content_html.contains("<script>"));

    // BR-001: duplicate (user_id, entry_date) must fail
    let dup_err = svc
        .create_draft(owner.id, date, "<p>Second</p>", json!({}))
        .await
        .expect_err("duplicate (user_id, entry_date) must fail");
    assert!(matches!(dup_err, DiaryError::AlreadyExists));

    // BR-002: Draft must NEVER be returned to another user (including manager)
    let priv_err = svc
        .get_for_viewer(manager.id, draft.id)
        .await
        .expect_err("manager must not read owner draft");
    assert!(matches!(priv_err, DiaryError::DraftIsPrivate));
    assert_eq!(
        svc.get_for_viewer(owner.id, draft.id).await.unwrap().id,
        draft.id
    );

    // Edge Case #3: Two devices save against version 1 — first wins, second gets 409 Conflict
    let dev1 = svc
        .update_entry(
            owner.id,
            draft.id,
            1,
            "<p>Update dari perangkat 1</p>",
            json!({"device": 1}),
            None,
        )
        .await
        .expect("device 1 update succeeds");
    assert_eq!(dev1.version, 2);

    let dev2_err = svc
        .update_entry(
            owner.id,
            draft.id,
            1,
            "<p>Update stale dari perangkat 2</p>",
            json!({"device": 2}),
            None,
        )
        .await
        .expect_err("device 2 with stale version must fail with 409 Conflict");
    assert!(matches!(
        dev2_err,
        DiaryError::VersionConflict { current_version: 2 }
    ));

    // Verify HTTP endpoint also returns 409 Conflict on stale expected_version
    let app = diary_router(pool.clone());
    let resp = app
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/diaries/{}", draft.id))
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-user-id", owner.id.to_string())
                .body(Body::from(
                    json!({
                        "expected_version": 1,
                        "content_html": "<p>Stale HTTP</p>",
                        "content_json": {}
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);
}

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn publish_creates_versions_autolock_h_plus_1_and_admin_unlock_logs_audit(pool: PgPool) {
    let users = UserRepository::new(&pool);
    let owner = users
        .create(CreateUser {
            nik: "D-101".to_string(),
            email: "emp101@daylog.co.id".to_string(),
            full_name: "Emp 101".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .unwrap();
    let admin = users
        .create(CreateUser {
            nik: "D-102".to_string(),
            email: "admin102@daylog.co.id".to_string(),
            full_name: "Admin 102".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .unwrap();

    let svc = DiaryService::new(&pool);
    let old_date = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
    let recent_date = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();

    // Create & publish old entry (Dec 15) and edit it post-publish
    let e_old = svc
        .create_draft(owner.id, old_date, "<p>Initial Dec 15</p>", json!({}))
        .await
        .unwrap();
    let e_old = svc.publish(owner.id, e_old.id, 1).await.unwrap();
    assert_eq!(e_old.status, "published");
    assert_eq!(e_old.version, 2);

    let e_old = svc
        .update_entry(
            owner.id,
            e_old.id,
            2,
            "<p>Edited Dec 15</p>",
            json!({}),
            Some("Tambah link PR"),
        )
        .await
        .unwrap();
    assert_eq!(e_old.version, 3);

    let versions = svc.list_versions(e_old.id).await.unwrap();
    assert_eq!(
        versions.len(),
        2,
        "publish + post-publish edit must create 2 immutable version snapshots"
    );

    // Create & publish recent entry (Dec 17)
    let e_recent = svc
        .create_draft(owner.id, recent_date, "<p>Dec 17</p>", json!({}))
        .await
        .unwrap();
    let e_recent = svc.publish(owner.id, e_recent.id, 1).await.unwrap();

    // At 2026-12-18 01:00 Asia/Jakarta (2026-12-17 18:00 UTC):
    // - Dec 15's H+1 window ended on Dec 16 23:59:59 WIB -> MUST LOCK
    // - Dec 17's H+1 window ends on Dec 18 23:59:59 WIB -> MUST STAY PUBLISHED
    let run_time = Utc.with_ymd_and_hms(2026, 12, 17, 18, 0, 0).unwrap();
    let locked_count = svc
        .auto_lock_expired_entries(run_time, "Asia/Jakarta")
        .await
        .expect("run auto-lock");
    assert_eq!(locked_count, 1);

    // Verify apalis job queue can enqueue AutoLockDiaryJob
    let mut apalis_storage = init_apalis_autolock_storage(&pool).await.unwrap();
    apalis_storage
        .push(AutoLockDiaryJob {
            run_at: run_time,
            organization_timezone: "Asia/Jakarta".to_string(),
        })
        .await
        .unwrap();

    let locked_old = svc.get_for_viewer(owner.id, e_old.id).await.unwrap();
    assert_eq!(locked_old.status, "locked");
    let still_open = svc.get_for_viewer(owner.id, e_recent.id).await.unwrap();
    assert_eq!(still_open.status, "published");

    // Owner cannot edit locked entry
    let err_locked = svc
        .update_entry(
            owner.id,
            e_old.id,
            locked_old.version,
            "<p>Try edit</p>",
            json!({}),
            None,
        )
        .await
        .expect_err("locked entry must reject edit");
    assert!(matches!(err_locked, DiaryError::EntryLocked));

    // Admin unlock without reason must fail
    let err_no_reason = svc
        .admin_unlock(admin.id, e_old.id, "   ")
        .await
        .expect_err("unlock without reason must fail");
    assert!(matches!(err_no_reason, DiaryError::UnlockReasonRequired));

    // Admin unlock with reason succeeds and writes to audit_logs
    let unlocked = svc
        .admin_unlock(admin.id, e_old.id, "Koreksi tanggal cuti sesuai tiket #99")
        .await
        .expect("admin unlock with reason succeeds");
    assert_eq!(unlocked.status, "published");
    assert!(unlocked.locked_at.is_none());

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE action = 'diary.unlocked' AND entity_id = $1 AND actor_user_id = $2",
    )
    .bind(e_old.id)
    .bind(admin.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        audit_count, 1,
        "admin unlock must be recorded in audit_logs"
    );
}
