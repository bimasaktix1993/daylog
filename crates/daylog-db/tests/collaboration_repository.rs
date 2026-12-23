use chrono::NaiveDate;
use daylog_db::collaboration::{CollaborationRepository, NewAttachment};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

async fn insert_user(pool: &PgPool, nik: &str, email: &str, name: &str) -> Uuid {
    sqlx::query_scalar!(
        "INSERT INTO users (nik, email, full_name) VALUES ($1, $2, $3) RETURNING id",
        nik,
        email,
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

async fn insert_entry(pool: &PgPool, user_id: Uuid, entry_date: NaiveDate, status: &str) -> Uuid {
    sqlx::query_scalar!(
        "INSERT INTO diary_entries (user_id, entry_date, content_html, status) VALUES ($1, $2, '<p>x</p>', $3) RETURNING id",
        user_id,
        entry_date as _,
        status,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn collaboration_repository_loads_rbac_inputs(pool: PgPool) {
    let repo = CollaborationRepository::new(pool.clone());
    let branch = insert_org_unit(&pool, "BR-COL", "branch").await;
    let dept = insert_org_unit(&pool, "DP-COL", "department").await;
    let alice = insert_user(&pool, "COL-001", "alice@daylog.test", "Alice").await;
    let boss = insert_user(&pool, "COL-002", "boss@daylog.test", "Boss").await;

    assert_eq!(
        repo.user_status(alice).await.unwrap().as_deref(),
        Some("active")
    );
    assert_eq!(repo.user_status(Uuid::new_v4()).await.unwrap(), None);
    assert!(repo.active_roles(alice).await.unwrap().is_empty());
    assert!(repo.active_team_ids(alice).await.unwrap().is_empty());
    assert!(repo.reporting_edges().await.unwrap().is_empty());

    sqlx::query!(
        "INSERT INTO user_roles (user_id, role_code, scope_type, scope_target_id) VALUES ($1, 'manager', 'branch', $2)",
        alice,
        branch,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO user_roles (user_id, role_code, scope_type, is_active) VALUES ($1, 'viewer', 'global', FALSE)",
        alice,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        repo.active_roles(alice).await.unwrap(),
        vec![("manager".to_string(), "branch".to_string(), Some(branch))]
    );

    let active_team =
        sqlx::query_scalar!("INSERT INTO teams (name, slug) VALUES ('Core', 'core') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
    let archived_team = sqlx::query_scalar!(
        "INSERT INTO teams (name, slug, status) VALUES ('Old', 'old', 'archived') RETURNING id"
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    for team in [active_team, archived_team] {
        sqlx::query!(
            "INSERT INTO team_memberships (team_id, user_id) VALUES ($1, $2)",
            team,
            alice,
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    assert_eq!(
        repo.active_team_ids(alice).await.unwrap(),
        vec![active_team]
    );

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
    assert_eq!(edges[0].employee_id, alice);
    assert_eq!(edges[0].manager_id, boss);
    assert!(edges[0].effective_to.is_none());

    sqlx::query!(
        "UPDATE users SET primary_branch_id = $2, primary_dept_id = $3 WHERE id = $1",
        alice,
        branch,
        dept,
    )
    .execute(&pool)
    .await
    .unwrap();
    let entry = insert_entry(
        &pool,
        alice,
        NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
        "published",
    )
    .await;
    let access = repo.diary_access(entry).await.unwrap().unwrap();
    assert_eq!(access.user_id, alice);
    assert_eq!(access.status, "published");
    assert_eq!(access.primary_branch_id, Some(branch));
    assert_eq!(access.primary_dept_id, Some(dept));
    assert!(repo.diary_access(Uuid::new_v4()).await.unwrap().is_none());

    assert_eq!(repo.user_primary_dept_id(alice).await.unwrap(), Some(dept));
    assert_eq!(repo.user_primary_dept_id(boss).await.unwrap(), None);
    assert_eq!(
        repo.user_primary_dept_id(Uuid::new_v4()).await.unwrap(),
        None
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn collaboration_repository_manages_department_templates(pool: PgPool) {
    let repo = CollaborationRepository::new(pool.clone());
    let dept = insert_org_unit(&pool, "DP-TPL", "department").await;
    let author = insert_user(&pool, "TPL-001", "tpl@daylog.test", "Author").await;

    assert!(repo
        .default_template_for_org_unit(dept)
        .await
        .unwrap()
        .is_none());

    let mut tx = pool.begin().await.unwrap();
    assert_eq!(
        CollaborationRepository::clear_default_templates(&mut tx, dept)
            .await
            .unwrap(),
        0
    );
    let first = CollaborationRepository::insert_template(
        &mut tx,
        dept,
        "Daily",
        json!({"sections": ["done"]}),
        true,
        Some(author),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(first.org_unit_id, dept);
    assert_eq!(first.name, "Daily");
    assert_eq!(first.schema_json, json!({"sections": ["done"]}));
    assert!(first.is_default);
    assert!(first.is_active);
    assert_eq!(first.created_by, Some(author));

    let mut tx = pool.begin().await.unwrap();
    assert_eq!(
        CollaborationRepository::clear_default_templates(&mut tx, dept)
            .await
            .unwrap(),
        1
    );
    let second =
        CollaborationRepository::insert_template(&mut tx, dept, "Weekly", json!({}), true, None)
            .await
            .unwrap();
    tx.commit().await.unwrap();

    let listed = repo.list_active_templates(dept).await.unwrap();
    let ids: Vec<Uuid> = listed.iter().map(|t| t.id).collect();
    assert_eq!(ids, vec![second.id, first.id]);
    assert!(!listed[1].is_default);
    assert_eq!(
        repo.default_template_for_org_unit(dept)
            .await
            .unwrap()
            .map(|t| t.id),
        Some(second.id)
    );

    let mut tx = pool.begin().await.unwrap();
    let found = CollaborationRepository::find_active_template(&mut tx, first.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.name, "Daily");
    assert!(
        CollaborationRepository::find_active_template(&mut tx, Uuid::new_v4())
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        CollaborationRepository::clear_other_default_templates(&mut tx, dept, first.id)
            .await
            .unwrap(),
        1
    );
    let updated = CollaborationRepository::update_template(
        &mut tx,
        first.id,
        "Daily v2",
        json!({"v": 2}),
        true,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(updated.id, first.id);
    assert_eq!(updated.name, "Daily v2");
    assert_eq!(updated.schema_json, json!({"v": 2}));
    assert!(updated.is_default);
    assert_eq!(
        repo.default_template_for_org_unit(dept)
            .await
            .unwrap()
            .map(|t| t.id),
        Some(first.id)
    );

    assert_eq!(repo.deactivate_template(first.id).await.unwrap(), 1);
    assert_eq!(repo.deactivate_template(first.id).await.unwrap(), 0);
    let remaining: Vec<Uuid> = repo
        .list_active_templates(dept)
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(remaining, vec![second.id]);
    assert!(repo
        .default_template_for_org_unit(dept)
        .await
        .unwrap()
        .is_some());
}

#[sqlx::test(migrations = "./migrations")]
async fn collaboration_repository_stores_attachments(pool: PgPool) {
    let repo = CollaborationRepository::new(pool.clone());
    let owner = insert_user(&pool, "ATT-001", "att@daylog.test", "Owner").await;
    let entry = insert_entry(
        &pool,
        owner,
        NaiveDate::from_ymd_opt(2026, 12, 2).unwrap(),
        "draft",
    )
    .await;

    assert_eq!(repo.attachment_total_bytes(entry).await.unwrap(), 0);

    let id = Uuid::new_v4();
    let attachment = repo
        .insert_attachment(NewAttachment {
            id,
            diary_entry_id: entry,
            uploaded_by: owner,
            file_name: "notes.txt",
            file_key: "diaries/x/notes.txt",
            mime_type: "text/plain",
            size_bytes: 42,
        })
        .await
        .unwrap();
    assert_eq!(attachment.id, id);
    assert_eq!(attachment.diary_entry_id, entry);
    assert_eq!(attachment.uploaded_by, owner);
    assert_eq!(attachment.file_name, "notes.txt");
    assert_eq!(attachment.file_key, "diaries/x/notes.txt");
    assert_eq!(attachment.mime_type, "text/plain");
    assert_eq!(attachment.size_bytes, 42);

    repo.insert_attachment(NewAttachment {
        id: Uuid::new_v4(),
        diary_entry_id: entry,
        uploaded_by: owner,
        file_name: "b.pdf",
        file_key: "diaries/x/b.pdf",
        mime_type: "application/pdf",
        size_bytes: 8,
    })
    .await
    .unwrap();
    assert_eq!(repo.attachment_total_bytes(entry).await.unwrap(), 50);

    let fetched = repo.attachment_by_id(id).await.unwrap().unwrap();
    assert_eq!(fetched.file_key, "diaries/x/notes.txt");
    assert_eq!(fetched.created_at, attachment.created_at);
    assert!(repo
        .attachment_by_id(Uuid::new_v4())
        .await
        .unwrap()
        .is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn collaboration_repository_handles_social_features(pool: PgPool) {
    let repo = CollaborationRepository::new(pool.clone());
    let owner = insert_user(&pool, "SOC-001", "owner@daylog.test", "Owner").await;
    let peer = insert_user(&pool, "Soc-002", "Peer.One@daylog.test", "Peer").await;
    let gone = insert_user(&pool, "SOC-003", "gone@daylog.test", "Gone").await;
    sqlx::query!("UPDATE users SET status = 'inactive' WHERE id = $1", gone)
        .execute(&pool)
        .await
        .unwrap();
    let entry = insert_entry(
        &pool,
        owner,
        NaiveDate::from_ymd_opt(2026, 12, 3).unwrap(),
        "published",
    )
    .await;

    // Tags: upsert is idempotent per (entry, name), list is name-ordered.
    let t1 = repo.upsert_tag(entry, owner, "rust").await.unwrap();
    let t1_again = repo.upsert_tag(entry, peer, "rust").await.unwrap();
    assert_eq!(t1.id, t1_again.id);
    assert_eq!(t1_again.author_id, owner);
    repo.upsert_tag(entry, owner, "api").await.unwrap();
    let names: Vec<String> = repo
        .list_tags(entry)
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.tag_name)
        .collect();
    assert_eq!(names, vec!["api", "rust"]);
    assert_eq!(repo.delete_tag(entry, "rust").await.unwrap(), 1);
    assert_eq!(repo.delete_tag(entry, "rust").await.unwrap(), 0);
    assert_eq!(repo.list_tags(entry).await.unwrap().len(), 1);

    // Comments.
    let c1 = repo.insert_comment(entry, peer, "first").await.unwrap();
    let c2 = repo.insert_comment(entry, owner, "second").await.unwrap();
    assert_eq!(c1.diary_entry_id, entry);
    assert_eq!(c1.author_id, peer);
    assert_eq!(c1.body, "first");
    let comment_ids: Vec<Uuid> = repo
        .list_comments(entry)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(comment_ids, vec![c1.id, c2.id]);

    // Mention handle lookup: NIK, full email or email local part, active users only.
    assert_eq!(
        repo.find_active_user_by_handle("soc-002").await.unwrap(),
        Some(peer)
    );
    assert_eq!(
        repo.find_active_user_by_handle("peer.one@daylog.test")
            .await
            .unwrap(),
        Some(peer)
    );
    assert_eq!(
        repo.find_active_user_by_handle("peer.one").await.unwrap(),
        Some(peer)
    );
    assert_eq!(repo.find_active_user_by_handle("gone").await.unwrap(), None);
    assert_eq!(
        repo.find_active_user_by_handle("nobody").await.unwrap(),
        None
    );

    assert!(repo.list_mention_events(entry).await.unwrap().is_empty());
    repo.insert_mention_event(entry, Some(c1.id), owner, peer)
        .await
        .unwrap();
    repo.insert_mention_event(entry, None, peer, owner)
        .await
        .unwrap();
    let events = repo.list_mention_events(entry).await.unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].comment_id, Some(c1.id));
    assert_eq!(events[0].actor_id, owner);
    assert_eq!(events[0].mentioned_user_id, peer);
    assert_eq!(events[0].status, "pending");
    assert_eq!(events[1].comment_id, None);

    // Reactions: upsert per (entry, author, emoji).
    let r1 = repo.upsert_reaction(entry, peer, "🎉").await.unwrap();
    let r1_again = repo.upsert_reaction(entry, peer, "🎉").await.unwrap();
    assert_eq!(r1.id, r1_again.id);
    let r2 = repo.upsert_reaction(entry, owner, "🎉").await.unwrap();
    let reaction_ids: Vec<Uuid> = repo
        .list_reactions(entry)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(reaction_ids, vec![r1.id, r2.id]);
    assert_eq!(repo.delete_reaction(entry, peer, "🎉").await.unwrap(), 1);
    assert_eq!(repo.delete_reaction(entry, peer, "🎉").await.unwrap(), 0);
    let left = repo.list_reactions(entry).await.unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].author_id, owner);
    assert_eq!(left[0].emoji, "🎉");
}
