use chrono::NaiveDate;
use daylog_db::{
    audit::{AuditRepository, SQL_INSERT_AUDIT_LOG},
    diary::{DiaryRepository, SQL_DIARY_03, SQL_DIARY_04},
    mcp::SQL_INSERT_MCP_AUDIT_LOG,
};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

#[test]
fn all_domain_repository_modules_export_sql_definitions() {
    let defs = [
        SQL_INSERT_AUDIT_LOG,
        SQL_DIARY_03,
        SQL_DIARY_04,
        SQL_INSERT_MCP_AUDIT_LOG,
    ];
    for sql in defs {
        assert!(!sql.trim().is_empty());
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn diary_repository_optimistic_locking_and_audit_append(pool: PgPool) {
    let user_id: Uuid = sqlx::query_scalar!(
        "INSERT INTO users (nik, email, full_name) VALUES ('REPO-001', 'repo@daylog.test', 'Repo Tester') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    let diary_repo = DiaryRepository::new(pool.clone());
    let date = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
    let entry = diary_repo
        .create_draft(user_id, date, "<p>v1</p>", json!({}))
        .await
        .unwrap();

    // Updating with stale version (99) must affect 0 rows
    let stale = diary_repo
        .update_entry_content("<p>stale</p>", json!({}), entry.id, user_id, 99_i32)
        .await
        .unwrap();
    assert!(stale.is_none());

    // Updating with matching version (1) succeeds
    let updated = diary_repo
        .update_entry_content("<p>v2</p>", json!({}), entry.id, user_id, 1_i32)
        .await
        .unwrap();
    assert!(updated.is_some());

    // AuditRepository appends immutable log entry
    let audit_repo = AuditRepository::new(pool);
    let log_id = audit_repo
        .append(
            Some(user_id),
            "diary",
            "entry.updated",
            "diary_entry",
            Some(entry.id),
            json!({ "version": 2 }),
        )
        .await
        .unwrap();
    assert_ne!(log_id, Uuid::nil());
}
