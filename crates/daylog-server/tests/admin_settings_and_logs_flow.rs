use chrono::NaiveDate;
use daylog_server::admin::{
    AdminError, AdminService, InstallationSettingsDto, UpdateCalendarDayRequest,
};
use serde_json::json;
use sqlx::PgPool;
mod common;

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn non_admin_rejected_settings_audited_and_admin_cannot_read_diary_content(pool: PgPool) {
    let admin = common::seed_user(&pool, "NIK-901", "Admin User", "admin@example.com").await;
    let member = common::seed_user(&pool, "NIK-902", "Regular Member", "member@example.com").await;

    common::seed_role(&pool, admin, "admin", "global", None).await;
    common::seed_role(&pool, member, "member", "self", None).await;

    let diary_id = common::seed_diary_entry(
        &pool,
        member,
        NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
        "published",
        "<p>Private content</p>",
    )
    .await;

    let service = AdminService::new(pool.clone());

    let new_settings = InstallationSettingsDto {
        organization_name: "PT Daylog Test".to_string(),
        default_timezone: "Asia/Jakarta".to_string(),
        identity_mode: "nusawork".to_string(),
        google_sso_enabled: true,
        google_allowed_domains: vec!["example.com".to_string()],
        local_auth_enabled: true,
        edit_lock_hours_after_day_end: 24,
        work_days: vec![1, 2, 3, 4, 5],
        diary_retention_days: 1825,
        audit_log_retention_days: 1095,
        ai_daily_quota_per_user: 30,
        settings_json: json!({ "backdate_policy": "allow_h1_only" }),
    };

    // 1. Non-admin rejected with 403 Forbidden
    let err = service
        .update_settings(member, new_settings.clone())
        .await
        .unwrap_err();
    assert!(matches!(err, AdminError::Forbidden(_)));

    // 2. Admin updates settings -> creates audit_logs entry
    service.update_settings(admin, new_settings).await.unwrap();
    service
        .upsert_calendar_day(
            admin,
            UpdateCalendarDayRequest {
                calendar_date: NaiveDate::from_ymd_opt(2026, 12, 25).unwrap(),
                is_holiday: true,
                is_workday: false,
                label: Some("Natal".to_string()),
            },
        )
        .await
        .unwrap();

    let audit_count: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM audit_logs WHERE actor_user_id = $1 AND category = 'admin'"#,
    )
    .bind(admin)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audit_count, 2);

    // 3. Admin without separate global viewer scope CANNOT read diary content (RBAC Scenario 7)
    let read_err = service
        .read_diary_content_for_admin(admin, diary_id)
        .await
        .unwrap_err();
    assert!(matches!(read_err, AdminError::Forbidden(_)));

    // 4. All 6 log monitoring categories respond cleanly
    let _ = service.list_diary_version_logs(admin, 10).await.unwrap();
    let _ = service.list_user_activity_logs(admin, 10).await.unwrap();
    let _ = service.list_security_logs(admin, 10).await.unwrap();
    let _ = service.list_integration_logs(admin, 10).await.unwrap();
    let _ = service.list_mcp_logs(admin, 10).await.unwrap();
    let _ = service.list_ai_usage_logs(admin, 10).await.unwrap();
}

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn admin_lists_and_toggles_integration_sources(pool: PgPool) {
    let admin = common::seed_user(&pool, "NIK-911", "Admin User", "admin2@example.com").await;
    common::seed_role(&pool, admin, "admin", "global", None).await;

    let source_id: uuid::Uuid = sqlx::query_scalar!(
        "INSERT INTO integration_sources (slug, name, auth_type) VALUES ('crm', 'CRM', 'webhook_hmac') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    let service = AdminService::new(pool.clone());

    let sources = service.list_integrations(admin).await.unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].id, source_id);
    assert_eq!(sources[0].name, "CRM");
    assert_eq!(sources[0].source_type, "webhook_hmac");
    assert!(sources[0].is_active);

    service
        .toggle_integration(admin, source_id, false)
        .await
        .unwrap();
    let sources = service.list_integrations(admin).await.unwrap();
    assert!(!sources[0].is_active);

    let err = service
        .toggle_integration(admin, uuid::Uuid::new_v4(), true)
        .await
        .unwrap_err();
    assert!(matches!(err, AdminError::NotFound(_)));
}
