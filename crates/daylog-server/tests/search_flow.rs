use chrono::NaiveDate;
use daylog_db::{CreateUser, UserRepository};
use daylog_server::diary::DiaryService;
use daylog_server::search::{build_history_date_window, SearchError, SearchQuery, SearchService};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

async fn create_org_unit(pool: &PgPool, ext_id: &str, name: &str, unit_type: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO organizational_units (external_id, name, type) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(ext_id)
    .bind(name)
    .bind(unit_type)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn assign_role(
    pool: &PgPool,
    user_id: Uuid,
    role_code: &str,
    scope_type: &str,
    scope_target_id: Option<Uuid>,
) {
    sqlx::query(
        r#"
        INSERT INTO user_roles (user_id, role_code, scope_type, scope_target_id, is_active)
        VALUES ($1, $2, $3, $4, TRUE)
        "#,
    )
    .bind(user_id)
    .bind(role_code)
    .bind(scope_type)
    .bind(scope_target_id)
    .execute(pool)
    .await
    .unwrap();
}

#[test]
fn weekly_history_window_always_returns_7_consecutive_dates() {
    let end = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
    let window = build_history_date_window(end, 7);
    assert_eq!(window.len(), 7);
    assert_eq!(window[0], NaiveDate::from_ymd_opt(2026, 12, 12).unwrap());
    assert_eq!(window[6], end);
}

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn search_guarantees_zero_rbac_leakage_and_weekly_history_includes_empty_days(pool: PgPool) {
    let users = UserRepository::new(&pool);
    let diary_svc = DiaryService::new(&pool);
    let search_svc = SearchService::new(&pool);

    let branch_jkt = create_org_unit(&pool, "BR-JKT", "Jakarta", "branch").await;
    let branch_sby = create_org_unit(&pool, "BR-SBY", "Surabaya", "branch").await;

    let jkt_viewer = users
        .create(CreateUser {
            nik: "VWR-JKT".to_string(),
            email: "viewer.jkt@daylog.co.id".to_string(),
            full_name: "Jakarta Viewer".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_jkt),
            primary_dept_id: None,
        })
        .await
        .unwrap();
    assign_role(&pool, jkt_viewer.id, "viewer", "branch", Some(branch_jkt)).await;

    let sby_emp = users
        .create(CreateUser {
            nik: "EMP-SBY".to_string(),
            email: "sby@daylog.co.id".to_string(),
            full_name: "Surabaya Employee".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_sby),
            primary_dept_id: None,
        })
        .await
        .unwrap();

    let jkt_emp = users
        .create(CreateUser {
            nik: "EMP-JKT".to_string(),
            email: "jkt@daylog.co.id".to_string(),
            full_name: "Jakarta Employee".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_jkt),
            primary_dept_id: None,
        })
        .await
        .unwrap();

    let admin = users
        .create(CreateUser {
            nik: "ADM-SRCH".to_string(),
            email: "admin@daylog.co.id".to_string(),
            full_name: "Admin".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_jkt),
            primary_dept_id: None,
        })
        .await
        .unwrap();
    assign_role(&pool, admin.id, "admin", "global", None).await;

    let day = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();

    // Publish confidential keyword in Surabaya branch
    let d_sby = diary_svc
        .create_draft(
            sby_emp.id,
            day,
            "<p>Top secret project zephyr migration</p>",
            json!({}),
        )
        .await
        .unwrap();
    diary_svc
        .publish(sby_emp.id, d_sby.id, d_sby.version)
        .await
        .unwrap();

    // Publish non-matching diary in Jakarta branch
    let d_jkt = diary_svc
        .create_draft(
            jkt_emp.id,
            day,
            "<p>Routine maintenance work</p>",
            json!({}),
        )
        .await
        .unwrap();
    diary_svc
        .publish(jkt_emp.id, d_jkt.id, d_jkt.version)
        .await
        .unwrap();

    // Jakarta viewer searching for "zephyr" must get ZERO rows, NO snippet, total_count == 0
    let leaked = search_svc
        .search(
            jkt_viewer.id,
            SearchQuery {
                keyword: Some("zephyr".to_string()),
                ..Default::default()
            },
        )
        .await
        .expect("search executes");
    assert_eq!(leaked.total_count, 0);
    assert!(leaked.hits.is_empty());

    // Administrator without viewer scope is denied (403)
    let err_adm = search_svc
        .search(
            admin.id,
            SearchQuery {
                keyword: Some("zephyr".to_string()),
                ..Default::default()
            },
        )
        .await
        .expect_err("admin without viewer scope must be denied");
    assert!(matches!(err_adm, SearchError::AccessDenied(_)));

    // Weekly history returns all 7 days including empty days + leave/holiday status
    let history = search_svc
        .get_history(jkt_viewer.id, jkt_emp.id, day, Some(7))
        .await
        .expect("get weekly history");
    assert_eq!(history.days.len(), 7);
    assert_eq!(history.days[6].date, day);
    assert_eq!(history.days[6].status, "filled");
}
