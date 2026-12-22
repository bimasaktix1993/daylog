use chrono::NaiveDate;
use daylog_db::{
    ai::SQL_AI_GATEWAY_01,
    audit::{AuditRepository, SQL_INSERT_AUDIT_LOG},
    collaboration::SQL_COLLABORATION_01,
    comparator::SQL_COMPARATOR_01,
    diary::{SQL_DIARY_03, SQL_DIARY_04},
    integrations::SQL_INTEGRATIONS_API_10,
    mcp::SQL_INSERT_MCP_AUDIT_LOG,
    notifications::SQL_NOTIFICATIONS_01,
    org::SQL_ADMIN_01,
    search::SQL_SEARCH_01,
    users::SQL_AUTH_01,
};
use serde_json::json;
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[test]
fn all_domain_repository_modules_export_sql_definitions() {
    let defs = [
        SQL_AI_GATEWAY_01,
        SQL_INSERT_AUDIT_LOG,
        SQL_COLLABORATION_01,
        SQL_COMPARATOR_01,
        SQL_DIARY_03,
        SQL_DIARY_04,
        SQL_INTEGRATIONS_API_10,
        SQL_INSERT_MCP_AUDIT_LOG,
        SQL_NOTIFICATIONS_01,
        SQL_ADMIN_01,
        SQL_SEARCH_01,
        SQL_AUTH_01,
    ];
    for sql in defs {
        assert!(!sql.trim().is_empty());
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn diary_repository_optimistic_locking_and_audit_append(pool: PgPool) {
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (nik, email, full_name) VALUES ('REPO-001', 'repo@daylog.test', 'Repo Tester') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    let date = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
    let entry_row = daylog_db::diary::query(SQL_DIARY_03)
        .bind(user_id)
        .bind(date)
        .bind("<p>v1</p>")
        .bind(json!({}))
        .fetch_one(&pool)
        .await
        .unwrap();
    let entry_id: Uuid = entry_row.get("id");

    // Updating with stale version (99) must affect 0 rows
    let stale = daylog_db::diary::query(SQL_DIARY_04)
        .bind("<p>stale</p>")
        .bind(json!({}))
        .bind(entry_id)
        .bind(user_id)
        .bind(99_i32)
        .fetch_optional(&pool)
        .await
        .unwrap();
    assert!(stale.is_none());

    // Updating with matching version (1) succeeds
    let updated = daylog_db::diary::query(SQL_DIARY_04)
        .bind("<p>v2</p>")
        .bind(json!({}))
        .bind(entry_id)
        .bind(user_id)
        .bind(1_i32)
        .fetch_optional(&pool)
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
            Some(entry_id),
            json!({ "version": 2 }),
        )
        .await
        .unwrap();
    assert_ne!(log_id, Uuid::nil());
}
