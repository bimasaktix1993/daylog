use chrono::{NaiveDate, Utc};
use daylog_db::{CreateUser, UserRepository};
use daylog_server::comparator::{
    resolve_default_dates, shuffle_with_seed, CellStatus, ComparatorError, ComparatorQuery,
    ComparatorService, SortMode,
};
use daylog_server::diary::DiaryService;
use daylog_server::integrations_api::{
    ActivityPayload, BatchActivitiesRequest, EmployeeRef, IntegrationApiService,
};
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
fn fisher_yates_chacha8_seed_is_deterministic_and_varies_across_seeds() {
    let original: Vec<u32> = (1..=12).collect();

    let mut run_a = original.clone();
    shuffle_with_seed(&mut run_a, 42);

    let mut run_b = original.clone();
    shuffle_with_seed(&mut run_b, 42);

    assert_eq!(run_a, run_b, "identical seed must produce identical order");
    assert_ne!(run_a, original, "shuffle should permute the slice");

    let mut run_diff = original;
    shuffle_with_seed(&mut run_diff, 9999);
    assert_ne!(
        run_a, run_diff,
        "different seed should produce a different order"
    );
}

#[test]
fn monday_default_dates_pick_previous_friday_and_monday_skipping_holidays() {
    // 2026-12-21 is Monday; previous workday is Friday 2026-12-18
    let monday = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
    let friday = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
    let thursday = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();

    let dates = resolve_default_dates(monday, &[], false);
    assert_eq!(dates, vec![friday, monday]);

    // If Friday is a national holiday, previous workday becomes Thursday
    let dates_with_holiday = resolve_default_dates(monday, &[friday], false);
    assert_eq!(dates_with_holiday, vec![thursday, monday]);
}

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn comparator_matrix_computes_all_8_statuses_team_activity_rbac_and_exports(pool: PgPool) {
    let users = UserRepository::new(&pool);
    let diary_svc = DiaryService::new(&pool);
    let int_svc = IntegrationApiService::new(&pool);

    let branch_jkt = create_org_unit(&pool, "BR-JKT", "Jakarta", "branch").await;
    let branch_mdn = create_org_unit(&pool, "BR-MDN", "Medan", "branch").await;

    let manager = users
        .create(CreateUser {
            nik: "MGR-1000".to_string(),
            email: "mgr@daylog.co.id".to_string(),
            full_name: "Manager One".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_jkt),
            primary_dept_id: None,
        })
        .await
        .unwrap();
    assign_role(&pool, manager.id, "viewer", "global", None).await;

    let branch_viewer = users
        .create(CreateUser {
            nik: "VWR-1001".to_string(),
            email: "viewer.jkt@daylog.co.id".to_string(),
            full_name: "Jakarta Viewer".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_jkt),
            primary_dept_id: None,
        })
        .await
        .unwrap();
    assign_role(
        &pool,
        branch_viewer.id,
        "viewer",
        "branch",
        Some(branch_jkt),
    )
    .await;

    let admin = users
        .create(CreateUser {
            nik: "ADM-1002".to_string(),
            email: "admin@daylog.co.id".to_string(),
            full_name: "System Admin".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_jkt),
            primary_dept_id: None,
        })
        .await
        .unwrap();
    assign_role(&pool, admin.id, "admin", "global", None).await;

    let emp_filled = users
        .create(CreateUser {
            nik: "EMP-101".to_string(),
            email: "filled@daylog.co.id".to_string(),
            full_name: "Ayu Filled".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_jkt),
            primary_dept_id: None,
        })
        .await
        .unwrap();
    let emp_missing = users
        .create(CreateUser {
            nik: "EMP-102".to_string(),
            email: "missing@daylog.co.id".to_string(),
            full_name: "Budi Missing".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_jkt),
            primary_dept_id: None,
        })
        .await
        .unwrap();
    let emp_draft = users
        .create(CreateUser {
            nik: "EMP-103".to_string(),
            email: "draft@daylog.co.id".to_string(),
            full_name: "Citra Draft".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_jkt),
            primary_dept_id: None,
        })
        .await
        .unwrap();
    let emp_leave = users
        .create(CreateUser {
            nik: "EMP-104".to_string(),
            email: "leave@daylog.co.id".to_string(),
            full_name: "Dodi Leave".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_jkt),
            primary_dept_id: None,
        })
        .await
        .unwrap();
    let emp_int_only = users
        .create(CreateUser {
            nik: "EMP-105".to_string(),
            email: "intonly@daylog.co.id".to_string(),
            full_name: "Eka Integration".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_jkt),
            primary_dept_id: None,
        })
        .await
        .unwrap();
    let emp_medan = users
        .create(CreateUser {
            nik: "EMP-106".to_string(),
            email: "medan@daylog.co.id".to_string(),
            full_name: "Fajar Medan".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_mdn),
            primary_dept_id: None,
        })
        .await
        .unwrap();

    let day_work = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(); // Friday (workday)
    let day_sun = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap(); // Sunday (unscheduled)
    let day_holiday = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap(); // Holiday
    let day_unknown = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(); // Before unknown cutoff

    // Holiday calendar entry
    sqlx::query(
        "INSERT INTO work_calendars (calendar_date, is_holiday, is_workday, label) VALUES ($1, TRUE, FALSE, 'Libur Nasional')",
    )
    .bind(day_holiday)
    .execute(&pool)
    .await
    .unwrap();

    // 1. Filled (published diary)
    let d1 = diary_svc
        .create_draft(emp_filled.id, day_work, "<p>Done</p>", json!({}))
        .await
        .unwrap();
    diary_svc
        .publish(emp_filled.id, d1.id, d1.version)
        .await
        .unwrap();

    // 3. DraftPrivate
    diary_svc
        .create_draft(emp_draft.id, day_work, "<p>Secret draft</p>", json!({}))
        .await
        .unwrap();

    // 4. OnLeave
    sqlx::query(
        "INSERT INTO leave_records (user_id, leave_date, leave_type, status) VALUES ($1, $2, 'annual', 'approved')",
    )
    .bind(emp_leave.id)
    .bind(day_work)
    .execute(&pool)
    .await
    .unwrap();

    // 8. IntegrationOnly + Team/Branch Activity (no fake user)
    let src = int_svc
        .register_source("hd", "Helpdesk", "api_key", Some("hd-key"), None)
        .await
        .unwrap();
    int_svc
        .ingest_batch(
            src.id,
            None,
            BatchActivitiesRequest {
                activities: vec![
                    ActivityPayload {
                        external_id: "ACT-ONLY-1".to_string(),
                        employee_ref: Some(EmployeeRef {
                            external_user_id: None,
                            nik: Some("EMP-105".to_string()),
                            email: None,
                        }),
                        team_id: None,
                        branch_id: None,
                        activity_type: "ticket".to_string(),
                        title: "Resolved ticket".to_string(),
                        description: None,
                        activity_timestamp: "2026-12-18T10:00:00+07:00".to_string(),
                        source_url: None,
                        status: "completed".to_string(),
                        source_updated_at: None,
                        metadata: json!({}),
                    },
                    ActivityPayload {
                        external_id: "BR-ACT-1".to_string(),
                        employee_ref: None,
                        team_id: None,
                        branch_id: Some(branch_jkt),
                        activity_type: "branch_report".to_string(),
                        title: "Laporan cabang Jakarta".to_string(),
                        description: None,
                        activity_timestamp: "2026-12-18T16:00:00+07:00".to_string(),
                        source_url: None,
                        status: "completed".to_string(),
                        source_updated_at: None,
                        metadata: json!({}),
                    },
                ],
            },
        )
        .await
        .unwrap();

    let svc = ComparatorService::new(&pool);
    let matrix = svc
        .build_matrix(
            manager.id,
            ComparatorQuery {
                dates: vec![day_unknown, day_work, day_sun, day_holiday],
                include_holidays: true,
                sort_mode: Some(SortMode::RandomSeed),
                seed: Some(20261218),
                user_ids: vec![
                    emp_filled.id,
                    emp_missing.id,
                    emp_draft.id,
                    emp_leave.id,
                    emp_int_only.id,
                    emp_medan.id,
                ],
                unknown_data_before: Some(NaiveDate::from_ymd_opt(2026, 12, 10).unwrap()),
                ..Default::default()
            },
        )
        .await
        .expect("build matrix");

    let status_of = |uid: Uuid, d: NaiveDate| -> CellStatus {
        matrix
            .rows
            .iter()
            .find(|r| r.user_id == uid)
            .unwrap()
            .cells
            .iter()
            .find(|c| c.date == d)
            .unwrap()
            .status
    };

    assert_eq!(status_of(emp_filled.id, day_work), CellStatus::Filled);
    assert_eq!(status_of(emp_missing.id, day_work), CellStatus::Missing);
    assert_eq!(status_of(emp_draft.id, day_work), CellStatus::DraftPrivate);
    assert_eq!(status_of(emp_leave.id, day_work), CellStatus::OnLeave);
    assert_eq!(
        status_of(emp_int_only.id, day_work),
        CellStatus::IntegrationOnly
    );
    assert_eq!(status_of(emp_missing.id, day_sun), CellStatus::Unscheduled);
    assert_eq!(status_of(emp_missing.id, day_holiday), CellStatus::Holiday);
    assert_eq!(status_of(emp_missing.id, day_unknown), CellStatus::Unknown);

    // Team/Branch Activity appears in a separate list (no fake user row)
    assert_eq!(matrix.team_branch_activities.len(), 1);
    assert_eq!(
        matrix.team_branch_activities[0].title,
        "Laporan cabang Jakarta"
    );

    // Edge Case #19: Branch Viewer opening the SAME shared seed URL only sees Jakarta branch rows
    let scoped = svc
        .build_matrix(
            branch_viewer.id,
            ComparatorQuery {
                dates: vec![day_work],
                sort_mode: Some(SortMode::RandomSeed),
                seed: Some(20261218),
                user_ids: vec![
                    emp_filled.id,
                    emp_missing.id,
                    emp_draft.id,
                    emp_leave.id,
                    emp_int_only.id,
                    emp_medan.id,
                ],
                ..Default::default()
            },
        )
        .await
        .expect("branch viewer scoped matrix");
    assert!(
        scoped.rows.iter().all(|r| r.user_id != emp_medan.id),
        "Medan employee must be filtered out for Jakarta branch viewer"
    );
    assert_eq!(scoped.rows.len(), 5);

    // Administrator without Viewer scope is denied (403)
    let err_adm = svc
        .build_matrix(
            admin.id,
            ComparatorQuery {
                dates: vec![day_work],
                ..Default::default()
            },
        )
        .await
        .expect_err("admin without viewer scope must be denied");
    assert!(matches!(err_adm, ComparatorError::AccessDenied(_)));

    // XLSX & PDF export validation (non-empty + correct magic bytes)
    let xlsx_bytes = ComparatorService::export_xlsx(&matrix).expect("export xlsx");
    assert!(!xlsx_bytes.is_empty());
    assert_eq!(
        &xlsx_bytes[..4],
        b"PK\x03\x04",
        "xlsx must be a valid ZIP/OOXML container"
    );

    let pdf_bytes = ComparatorService::export_pdf(&matrix).expect("export pdf");
    assert!(!pdf_bytes.is_empty());
    assert!(
        pdf_bytes.starts_with(b"%PDF-"),
        "pdf must start with %PDF- header"
    );

    let _ = Utc::now();
}
