use chrono::NaiveDate;
use daylog_db::search::{NewEmbeddingChunk, SearchFilter, SearchRepository};
use sqlx::PgPool;
use uuid::Uuid;

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
}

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

async fn insert_org_unit(pool: &PgPool, external_id: &str, unit_type: &str) -> Uuid {
    sqlx::query_scalar!(
        "INSERT INTO organizational_units (external_id, name, type) VALUES ($1, $1, $2) RETURNING id",
        external_id,
        unit_type,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn insert_entry(
    pool: &PgPool,
    user_id: Uuid,
    entry_date: NaiveDate,
    status: &str,
    content_html: &str,
) -> Uuid {
    sqlx::query_scalar!(
        "INSERT INTO diary_entries (user_id, entry_date, content_html, status) VALUES ($1, $2, $3, $4) RETURNING id",
        user_id,
        entry_date as _,
        content_html,
        status,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn insert_activity(
    pool: &PgPool,
    source_id: Uuid,
    external_id: &str,
    user_id: Uuid,
    activity_date: NaiveDate,
    title: &str,
    is_deleted: bool,
) {
    sqlx::query!(
        r#"
        INSERT INTO activity_items (
            integration_source_id, external_id, user_id, activity_type, title,
            activity_date, activity_timestamp, source_updated_at, is_deleted
        )
        VALUES ($1, $2, $3, 'commit', $4, $5, NOW(), NOW(), $6)
        "#,
        source_id,
        external_id,
        user_id,
        title,
        activity_date as _,
        is_deleted,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn base_filter(self_user_id: Uuid) -> SearchFilter<'static> {
    SearchFilter {
        self_user_id,
        allow_global: false,
        subordinate_ids: &[],
        branch_ids: &[],
        dept_ids: &[],
        team_ids: &[],
        employee_id: None,
        date_from: None,
        date_to: None,
        branch_id: None,
        dept_id: None,
        team_id: None,
        tag: None,
        source_slug: None,
        keyword: None,
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn search_repository_loads_subject_inputs(pool: PgPool) {
    let repo = SearchRepository::new(pool.clone());
    let branch = insert_org_unit(&pool, "BR-SRC", "branch").await;
    let alice = insert_user(&pool, "SRC-001", "Alice").await;
    let boss = insert_user(&pool, "SRC-002", "Boss").await;

    assert_eq!(
        repo.user_status(alice).await.unwrap().as_deref(),
        Some("active")
    );
    assert_eq!(repo.user_status(Uuid::new_v4()).await.unwrap(), None);
    assert!(repo.active_roles(alice).await.unwrap().is_empty());
    assert!(repo.active_team_ids(alice).await.unwrap().is_empty());
    assert!(repo.reporting_edges().await.unwrap().is_empty());
    assert_eq!(
        repo.user_org_units(alice).await.unwrap(),
        Some((None, None))
    );
    assert_eq!(repo.user_org_units(Uuid::new_v4()).await.unwrap(), None);

    sqlx::query!(
        "INSERT INTO user_roles (user_id, role_code, scope_type, scope_target_id) VALUES ($1, 'manager', 'branch', $2)",
        alice,
        branch,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO user_roles (user_id, role_code, scope_type, revoked_at) VALUES ($1, 'viewer', 'global', NOW())",
        alice,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        repo.active_roles(alice).await.unwrap(),
        vec![("manager".to_string(), "branch".to_string(), Some(branch))]
    );

    let team =
        sqlx::query_scalar!("INSERT INTO teams (name, slug) VALUES ('Ops', 'ops') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query!(
        "INSERT INTO team_memberships (team_id, user_id) VALUES ($1, $2)",
        team,
        alice,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(repo.active_team_ids(alice).await.unwrap(), vec![team]);

    sqlx::query!(
        "INSERT INTO reporting_relationships (employee_id, manager_id) VALUES ($1, $2)",
        alice,
        boss,
    )
    .execute(&pool)
    .await
    .unwrap();
    let edges = repo.reporting_edges().await.unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!((edges[0].employee_id, edges[0].manager_id), (alice, boss));

    sqlx::query!(
        "UPDATE users SET primary_branch_id = $2 WHERE id = $1",
        alice,
        branch,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        repo.user_org_units(alice).await.unwrap(),
        Some((Some(branch), None))
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn search_repository_filters_entries_with_rbac_scope(pool: PgPool) {
    let repo = SearchRepository::new(pool.clone());
    let branch = insert_org_unit(&pool, "BR-FTS", "branch").await;
    let alice = insert_user(&pool, "FTS-001", "Alice").await;
    let bob = insert_user(&pool, "FTS-002", "Bob").await;
    let carol = insert_user(&pool, "FTS-003", "Carol").await;
    sqlx::query!(
        "UPDATE users SET primary_branch_id = $2 WHERE id = $1",
        bob,
        branch,
    )
    .execute(&pool)
    .await
    .unwrap();

    let alice_draft = insert_entry(&pool, alice, day(1), "draft", "<p>alpha private</p>").await;
    let bob_pub = insert_entry(
        &pool,
        bob,
        day(2),
        "published",
        "<p>deploy alpha service</p>",
    )
    .await;
    let bob_draft = insert_entry(&pool, bob, day(3), "draft", "<p>alpha secret</p>").await;
    let carol_pub = insert_entry(&pool, carol, day(4), "locked", "<p>beta rollout</p>").await;

    // Only own entries (including own drafts) without any scope.
    let own = base_filter(alice);
    assert_eq!(repo.count_entries(&own).await.unwrap(), 1);
    let hits = repo.search_entries(&own, 20, 0).await.unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, alice_draft);
    assert_eq!(hits[0].user_id, alice);
    assert_eq!(hits[0].entry_date, day(1));
    assert_eq!(hits[0].snippet, "<p>alpha private</p>");

    // Branch scope adds Bob's published entry but never his draft.
    let branches = [branch];
    let scoped = SearchFilter {
        branch_ids: &branches,
        ..base_filter(alice)
    };
    assert_eq!(repo.count_entries(&scoped).await.unwrap(), 2);
    let ids: Vec<Uuid> = repo
        .search_entries(&scoped, 20, 0)
        .await
        .unwrap()
        .into_iter()
        .map(|h| h.id)
        .collect();
    assert_eq!(ids, vec![bob_pub, alice_draft]);
    assert!(!ids.contains(&bob_draft));

    // Global scope, newest first, paginated.
    let global = SearchFilter {
        allow_global: true,
        ..base_filter(alice)
    };
    assert_eq!(repo.count_entries(&global).await.unwrap(), 3);
    let page1: Vec<Uuid> = repo
        .search_entries(&global, 2, 0)
        .await
        .unwrap()
        .into_iter()
        .map(|h| h.id)
        .collect();
    assert_eq!(page1, vec![carol_pub, bob_pub]);
    let page2: Vec<Uuid> = repo
        .search_entries(&global, 2, 2)
        .await
        .unwrap()
        .into_iter()
        .map(|h| h.id)
        .collect();
    assert_eq!(page2, vec![alice_draft]);

    // Subordinate scope.
    let subs = [carol];
    let hierarchy = SearchFilter {
        subordinate_ids: &subs,
        ..base_filter(alice)
    };
    assert_eq!(repo.count_entries(&hierarchy).await.unwrap(), 2);

    // Keyword match produces a ts_headline snippet.
    let keyword = SearchFilter {
        keyword: Some("deploy"),
        ..global.clone()
    };
    assert_eq!(repo.count_entries(&keyword).await.unwrap(), 1);
    let hits = repo.search_entries(&keyword, 20, 0).await.unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, bob_pub);
    assert!(
        hits[0].snippet.contains("<b>deploy</b>"),
        "{}",
        hits[0].snippet
    );

    // Keyword also matches comments.
    sqlx::query!(
        "INSERT INTO comments (diary_entry_id, author_id, body) VALUES ($1, $2, 'needs gamma review')",
        carol_pub,
        alice,
    )
    .execute(&pool)
    .await
    .unwrap();
    let by_comment = SearchFilter {
        keyword: Some("gamma"),
        ..global.clone()
    };
    let ids: Vec<Uuid> = repo
        .search_entries(&by_comment, 20, 0)
        .await
        .unwrap()
        .into_iter()
        .map(|h| h.id)
        .collect();
    assert_eq!(ids, vec![carol_pub]);

    // Explicit filters: employee, date range, branch, tag.
    let by_employee = SearchFilter {
        employee_id: Some(carol),
        ..global.clone()
    };
    assert_eq!(repo.count_entries(&by_employee).await.unwrap(), 1);
    let by_dates = SearchFilter {
        date_from: Some(day(2)),
        date_to: Some(day(3)),
        ..global.clone()
    };
    assert_eq!(repo.count_entries(&by_dates).await.unwrap(), 1);
    let by_branch = SearchFilter {
        branch_id: Some(branch),
        ..global.clone()
    };
    assert_eq!(repo.count_entries(&by_branch).await.unwrap(), 1);
    let by_dept = SearchFilter {
        dept_id: Some(Uuid::new_v4()),
        ..global.clone()
    };
    assert_eq!(repo.count_entries(&by_dept).await.unwrap(), 0);

    sqlx::query!(
        "INSERT INTO tags (diary_entry_id, author_id, tag_name) VALUES ($1, $2, 'release')",
        carol_pub,
        carol,
    )
    .execute(&pool)
    .await
    .unwrap();
    let by_tag = SearchFilter {
        tag: Some("release"),
        ..global.clone()
    };
    let ids: Vec<Uuid> = repo
        .search_entries(&by_tag, 20, 0)
        .await
        .unwrap()
        .into_iter()
        .map(|h| h.id)
        .collect();
    assert_eq!(ids, vec![carol_pub]);

    // Team filter.
    let team = sqlx::query_scalar!("INSERT INTO teams (name, slug) VALUES ('T', 't') RETURNING id")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query!(
        "INSERT INTO team_memberships (team_id, user_id) VALUES ($1, $2)",
        team,
        bob,
    )
    .execute(&pool)
    .await
    .unwrap();
    let by_team = SearchFilter {
        team_id: Some(team),
        ..global.clone()
    };
    assert_eq!(repo.count_entries(&by_team).await.unwrap(), 1);
    let teams = [team];
    let team_scope = SearchFilter {
        team_ids: &teams,
        ..base_filter(carol)
    };
    assert_eq!(repo.count_entries(&team_scope).await.unwrap(), 2);

    // Integration source filter.
    let source = sqlx::query_scalar!(
        "INSERT INTO integration_sources (slug, name) VALUES ('gitlab', 'GitLab') RETURNING id"
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    insert_activity(&pool, source, "ext-1", bob, day(2), "merge request", false).await;
    insert_activity(&pool, source, "ext-2", carol, day(4), "hidden thing", true).await;
    let by_source = SearchFilter {
        source_slug: Some("gitlab"),
        ..global.clone()
    };
    let ids: Vec<Uuid> = repo
        .search_entries(&by_source, 20, 0)
        .await
        .unwrap()
        .into_iter()
        .map(|h| h.id)
        .collect();
    assert_eq!(ids, vec![bob_pub]);
    let by_activity_kw = SearchFilter {
        keyword: Some("merge"),
        ..global
    };
    assert_eq!(repo.count_entries(&by_activity_kw).await.unwrap(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn search_repository_reads_history_inputs(pool: PgPool) {
    let repo = SearchRepository::new(pool.clone());
    let alice = insert_user(&pool, "HIS-001", "Alice").await;
    let bob = insert_user(&pool, "HIS-002", "Bob").await;

    assert!(repo
        .diary_days(alice, day(1), day(7))
        .await
        .unwrap()
        .is_empty());
    assert!(repo
        .approved_leave_days(alice, day(1), day(7))
        .await
        .unwrap()
        .is_empty());
    assert!(repo.holidays(day(1), day(7)).await.unwrap().is_empty());
    assert!(repo
        .activity_day_counts(alice, day(1), day(7))
        .await
        .unwrap()
        .is_empty());

    let e1 = insert_entry(&pool, alice, day(2), "published", "").await;
    insert_entry(&pool, alice, day(9), "published", "").await;
    insert_entry(&pool, bob, day(2), "published", "").await;
    let days = repo.diary_days(alice, day(1), day(7)).await.unwrap();
    assert_eq!(days.len(), 1);
    assert_eq!(days[0].id, e1);
    assert_eq!(days[0].entry_date, day(2));
    assert_eq!(days[0].status, "published");

    for (d, status) in [(3, "approved"), (4, "pending")] {
        sqlx::query!(
            "INSERT INTO leave_records (user_id, leave_date, leave_type, status) VALUES ($1, $2, 'annual', $3)",
            alice,
            day(d) as _,
            status,
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    let leaves = repo
        .approved_leave_days(alice, day(1), day(7))
        .await
        .unwrap();
    assert_eq!(leaves.len(), 1);
    assert_eq!(leaves[0].leave_date, day(3));
    assert_eq!(leaves[0].leave_type, "annual");

    for (d, holiday) in [(5, true), (6, false), (25, true)] {
        sqlx::query!(
            "INSERT INTO work_calendars (calendar_date, is_holiday) VALUES ($1, $2)",
            day(d) as _,
            holiday,
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    assert_eq!(repo.holidays(day(1), day(7)).await.unwrap(), vec![day(5)]);

    let source = sqlx::query_scalar!(
        "INSERT INTO integration_sources (slug, name) VALUES ('jira', 'Jira') RETURNING id"
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    insert_activity(&pool, source, "a", alice, day(6), "one", false).await;
    insert_activity(&pool, source, "b", alice, day(6), "two", false).await;
    insert_activity(&pool, source, "c", alice, day(6), "gone", true).await;
    insert_activity(&pool, source, "d", bob, day(6), "other", false).await;
    let counts = repo
        .activity_day_counts(alice, day(1), day(7))
        .await
        .unwrap();
    assert_eq!(counts.len(), 1);
    assert_eq!(counts[0].activity_date, day(6));
    assert_eq!(counts[0].cnt, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn search_repository_stores_and_reads_embedding_chunks(pool: PgPool) {
    let repo = SearchRepository::new(pool.clone());
    let alice = insert_user(&pool, "EMB-001", "Alice").await;
    let bob = insert_user(&pool, "EMB-002", "Bob").await;
    let entry = insert_entry(&pool, alice, day(10), "published", "").await;
    let bob_entry = insert_entry(&pool, bob, day(11), "published", "").await;

    assert!(repo
        .embedding_candidates(&[alice])
        .await
        .unwrap()
        .is_empty());

    let affected = repo
        .insert_embedding_chunk(NewEmbeddingChunk {
            id: Uuid::new_v4(),
            diary_entry_id: entry,
            owner_id: alice,
            entry_date: day(10),
            chunk_text: "alpha chunk",
            model_name: "test-model",
            embedding: &[0.5, -1.0, 2.0],
        })
        .await
        .unwrap();
    assert_eq!(affected, 1);
    repo.insert_embedding_chunk(NewEmbeddingChunk {
        id: Uuid::new_v4(),
        diary_entry_id: bob_entry,
        owner_id: bob,
        entry_date: day(11),
        chunk_text: "bob chunk",
        model_name: "test-model",
        embedding: &[1.0],
    })
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO diary_embedding_chunks (id, diary_entry_id, owner_id, entry_date, chunk_text, model_name)
        VALUES ($1, $2, $3, $4, 'no vector', 'test-model')
        "#,
        Uuid::new_v4(),
        entry,
        alice,
        day(12) as _,
    )
    .execute(&pool)
    .await
    .unwrap();

    let rows = repo.embedding_candidates(&[alice]).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].diary_entry_id, entry);
    assert_eq!(rows[0].owner_id, alice);
    assert_eq!(rows[0].entry_date, day(10));
    assert_eq!(rows[0].chunk_text, "alpha chunk");
    assert_eq!(rows[0].embedding_vector, vec![0.5, -1.0, 2.0]);

    let both = repo.embedding_candidates(&[alice, bob]).await.unwrap();
    let dates: Vec<NaiveDate> = both.iter().map(|r| r.entry_date).collect();
    assert_eq!(dates, vec![day(11), day(10)]);
}
