use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use chrono::{NaiveDate, Utc};
use daylog_db::{CreateUser, UserRepository};
use daylog_server::diary::DiaryService;
use daylog_server::integrations_api::{
    build_integration_router, build_openapi_spec, sign_webhook_payload, verify_webhook_signature,
    ActivityPayload, BatchActivitiesRequest, EmployeeRef, IntegrationApiError,
    IntegrationApiService, PatchActivityRequest,
};
use serde_json::json;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn duplicate_idempotency_and_out_of_order_patch_delete_edge_cases_11_13(pool: PgPool) {
    let svc = IntegrationApiService::new(&pool);
    let users = UserRepository::new(&pool);
    let emp = users
        .create(CreateUser {
            nik: "20210451".to_string(),
            email: "siti@daylog.co.id".to_string(),
            full_name: "Siti Rahma".to_string(),
            job_title: Some("Field Engineer".to_string()),
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .expect("create employee");

    let src = svc
        .register_source(
            "helpdesk",
            "Internal Helpdesk",
            "api_key",
            Some("hd-secret-key"),
            None,
        )
        .await
        .expect("register source");

    let req = BatchActivitiesRequest {
        activities: vec![ActivityPayload {
            external_id: "TKT-2026-88412".to_string(),
            employee_ref: Some(EmployeeRef {
                external_user_id: None,
                nik: Some("20210451".to_string()),
                email: None,
            }),
            team_id: None,
            branch_id: None,
            activity_type: "helpdesk_ticket_resolved".to_string(),
            title: "Perbaikan koneksi fiber pelanggan #88412".to_string(),
            description: Some("Penggantian patch cord.".to_string()),
            activity_timestamp: "2026-12-18T09:15:00+07:00".to_string(),
            source_url: Some("https://helpdesk.internal/tickets/88412".to_string()),
            status: "completed".to_string(),
            source_updated_at: Some("2026-12-18T09:15:00+07:00".to_string()),
            metadata: json!({"branch_code": "MDN"}),
        }],
    };

    // First ingestion succeeds
    let first = svc
        .ingest_batch(src.id, Some("idem-key-001"), req.clone())
        .await
        .expect("first ingest");
    assert_eq!(first.processed, 1);
    assert_eq!(first.queued_for_mapping, 0);
    let first_id = first.results[0].internal_id.expect("internal id");

    // Duplicate Idempotency-Key (Edge Case #11) must not create duplicate rows
    let dup_key = svc
        .ingest_batch(src.id, Some("idem-key-001"), req.clone())
        .await
        .expect("duplicate idempotency key");
    assert_eq!(dup_key.results[0].status, "duplicate");

    // Duplicate (source_id, external_id) with a new Idempotency-Key upserts safely without duplicating
    let _dup_ext = svc
        .ingest_batch(src.id, Some("idem-key-002"), req)
        .await
        .expect("duplicate external_id");
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM activity_items WHERE integration_source_id = $1 AND external_id = 'TKT-2026-88412'",
    )
    .bind(src.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1);

    // Out-of-order PATCH with older timestamp MUST NOT overwrite newer record (Edge Case #13)
    let ignored_patch = svc
        .patch_activity(
            src.id,
            "TKT-2026-88412",
            PatchActivityRequest {
                title: Some("STALE OLD TITLE".to_string()),
                description: None,
                status: Some("open".to_string()),
                source_url: None,
                metadata: None,
                source_updated_at: "2026-12-18T08:00:00+07:00".to_string(),
            },
        )
        .await
        .expect("stale patch should be safely ignored");
    assert_eq!(ignored_patch.id, first_id);
    assert_eq!(
        ignored_patch.title,
        "Perbaikan koneksi fiber pelanggan #88412"
    );
    assert_eq!(ignored_patch.status, "completed");

    // Newer PATCH succeeds
    let updated = svc
        .patch_activity(
            src.id,
            "TKT-2026-88412",
            PatchActivityRequest {
                title: Some("Perbaikan koneksi fiber selesai diverifikasi".to_string()),
                description: None,
                status: Some("verified".to_string()),
                source_url: None,
                metadata: None,
                source_updated_at: "2026-12-18T10:00:00+07:00".to_string(),
            },
        )
        .await
        .expect("newer patch should apply");
    assert_eq!(updated.status, "verified");

    // Stale soft-delete MUST NOT delete newer record
    let not_deleted = svc
        .soft_delete_activity(src.id, "TKT-2026-88412", "2026-12-18T09:30:00+07:00")
        .await
        .expect("stale delete ignored");
    assert!(!not_deleted.is_deleted);

    // Newer soft-delete marks is_deleted = true
    let deleted = svc
        .soft_delete_activity(src.id, "TKT-2026-88412", "2026-12-18T11:00:00+07:00")
        .await
        .expect("newer delete applies");
    assert!(deleted.is_deleted);
    assert_eq!(deleted.user_id, Some(emp.id));
}

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn late_activity_on_locked_diary_and_missing_mapping_replay_edge_cases_12_14(pool: PgPool) {
    let svc = IntegrationApiService::new(&pool);
    let diary_svc = DiaryService::new(&pool);
    let users = UserRepository::new(&pool);

    let emp = users
        .create(CreateUser {
            nik: "20220901".to_string(),
            email: "eko@daylog.co.id".to_string(),
            full_name: "Eko Prasetyo".to_string(),
            job_title: Some("Sales Executive".to_string()),
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .expect("create employee");

    // Create and LOCK diary for 2026-12-15
    let target_date = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
    let draft = diary_svc
        .create_draft(emp.id, target_date, "<p>Old day summary</p>", json!({}))
        .await
        .expect("create draft");
    let _pub = diary_svc
        .publish(emp.id, draft.id, draft.version)
        .await
        .expect("publish");
    sqlx::query("UPDATE diary_entries SET status = 'locked', locked_at = NOW() WHERE id = $1")
        .bind(draft.id)
        .execute(&pool)
        .await
        .unwrap();

    let src = svc
        .register_source("crm", "Company CRM", "api_key", Some("crm-key"), None)
        .await
        .expect("register crm");

    // Batch with 1 late item for locked diary + 1 unmapped external_user_id + 1 Team/Branch activity
    let branch_id: Uuid = sqlx::query_scalar(
        "INSERT INTO organizational_units (external_id, name, type) VALUES ('BR-MDN', 'Medan', 'branch') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    let res = svc
        .ingest_batch(
            src.id,
            None,
            BatchActivitiesRequest {
                activities: vec![
                    ActivityPayload {
                        external_id: "CRM-LATE-01".to_string(),
                        employee_ref: Some(EmployeeRef {
                            external_user_id: None,
                            nik: None,
                            email: Some("eko@daylog.co.id".to_string()),
                        }),
                        team_id: None,
                        branch_id: None,
                        activity_type: "sales_visit".to_string(),
                        title: "Late visit sync".to_string(),
                        description: None,
                        activity_timestamp: "2026-12-15T16:00:00+07:00".to_string(),
                        source_url: None,
                        status: "completed".to_string(),
                        source_updated_at: None,
                        metadata: json!({}),
                    },
                    ActivityPayload {
                        external_id: "CRM-UNMAPPED-02".to_string(),
                        employee_ref: Some(EmployeeRef {
                            external_user_id: Some("crm-usr-999".to_string()),
                            nik: None,
                            email: None,
                        }),
                        team_id: None,
                        branch_id: None,
                        activity_type: "sales_lead".to_string(),
                        title: "Lead without mapping".to_string(),
                        description: None,
                        activity_timestamp: "2026-12-18T10:00:00+07:00".to_string(),
                        source_url: None,
                        status: "completed".to_string(),
                        source_updated_at: None,
                        metadata: json!({}),
                    },
                    ActivityPayload {
                        external_id: "ENG-BRANCH-03".to_string(),
                        employee_ref: None,
                        team_id: None,
                        branch_id: Some(branch_id),
                        activity_type: "branch_maintenance".to_string(),
                        title: "Laporan harian cabang Medan".to_string(),
                        description: None,
                        activity_timestamp: "2026-12-18T17:00:00+07:00".to_string(),
                        source_url: None,
                        status: "completed".to_string(),
                        source_updated_at: None,
                        metadata: json!({}),
                    },
                ],
            },
        )
        .await
        .expect("ingest mixed batch");

    assert_eq!(res.processed, 2);
    assert_eq!(res.queued_for_mapping, 1);
    assert_eq!(res.failed, 0);

    // Late activity must be flagged is_late = true while diary stays LOCKED (Edge Case #12)
    let is_late: bool =
        sqlx::query_scalar("SELECT is_late FROM activity_items WHERE external_id = 'CRM-LATE-01'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(is_late);

    let diary_status: String = sqlx::query_scalar("SELECT status FROM diary_entries WHERE id = $1")
        .bind(draft.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(diary_status, "locked");

    // Team/Branch activity has user_id = NULL (no fake user account, BR-008)
    let branch_act_user: Option<Uuid> = sqlx::query_scalar(
        "SELECT user_id FROM activity_items WHERE external_id = 'ENG-BRANCH-03'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(branch_act_user.is_none());

    // Admin adds mapping for crm-usr-999 and replays queued event (Edge Case #14)
    let queue = svc.list_review_queue(src.id).await.expect("list queue");
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0].external_id.as_deref(), Some("CRM-UNMAPPED-02"));

    svc.upsert_identity_mapping(src.id, "crm-usr-999", emp.id)
        .await
        .expect("add identity mapping");

    let replay_res = svc.replay_event(queue[0].id).await.expect("replay event");
    assert_eq!(replay_res.status, "upserted");
    assert!(replay_res.internal_id.is_some());
}

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn hidden_activity_stays_visible_to_manager_with_flag(pool: PgPool) {
    let svc = IntegrationApiService::new(&pool);
    let users = UserRepository::new(&pool);
    let emp = users
        .create(CreateUser {
            nik: "20230101".to_string(),
            email: "maya@daylog.co.id".to_string(),
            full_name: "Maya Sari".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .expect("create employee");

    let src = svc
        .register_source("jira", "Jira Cloud", "api_key", Some("jira-key"), None)
        .await
        .expect("register jira");

    let res = svc
        .ingest_batch(
            src.id,
            None,
            BatchActivitiesRequest {
                activities: vec![ActivityPayload {
                    external_id: "JIRA-101".to_string(),
                    employee_ref: Some(EmployeeRef {
                        external_user_id: None,
                        nik: Some("20230101".to_string()),
                        email: None,
                    }),
                    team_id: None,
                    branch_id: None,
                    activity_type: "jira_issue".to_string(),
                    title: "Fix flaky integration test".to_string(),
                    description: None,
                    activity_timestamp: "2026-12-18T11:00:00+07:00".to_string(),
                    source_url: None,
                    status: "completed".to_string(),
                    source_updated_at: None,
                    metadata: json!({}),
                }],
            },
        )
        .await
        .expect("ingest jira");
    let act_id = res.results[0].internal_id.unwrap();

    // Employee hides the item (BR-007)
    let hidden = svc
        .set_hidden_by_user(act_id, emp.id, true)
        .await
        .expect("hide item");
    assert!(hidden.is_hidden_by_user);

    let date = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
    // Public/default list hides it
    let public_list = svc
        .list_activities_for_viewer(emp.id, date, false)
        .await
        .expect("public list");
    assert!(public_list.is_empty());

    // Manager view (include_hidden = true) still sees it with is_hidden_by_user = true
    let manager_list = svc
        .list_activities_for_viewer(emp.id, date, true)
        .await
        .expect("manager list");
    assert_eq!(manager_list.len(), 1);
    assert!(manager_list[0].is_hidden_by_user);
}

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn webhook_hmac_security_and_openapi_3_1_contract(pool: PgPool) {
    let secret = "whsec_test_secret_2026";
    let body = br#"{"activities":[]}"#;
    let now = Utc::now().timestamp();

    // Valid signature passes
    let sig = sign_webhook_payload(secret, now, body);
    assert!(verify_webhook_signature(secret, now, body, &sig, now).is_ok());

    // Invalid signature rejected
    let err_bad = verify_webhook_signature(secret, now, body, "deadbeef", now)
        .expect_err("invalid HMAC must fail");
    assert!(matches!(
        err_bad,
        IntegrationApiError::InvalidWebhookSignature
    ));

    // Expired timestamp (> 5 minutes) rejected
    let expired_ts = now - 301;
    let expired_sig = sign_webhook_payload(secret, expired_ts, body);
    let err_exp = verify_webhook_signature(secret, expired_ts, body, &expired_sig, now)
        .expect_err("expired webhook timestamp must fail");
    assert!(matches!(
        err_exp,
        IntegrationApiError::InvalidWebhookSignature
    ));

    // Verify Axum webhook endpoint rejects bad signature with 401
    let svc = IntegrationApiService::new(&pool);
    svc.register_source(
        "crm-hook",
        "CRM Webhook",
        "webhook_hmac",
        None,
        Some(secret),
    )
    .await
    .expect("register webhook source");

    let app = build_integration_router(pool.clone());
    let resp_bad = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/integrations/webhooks/crm-hook")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-daylog-timestamp", now.to_string())
                .header("x-daylog-signature", "0000")
                .body(Body::from(body.to_vec()))
                .unwrap(),
        )
        .await
        .expect("webhook response");
    assert_eq!(resp_bad.status(), StatusCode::UNAUTHORIZED);

    // Verify OpenAPI 3.1 spec contains PRD 19.3 paths
    let spec = build_openapi_spec();
    let spec_json = serde_json::to_value(&spec).expect("serialize OpenAPI spec");
    assert_eq!(
        spec_json["openapi"].as_str(),
        Some("3.1.0"),
        "must generate OpenAPI 3.1.0"
    );
    assert!(spec_json["paths"]["/api/v1/integrations/activities"].is_object());
    assert!(spec_json["paths"]["/api/v1/integrations/activities/{external_id}"].is_object());
    assert!(spec_json["paths"]["/api/v1/integrations/webhooks/{source_slug}"].is_object());
}
