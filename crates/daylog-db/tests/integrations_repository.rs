use chrono::{DateTime, Duration, NaiveDate, Utc};
use daylog_db::integrations::{ActivityPatch, IntegrationsRepository, UpsertActivity};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

async fn insert_user(pool: &PgPool, nik: &str) -> Uuid {
    sqlx::query_scalar!(
        "INSERT INTO users (nik, email, full_name) VALUES ($1, $2, $3) RETURNING id",
        nik,
        format!("{}@daylog.test", nik.to_lowercase()),
        format!("User {nik}"),
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

fn ts(raw: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw)
        .unwrap()
        .with_timezone(&Utc)
}

fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn integrations_repository_manages_sources_and_employee_resolution(pool: PgPool) {
    let repo = IntegrationsRepository::new(pool.clone());
    let alice = insert_user(&pool, "INT-001").await;
    let bob = insert_user(&pool, "INT-002").await;
    sqlx::query!("UPDATE users SET status = 'inactive' WHERE id = $1", bob)
        .execute(&pool)
        .await
        .unwrap();

    let source = repo
        .register_source("crm", "CRM", "api_key", Some("key-hash"), Some("whsec"))
        .await
        .unwrap();
    assert_eq!(source.slug, "crm");
    assert_eq!(source.name, "CRM");
    assert_eq!(source.auth_type, "api_key");
    assert_eq!(source.status, "active");

    let found = repo
        .find_active_source_by_api_key_hash("key-hash")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.id, source.id);
    assert!(repo
        .find_active_source_by_api_key_hash("other")
        .await
        .unwrap()
        .is_none());

    assert_eq!(
        repo.active_webhook_source("crm").await.unwrap(),
        Some((source.id, Some("whsec".to_string())))
    );
    assert_eq!(repo.active_webhook_source("missing").await.unwrap(), None);

    // external_user_id mapping only resolves active users.
    repo.upsert_identity_mapping(source.id, "ext-a", alice)
        .await
        .unwrap();
    repo.upsert_identity_mapping(source.id, "ext-b", bob)
        .await
        .unwrap();
    assert_eq!(
        repo.mapped_active_user_id(source.id, "ext-a")
            .await
            .unwrap(),
        Some(alice)
    );
    assert_eq!(
        repo.mapped_active_user_id(source.id, "ext-b")
            .await
            .unwrap(),
        None
    );
    // Re-mapping the same external id moves it to the new user.
    repo.upsert_identity_mapping(source.id, "ext-b", alice)
        .await
        .unwrap();
    assert_eq!(
        repo.mapped_active_user_id(source.id, "ext-b")
            .await
            .unwrap(),
        Some(alice)
    );

    assert_eq!(
        repo.active_user_id_by_nik("INT-001").await.unwrap(),
        Some(alice)
    );
    assert_eq!(repo.active_user_id_by_nik("INT-002").await.unwrap(), None);
    assert_eq!(
        repo.active_user_id_by_email("INT-001@DAYLOG.TEST")
            .await
            .unwrap(),
        Some(alice)
    );
    assert_eq!(
        repo.active_user_id_by_email("int-002@daylog.test")
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn integrations_repository_upserts_patches_and_lists_activities(pool: PgPool) {
    let repo = IntegrationsRepository::new(pool.clone());
    let alice = insert_user(&pool, "INT-010").await;
    let source = repo
        .register_source("crm", "CRM", "api_key", Some("h"), None)
        .await
        .unwrap();
    let date = day(2026, 12, 21);

    assert_eq!(repo.diary_status_for(alice, date).await.unwrap(), None);
    sqlx::query!(
        "INSERT INTO diary_entries (user_id, entry_date, status) VALUES ($1, $2, 'published')",
        alice,
        date as _,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        repo.diary_status_for(alice, date).await.unwrap().as_deref(),
        Some("published")
    );

    let metadata = json!({ "deal": 1 });
    let first = repo
        .upsert_activity(UpsertActivity {
            integration_source_id: source.id,
            external_id: "act-1",
            user_id: Some(alice),
            team_id: None,
            branch_id: None,
            activity_type: "call",
            title: "First call",
            description: Some("desc"),
            activity_date: date,
            activity_timestamp: ts("2026-12-21T09:00:00+07:00"),
            source_url: None,
            status: "completed",
            is_late: true,
            source_updated_at: ts("2026-12-21T09:00:00+07:00"),
            metadata: &metadata,
        })
        .await
        .unwrap();
    assert_eq!(first.external_id, "act-1");
    assert_eq!(first.user_id, Some(alice));
    assert_eq!(first.activity_date, date);
    assert_eq!(first.title, "First call");
    assert!(first.is_late);
    assert!(!first.is_deleted);
    assert!(!first.is_hidden_by_user);
    assert_eq!(first.metadata, metadata);

    // An older source_updated_at must not overwrite newer data.
    let stale = repo
        .upsert_activity(UpsertActivity {
            integration_source_id: source.id,
            external_id: "act-1",
            user_id: Some(alice),
            team_id: None,
            branch_id: None,
            activity_type: "call",
            title: "Stale title",
            description: None,
            activity_date: date,
            activity_timestamp: ts("2026-12-21T09:00:00+07:00"),
            source_url: None,
            status: "completed",
            is_late: false,
            source_updated_at: ts("2026-12-20T09:00:00+07:00"),
            metadata: &metadata,
        })
        .await
        .unwrap();
    assert_eq!(stale.id, first.id);
    assert_eq!(stale.title, "First call");
    assert!(stale.is_late);

    let patched = repo
        .patch_activity(
            source.id,
            "act-1",
            ts("2026-12-22T09:00:00+07:00"),
            ActivityPatch {
                title: Some("Patched".to_string()),
                description: None,
                status: None,
                source_url: Some("https://crm.test/1".to_string()),
                metadata: None,
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(patched.title, "Patched");
    assert_eq!(patched.description.as_deref(), Some("desc"));
    assert_eq!(patched.source_url.as_deref(), Some("https://crm.test/1"));
    assert_eq!(patched.source_updated_at, ts("2026-12-22T09:00:00+07:00"));
    assert!(repo
        .patch_activity(
            source.id,
            "missing",
            Utc::now(),
            ActivityPatch {
                title: None,
                description: None,
                status: None,
                source_url: None,
                metadata: None,
            },
        )
        .await
        .unwrap()
        .is_none());

    assert_eq!(
        repo.activity_owner(first.id).await.unwrap(),
        Some(Some(alice))
    );
    assert_eq!(repo.activity_owner(Uuid::new_v4()).await.unwrap(), None);

    let hidden = repo.set_hidden_by_user(first.id, true).await.unwrap();
    assert!(hidden.is_hidden_by_user);
    assert!(repo
        .activities_for_user_date(alice, date, false)
        .await
        .unwrap()
        .is_empty());
    let with_hidden = repo
        .activities_for_user_date(alice, date, true)
        .await
        .unwrap();
    assert_eq!(with_hidden.len(), 1);
    assert_eq!(with_hidden[0].id, first.id);

    let deleted = repo
        .soft_delete_activity(source.id, "act-1", ts("2026-12-23T09:00:00+07:00"))
        .await
        .unwrap()
        .unwrap();
    assert!(deleted.is_deleted);
    assert_eq!(deleted.status, "deleted");
    assert!(repo
        .activities_for_user_date(alice, date, true)
        .await
        .unwrap()
        .is_empty());
    assert!(repo
        .soft_delete_activity(source.id, "missing", Utc::now())
        .await
        .unwrap()
        .is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn integrations_repository_tracks_events_and_review_queue(pool: PgPool) {
    let repo = IntegrationsRepository::new(pool.clone());
    let source = repo
        .register_source("crm", "CRM", "api_key", Some("h"), None)
        .await
        .unwrap();

    assert_eq!(
        repo.batch_id_for_idempotency_key(source.id, "idem-1")
            .await
            .unwrap(),
        None
    );
    repo.record_batch_event(
        "evt_batch",
        source.id,
        "idem-1",
        json!({ "activities": [] }),
    )
    .await
    .unwrap();
    assert_eq!(
        repo.batch_id_for_idempotency_key(source.id, "idem-1")
            .await
            .unwrap()
            .as_deref(),
        Some("evt_batch")
    );

    let payload = json!({ "external_id": "act-9", "title": "Unmapped" });
    repo.queue_unmapped_activity_event("evt_batch", source.id, "act-9", payload.clone())
        .await
        .unwrap();

    let queue = repo.review_queue(source.id).await.unwrap();
    assert_eq!(queue.len(), 1);
    let event = &queue[0];
    assert_eq!(event.batch_id, "evt_batch");
    assert_eq!(event.external_id.as_deref(), Some("act-9"));
    assert_eq!(event.event_type, "activity_upsert");
    assert_eq!(event.payload_status, "queued_for_mapping");
    assert_eq!(
        event.error_message.as_deref(),
        Some("Employee mapping not found or inactive")
    );
    assert_eq!(event.payload, payload);
    assert_eq!(event.retry_count, 0);

    let fetched = repo.event_by_id(event.id).await.unwrap().unwrap();
    assert_eq!(fetched.id, event.id);
    assert!(repo.event_by_id(Uuid::new_v4()).await.unwrap().is_none());

    assert_eq!(
        repo.update_event_status(event.id, "replayed")
            .await
            .unwrap(),
        1
    );
    let replayed = repo.event_by_id(event.id).await.unwrap().unwrap();
    assert_eq!(replayed.payload_status, "replayed");
    assert_eq!(replayed.retry_count, 1);
    assert!(repo.review_queue(source.id).await.unwrap().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn integrations_repository_reads_sales_context_inputs(pool: PgPool) {
    let repo = IntegrationsRepository::new(pool.clone());
    let sales = insert_user(&pool, "INT-020").await;
    let manager = insert_user(&pool, "INT-021").await;

    assert_eq!(
        repo.user_status(sales).await.unwrap().as_deref(),
        Some("active")
    );
    assert_eq!(repo.user_status(Uuid::new_v4()).await.unwrap(), None);

    sqlx::query!(
        "INSERT INTO user_roles (user_id, role_code, scope_type) VALUES ($1, 'member', 'self')",
        sales
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        repo.active_roles(sales).await.unwrap(),
        vec![("member".to_string(), "self".to_string(), None)]
    );

    let team_id = sqlx::query_scalar!(
        "INSERT INTO teams (name, slug) VALUES ('Sales', 'sales') RETURNING id"
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_memberships (team_id, user_id) VALUES ($1, $2)",
        team_id,
        sales
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(repo.active_team_ids(sales).await.unwrap(), vec![team_id]);
    assert!(repo.active_team_ids(manager).await.unwrap().is_empty());

    sqlx::query!(
        "INSERT INTO reporting_relationships (employee_id, manager_id) VALUES ($1, $2)",
        sales,
        manager
    )
    .execute(&pool)
    .await
    .unwrap();
    let edges = repo.reporting_edges().await.unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].employee_id, sales);
    assert_eq!(edges[0].manager_id, manager);
    assert!(edges[0].effective_to.is_none());
    assert!(edges[0].effective_from <= Utc::now());

    let user = repo
        .active_sales_user_by_nik("INT-020")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(user.id, sales);
    assert_eq!(user.nik, "INT-020");
    assert_eq!(user.primary_branch_id, None);
    assert!(repo
        .active_sales_user_by_nik("NOPE")
        .await
        .unwrap()
        .is_none());

    let source = repo
        .register_source("crm", "CRM", "api_key", Some("h"), None)
        .await
        .unwrap();
    let metadata = json!({});
    for (ext, date, hour) in [
        ("in-1", day(2026, 12, 22), 10),
        ("out-1", day(2026, 12, 30), 9),
    ] {
        let at = Utc::now() + Duration::hours(hour);
        repo.upsert_activity(UpsertActivity {
            integration_source_id: source.id,
            external_id: ext,
            user_id: Some(sales),
            team_id: None,
            branch_id: None,
            activity_type: "lead",
            title: ext,
            description: None,
            activity_date: date,
            activity_timestamp: at,
            source_url: None,
            status: "completed",
            is_late: false,
            source_updated_at: at,
            metadata: &metadata,
        })
        .await
        .unwrap();
    }
    let rows = repo
        .local_activities_in_window(sales, day(2026, 12, 20), day(2026, 12, 27))
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].external_id, "in-1");
    assert_eq!(rows[0].activity_date, day(2026, 12, 22));
    assert_eq!(rows[0].activity_type, "lead");
    assert_eq!(rows[0].metadata, metadata);
}
