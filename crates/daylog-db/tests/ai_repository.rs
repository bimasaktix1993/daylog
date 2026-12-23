use chrono::{Duration, NaiveDate, Utc};
use daylog_db::ai::{AiRepository, AuthorizedEntriesQuery, FailedGeneration, SucceededGeneration};
use serde_json::json;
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

async fn insert_diary(
    pool: &PgPool,
    user_id: Uuid,
    date: NaiveDate,
    html: &str,
    status: &str,
) -> Uuid {
    sqlx::query_scalar!(
        r#"
        INSERT INTO diary_entries (user_id, entry_date, content_html, status)
        VALUES ($1, $2, $3, $4)
        RETURNING id
        "#,
        user_id,
        date as _,
        html,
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
async fn ai_repository_checks_roles_and_quota(pool: PgPool) {
    let repo = AiRepository::new(pool.clone());
    let alice = insert_user(&pool, "AI-001", "Alice").await;

    assert!(!repo.has_active_role(alice, "manager").await.unwrap());
    sqlx::query!(
        "INSERT INTO user_roles (user_id, role_code, scope_type) VALUES ($1, 'manager', 'global')",
        alice,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO user_roles (user_id, role_code, scope_type, is_active)
        VALUES ($1, 'viewer', 'global', FALSE)
        "#,
        alice,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(repo.has_active_role(alice, "manager").await.unwrap());
    assert!(!repo.has_active_role(alice, "viewer").await.unwrap());

    assert_eq!(repo.daily_succeeded_count(alice).await.unwrap(), 0);
    assert_eq!(repo.monthly_succeeded_count(alice).await.unwrap(), 0);

    let affected = repo
        .insert_failed_generation(&FailedGeneration {
            user_id: alice,
            feature: "writing_polish",
            provider: "openai",
            model: "gpt-test",
            ai_label: "Dihasilkan AI",
            status: "quota_exceeded",
            error_message: "daily quota exceeded",
        })
        .await
        .unwrap();
    assert_eq!(affected, 1);
    // Failed generations do not consume quota.
    assert_eq!(repo.daily_succeeded_count(alice).await.unwrap(), 0);

    let citations = json!([{ "source_id": Uuid::nil() }]);
    let generation_id = repo
        .insert_succeeded_generation(&SucceededGeneration {
            user_id: alice,
            feature: "summary_team",
            provider: "openai",
            model: "gpt-test",
            prompt_tokens: 12,
            completion_tokens: 34,
            redaction_count: 2,
            ai_label: "Dihasilkan AI",
            citations: citations.clone(),
            cache_key: Some("cache-1"),
            output_text: "ringkasan",
        })
        .await
        .unwrap();
    assert_eq!(repo.daily_succeeded_count(alice).await.unwrap(), 1);
    assert_eq!(repo.monthly_succeeded_count(alice).await.unwrap(), 1);

    let cutoff = Utc::now() - Duration::seconds(900);
    let cached = repo
        .cached_summary("cache-1", cutoff)
        .await
        .unwrap()
        .expect("cached summary");
    assert_eq!(cached.id, generation_id);
    assert_eq!(cached.output_text.as_deref(), Some("ringkasan"));
    assert_eq!(cached.model, "gpt-test");
    assert_eq!(cached.redaction_count, 2);
    assert_eq!(cached.citations, citations);

    assert!(repo
        .cached_summary("cache-2", cutoff)
        .await
        .unwrap()
        .is_none());
    let future_cutoff = Utc::now() + Duration::seconds(60);
    assert!(repo
        .cached_summary("cache-1", future_cutoff)
        .await
        .unwrap()
        .is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn ai_repository_reads_writing_sources(pool: PgPool) {
    let repo = AiRepository::new(pool.clone());
    let alice = insert_user(&pool, "AI-010", "Alice").await;

    let source_id = sqlx::query_scalar!(
        "INSERT INTO integration_sources (slug, name) VALUES ('ai-src', 'AI Source') RETURNING id"
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let ts = Utc::now();
    for (ext, title, desc, offset, hidden) in [
        ("a-2", "Second", None, 2, false),
        ("a-1", "First", Some("details"), 1, false),
        ("a-3", "Hidden", None, 3, true),
    ] {
        sqlx::query!(
            r#"
            INSERT INTO activity_items (
                integration_source_id, external_id, user_id, activity_type, title,
                description, activity_date, activity_timestamp, source_updated_at,
                is_hidden_by_user
            )
            VALUES ($1, $2, $3, 'task', $4, $5, $6, $7, $7, $8)
            "#,
            source_id,
            ext,
            alice,
            title,
            desc,
            d(10) as _,
            (ts + Duration::minutes(offset)) as _,
            hidden,
        )
        .execute(&pool)
        .await
        .unwrap();
    }

    let activities = repo.activities_for_date(alice, d(10)).await.unwrap();
    let titles: Vec<&str> = activities.iter().map(|a| a.title.as_str()).collect();
    assert_eq!(titles, vec!["First", "Second"]);
    assert_eq!(activities[0].description.as_deref(), Some("details"));
    assert_eq!(activities[1].description, None);
    assert_eq!(activities[0].activity_date, d(10));
    assert!(repo
        .activities_for_date(alice, d(11))
        .await
        .unwrap()
        .is_empty());

    assert!(repo
        .diary_entry_for_date(alice, d(10))
        .await
        .unwrap()
        .is_none());
    let entry_id = insert_diary(&pool, alice, d(10), "<p>catatan</p>", "draft").await;
    let entry = repo
        .diary_entry_for_date(alice, d(10))
        .await
        .unwrap()
        .expect("diary entry");
    assert_eq!(entry.id, entry_id);
    assert_eq!(entry.content_html, "<p>catatan</p>");
    assert_eq!(entry.entry_date, d(10));
}

#[sqlx::test(migrations = "./migrations")]
async fn ai_repository_scopes_summary_entries(pool: PgPool) {
    let repo = AiRepository::new(pool.clone());
    let manager = insert_user(&pool, "AI-020", "Manager").await;
    let report = insert_user(&pool, "AI-021", "Report").await;
    let outsider = insert_user(&pool, "AI-022", "Outsider").await;

    sqlx::query!(
        "INSERT INTO reporting_relationships (employee_id, manager_id) VALUES ($1, $2)",
        report,
        manager,
    )
    .execute(&pool)
    .await
    .unwrap();

    let own_draft = insert_diary(&pool, manager, d(2), "own draft", "draft").await;
    let report_pub = insert_diary(&pool, report, d(1), "report published", "published").await;
    insert_diary(&pool, report, d(3), "report draft", "draft").await;
    insert_diary(&pool, outsider, d(1), "outsider", "published").await;
    insert_diary(&pool, manager, d(20), "out of range", "published").await;

    let personal = repo
        .personal_diary_entries(manager, d(1), d(10))
        .await
        .unwrap();
    assert_eq!(personal.len(), 1);
    assert_eq!(personal[0].id, own_draft);
    assert_eq!(personal[0].user_id, manager);
    assert_eq!(personal[0].entry_date, d(2));
    assert_eq!(personal[0].content_html, "own draft");
    assert_eq!(personal[0].version, 1);

    // Team scope excludes drafts (even the actor's own) and out-of-scope users.
    let team = repo.team_diary_entries(manager, d(1), d(10)).await.unwrap();
    let ids: Vec<Uuid> = team.iter().map(|r| r.id).collect();
    assert_eq!(ids, vec![report_pub]);
    assert_eq!(team[0].user_id, report);
}

#[sqlx::test(migrations = "./migrations")]
async fn ai_repository_loads_phase2_authorized_entries(pool: PgPool) {
    let repo = AiRepository::new(pool.clone());
    let viewer = insert_user(&pool, "AI-030", "Viewer").await;
    let branch_member = insert_user(&pool, "AI-031", "Branch Member").await;
    let other = insert_user(&pool, "AI-032", "Other").await;

    let branch_id = sqlx::query_scalar!(
        "INSERT INTO organizational_units (type, name) VALUES ('branch', 'Jakarta') RETURNING id"
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE users SET primary_branch_id = $1 WHERE id = $2",
        branch_id,
        branch_member,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO user_roles (user_id, role_code, scope_type, scope_target_id)
        VALUES ($1, 'viewer', 'branch', $2)
        "#,
        viewer,
        branch_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    let roles = repo.role_assignments(viewer).await.unwrap();
    assert_eq!(
        roles,
        vec![("viewer".to_string(), "branch".to_string(), Some(branch_id))]
    );
    assert!(repo.role_assignments(other).await.unwrap().is_empty());

    let own = insert_diary(&pool, viewer, d(1), "own draft", "draft").await;
    let member_pub =
        insert_diary(&pool, branch_member, d(2), "member published", "published").await;
    insert_diary(&pool, branch_member, d(3), "member draft", "draft").await;
    insert_diary(&pool, other, d(2), "other published", "published").await;

    let branches = vec![branch_id];
    let empty: Vec<Uuid> = Vec::new();
    let scoped = repo
        .authorized_diary_entries(&AuthorizedEntriesQuery {
            from: d(1),
            to: d(10),
            actor_id: viewer,
            has_global_read: false,
            branch_ids: &branches,
            department_ids: &empty,
            team_ids: &empty,
            is_manager: false,
            limit: 30,
        })
        .await
        .unwrap();
    let ids: Vec<Uuid> = scoped.iter().map(|r| r.id).collect();
    assert_eq!(ids, vec![own, member_pub]);
    assert_eq!(scoped[1].user_id, branch_member);
    assert_eq!(scoped[1].full_name, "Branch Member");
    assert_eq!(scoped[1].entry_date, d(2));
    assert_eq!(scoped[1].content_html, "member published");

    let global = repo
        .authorized_diary_entries(&AuthorizedEntriesQuery {
            from: d(1),
            to: d(10),
            actor_id: viewer,
            has_global_read: true,
            branch_ids: &empty,
            department_ids: &empty,
            team_ids: &empty,
            is_manager: false,
            limit: 2,
        })
        .await
        .unwrap();
    assert_eq!(global.len(), 2, "limit is applied");
}
