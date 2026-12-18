use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::NaiveDate;
use daylog_db::{CreateUser, UserRepository};
use daylog_server::diary::DiaryService;
use daylog_server::integrations_api::{
    ActivityPayload, BatchActivitiesRequest, EmployeeRef, IntegrationApiService,
};
use daylog_server::sales_context::{
    build_sales_context_router, CrmClientConfig, SalesContextError, SalesContextResponse,
    SalesContextService,
};
use serde_json::json;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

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
    .expect("assign role");
}

async fn add_reporting_edge(pool: &PgPool, employee_id: Uuid, manager_id: Uuid) {
    sqlx::query(
        r#"
        INSERT INTO reporting_relationships (employee_id, manager_id, relationship_type, effective_from)
        VALUES ($1, $2, 'direct', NOW() - INTERVAL '1 day')
        "#,
    )
    .bind(employee_id)
    .bind(manager_id)
    .execute(pool)
    .await
    .expect("add reporting edge");
}

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn sales_context_filters_7_day_window_enforces_rbac_and_keeps_diary_unchanged(pool: PgPool) {
    let users = UserRepository::new(&pool);
    let sales_rep = users
        .create(CreateUser {
            nik: "SLS-901".to_string(),
            email: "raka@daylog.co.id".to_string(),
            full_name: "Raka Pratama".to_string(),
            job_title: Some("Sales Executive".to_string()),
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .unwrap();

    let manager = users
        .create(CreateUser {
            nik: "MGR-902".to_string(),
            email: "bima@daylog.co.id".to_string(),
            full_name: "Bima Saputra".to_string(),
            job_title: Some("Sales Manager".to_string()),
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .unwrap();

    let outsider = users
        .create(CreateUser {
            nik: "EMP-903".to_string(),
            email: "tina@daylog.co.id".to_string(),
            full_name: "Tina Sari".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .unwrap();

    let admin = users
        .create(CreateUser {
            nik: "ADM-904".to_string(),
            email: "admin@daylog.co.id".to_string(),
            full_name: "System Admin".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .unwrap();

    assign_role(&pool, sales_rep.id, "member", "self", None).await;
    assign_role(&pool, manager.id, "manager", "division", None).await;
    assign_role(&pool, outsider.id, "member", "self", None).await;
    assign_role(&pool, admin.id, "admin", "global", None).await;
    add_reporting_edge(&pool, sales_rep.id, manager.id).await;

    // Create a diary entry whose content MUST NOT be modified by reading the context panel
    let today = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
    let diary_svc = DiaryService::new(&pool);
    let draft = diary_svc
        .create_draft(
            sales_rep.id,
            today,
            "<p>My manual diary text</p>",
            json!({}),
        )
        .await
        .unwrap();

    // Seed local CRM activity_items (1 new lead, 1 log, 1 plan inside 7 days, 1 plan beyond 7 days)
    let int_svc = IntegrationApiService::new(&pool);
    let crm_src = int_svc
        .register_source("crm", "Company CRM", "api_key", Some("crm-key"), None)
        .await
        .unwrap();
    int_svc
        .ingest_batch(
            crm_src.id,
            None,
            BatchActivitiesRequest {
                activities: vec![
                    ActivityPayload {
                        external_id: "LEAD-01".to_string(),
                        employee_ref: Some(EmployeeRef {
                            external_user_id: None,
                            nik: Some("SLS-901".to_string()),
                            email: None,
                        }),
                        team_id: None,
                        branch_id: None,
                        activity_type: "new_lead".to_string(),
                        title: "Prospek PT Nusantara Jaya".to_string(),
                        description: None,
                        activity_timestamp: "2026-12-18T08:00:00+07:00".to_string(),
                        source_url: Some("https://crm.internal/leads/01".to_string()),
                        status: "open".to_string(),
                        source_updated_at: None,
                        metadata: json!({}),
                    },
                    ActivityPayload {
                        external_id: "LOG-01".to_string(),
                        employee_ref: Some(EmployeeRef {
                            external_user_id: None,
                            nik: Some("SLS-901".to_string()),
                            email: None,
                        }),
                        team_id: None,
                        branch_id: None,
                        activity_type: "sales_call".to_string(),
                        title: "Follow-up penawaran kontrak".to_string(),
                        description: None,
                        activity_timestamp: "2026-12-18T10:30:00+07:00".to_string(),
                        source_url: None,
                        status: "completed".to_string(),
                        source_updated_at: None,
                        metadata: json!({}),
                    },
                    ActivityPayload {
                        external_id: "PLAN-DAY3".to_string(),
                        employee_ref: Some(EmployeeRef {
                            external_user_id: None,
                            nik: Some("SLS-901".to_string()),
                            email: None,
                        }),
                        team_id: None,
                        branch_id: None,
                        activity_type: "planned_visit".to_string(),
                        title: "Kunjungan klien Surabaya".to_string(),
                        description: None,
                        activity_timestamp: "2026-12-21T14:00:00+07:00".to_string(),
                        source_url: None,
                        status: "scheduled".to_string(),
                        source_updated_at: None,
                        metadata: json!({}),
                    },
                    ActivityPayload {
                        external_id: "PLAN-DAY10".to_string(),
                        employee_ref: Some(EmployeeRef {
                            external_user_id: None,
                            nik: Some("SLS-901".to_string()),
                            email: None,
                        }),
                        team_id: None,
                        branch_id: None,
                        activity_type: "planned_visit".to_string(),
                        title: "Kunjungan di luar jendela 7 hari".to_string(),
                        description: None,
                        activity_timestamp: "2026-12-28T14:00:00+07:00".to_string(),
                        source_url: None,
                        status: "scheduled".to_string(),
                        source_updated_at: None,
                        metadata: json!({}),
                    },
                ],
            },
        )
        .await
        .unwrap();

    // Mock CRM endpoint returning 1 extra upcoming plan inside 7 days + 1 outside 7 days
    let mock_crm = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/sales/SLS-901/context"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "new_leads": [],
            "activity_logs": [],
            "upcoming_plans": [
                {
                    "external_id": "CRM-VISIT-05",
                    "activity_type": "planned_call",
                    "title": "Demo produk online",
                    "scheduled_at": "2026-12-23T09:00:00+07:00",
                    "source_url": "https://crm.internal/visits/05"
                },
                {
                    "external_id": "CRM-VISIT-14",
                    "activity_type": "planned_visit",
                    "title": "Too far ahead",
                    "scheduled_at": "2027-01-01T09:00:00+07:00"
                }
            ]
        })))
        .mount(&mock_crm)
        .await;

    let svc = SalesContextService::new(
        &pool,
        Some(CrmClientConfig {
            base_url: mock_crm.uri(),
            timeout: Duration::from_secs(2),
        }),
    );

    // Owner and authorized manager can read the context panel
    let ctx = svc
        .get_context_for_nik(sales_rep.id, "SLS-901", today, Some(7))
        .await
        .expect("sales rep can read own context");
    assert!(ctx.read_only);
    assert_eq!(ctx.crm_status, "ok");
    assert_eq!(ctx.new_leads.len(), 1);
    assert_eq!(ctx.activity_logs.len(), 1);
    // PLAN-DAY3 + CRM-VISIT-05 included; PLAN-DAY10 & CRM-VISIT-14 excluded
    assert_eq!(ctx.upcoming_plans.len(), 2);

    let mgr_ctx = svc
        .get_context_for_nik(manager.id, "SLS-901", today, Some(7))
        .await
        .expect("manager can read subordinate context");
    assert_eq!(mgr_ctx.nik, "SLS-901");

    // Outsider & Administrator (without Viewer scope) are DENIED
    let err_out = svc
        .get_context_for_nik(outsider.id, "SLS-901", today, Some(7))
        .await
        .expect_err("outsider must be denied");
    assert!(matches!(err_out, SalesContextError::AccessDenied(_)));

    let err_adm = svc
        .get_context_for_nik(admin.id, "SLS-901", today, Some(7))
        .await
        .expect_err("admin without viewer scope must be denied");
    assert!(matches!(err_adm, SalesContextError::AccessDenied(_)));

    // Verify manual diary text was NEVER mutated
    let content_after: String =
        sqlx::query_scalar("SELECT content_html FROM diary_entries WHERE id = $1")
            .bind(draft.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(content_after, "<p>My manual diary text</p>");
}

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn sales_context_degrades_gracefully_when_crm_is_unavailable(pool: PgPool) {
    let users = UserRepository::new(&pool);
    let sales_rep = users
        .create(CreateUser {
            nik: "SLS-905".to_string(),
            email: "dina@daylog.co.id".to_string(),
            full_name: "Dina Kartika".to_string(),
            job_title: Some("Sales Executive".to_string()),
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .unwrap();
    assign_role(&pool, sales_rep.id, "member", "self", None).await;

    let int_svc = IntegrationApiService::new(&pool);
    let crm_src = int_svc
        .register_source("crm-fallback", "CRM", "api_key", Some("crm-fb-key"), None)
        .await
        .unwrap();
    int_svc
        .ingest_batch(
            crm_src.id,
            None,
            BatchActivitiesRequest {
                activities: vec![ActivityPayload {
                    external_id: "LOCAL-PLAN-01".to_string(),
                    employee_ref: Some(EmployeeRef {
                        external_user_id: None,
                        nik: Some("SLS-905".to_string()),
                        email: None,
                    }),
                    team_id: None,
                    branch_id: None,
                    activity_type: "planned_visit".to_string(),
                    title: "Cached local visit".to_string(),
                    description: None,
                    activity_timestamp: "2026-12-20T10:00:00+07:00".to_string(),
                    source_url: None,
                    status: "scheduled".to_string(),
                    source_updated_at: None,
                    metadata: json!({}),
                }],
            },
        )
        .await
        .unwrap();

    // CRM returns 503 Service Unavailable
    let mock_crm = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/sales/SLS-905/context"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&mock_crm)
        .await;

    let app = build_sales_context_router(
        pool.clone(),
        Some(CrmClientConfig {
            base_url: mock_crm.uri(),
            timeout: Duration::from_secs(1),
        }),
    );

    let resp = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v1/integrations/context/sales/SLS-905?days_ahead=7")
                .header("x-user-id", sales_rep.id.to_string())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("router response");
    assert_eq!(resp.status(), StatusCode::OK);

    let body_bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let parsed: SalesContextResponse = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(parsed.crm_status, "degraded");
    assert!(parsed.notice.is_some());
    assert!(parsed.read_only);
}
