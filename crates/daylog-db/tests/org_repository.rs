use chrono::{Duration, NaiveDate, TimeZone, Utc};
use daylog_db::org::{InstallationSettingsValues, OrgRepository, SyncRunRecord, SyncedUser};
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

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn org_repository_syncs_nusawork_users_units_and_reporting_lines(pool: PgPool) {
    let repo = OrgRepository::new(pool.clone());

    let branch = repo.upsert_unit("branch", "BR-1", "Jakarta").await.unwrap();
    let branch_again = repo
        .upsert_unit("branch", "BR-1", "Jakarta Pusat")
        .await
        .unwrap();
    assert_eq!(branch, branch_again);

    assert!(repo.nusawork_identity_mappings().await.unwrap().is_empty());

    let alice_in = SyncedUser {
        nik: "ORG-001",
        email: "alice@daylog.test",
        full_name: "Alice",
        job_title: Some("Engineer"),
        timezone: "Asia/Jakarta",
        primary_branch_id: Some(branch),
        primary_dept_id: None,
    };
    let alice = repo.upsert_synced_user(&alice_in, "active").await.unwrap();
    repo.link_nusawork_identity(alice, "EXT-ALICE")
        .await
        .unwrap();
    // Linking twice is a no-op (ON CONFLICT DO NOTHING).
    repo.link_nusawork_identity(alice, "EXT-ALICE")
        .await
        .unwrap();

    let bob_in = SyncedUser {
        nik: "ORG-002",
        email: "bob@daylog.test",
        full_name: "Bob",
        job_title: None,
        timezone: "Asia/Jakarta",
        primary_branch_id: None,
        primary_dept_id: None,
    };
    let bob = repo.upsert_synced_user(&bob_in, "inactive").await.unwrap();
    repo.link_nusawork_identity(bob, "EXT-BOB").await.unwrap();

    let mut mappings = repo.nusawork_identity_mappings().await.unwrap();
    mappings.sort();
    assert_eq!(
        mappings,
        vec![
            ("EXT-ALICE".to_string(), alice),
            ("EXT-BOB".to_string(), bob)
        ]
    );

    let renamed = SyncedUser {
        full_name: "Alice Renamed",
        primary_branch_id: None,
        ..alice_in
    };
    repo.update_synced_user(alice, &renamed).await.unwrap();
    let row = sqlx::query!(
        "SELECT full_name, primary_branch_id FROM users WHERE id = $1",
        alice,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.full_name, "Alice Renamed");
    assert_eq!(
        row.primary_branch_id,
        Some(branch),
        "COALESCE keeps existing branch"
    );

    repo.activate_user(bob).await.unwrap();
    assert_eq!(repo.active_user_ids().await.unwrap(), vec![alice, bob]);

    assert_eq!(repo.current_direct_manager_link(bob).await.unwrap(), None);
    repo.open_direct_manager_link(bob, alice).await.unwrap();
    let (rel_id, mgr) = repo
        .current_direct_manager_link(bob)
        .await
        .unwrap()
        .expect("active link");
    assert_eq!(mgr, alice);
    assert_eq!(
        repo.active_subordinate_ids_at(alice, Utc::now() + Duration::seconds(1))
            .await
            .unwrap(),
        vec![bob]
    );
    repo.close_reporting_relationship(rel_id).await.unwrap();
    assert_eq!(repo.current_direct_manager_link(bob).await.unwrap(), None);

    let from = Utc::now() - Duration::days(1);
    let to = Utc::now() + Duration::days(1);
    let delegation = repo.create_delegation(alice, bob, from, to).await.unwrap();
    assert_eq!(delegation.relationship_type, "delegation");
    assert_eq!(delegation.source, "admin_override");
    assert_eq!(delegation.effective_to, Some(to.trunc_subsecs_micro()));
    assert_eq!(
        repo.active_subordinate_ids_at(bob, Utc::now())
            .await
            .unwrap(),
        vec![alice]
    );

    let day = d(2026, 12, 2);
    repo.upsert_leave_record(alice, day, "annual", "approved")
        .await
        .unwrap();
    repo.upsert_leave_record(alice, day, "annual", "approved")
        .await
        .unwrap();
    repo.upsert_leave_record(bob, day, "annual", "pending")
        .await
        .unwrap();
    assert_eq!(
        repo.approved_leave_dates(alice, d(2026, 12, 1), d(2026, 12, 31))
            .await
            .unwrap(),
        vec![day]
    );
    assert!(repo
        .approved_leave_dates(bob, d(2026, 12, 1), d(2026, 12, 31))
        .await
        .unwrap()
        .is_empty());

    let check_in = Utc.with_ymd_and_hms(2026, 12, 3, 1, 0, 0).unwrap();
    repo.upsert_presence_record(alice, d(2026, 12, 3), "present", Some(check_in), None)
        .await
        .unwrap();
    repo.upsert_presence_record(alice, d(2026, 12, 4), "unknown", None, None)
        .await
        .unwrap();
    assert_eq!(
        repo.unknown_presence_dates(alice, d(2026, 12, 1), d(2026, 12, 31))
            .await
            .unwrap(),
        vec![d(2026, 12, 4)]
    );

    assert_eq!(repo.latest_nusawork_sync_status().await.unwrap(), None);
    repo.record_sync_run(&SyncRunRecord {
        trigger_kind: "manual",
        status: "degraded",
        employees_synced: 2,
        employees_deactivated: 1,
        leaves_synced: 3,
        presences_synced: 2,
        error_summary: Some("timeout"),
    })
    .await
    .unwrap();
    assert_eq!(
        repo.latest_nusawork_sync_status().await.unwrap().as_deref(),
        Some("degraded")
    );
    assert_eq!(repo.count_degraded_sync_runs().await.unwrap(), 1);
}

trait TruncMicro {
    fn trunc_subsecs_micro(self) -> Self;
}

impl TruncMicro for chrono::DateTime<Utc> {
    fn trunc_subsecs_micro(self) -> Self {
        use chrono::SubsecRound;
        self.trunc_subsecs(6)
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn org_repository_manages_teams_calendar_and_dashboard_scope(pool: PgPool) {
    let repo = OrgRepository::new(pool.clone());
    let lead = insert_user(&pool, "ORG-010", "Lead").await;
    let member = insert_user(&pool, "ORG-011", "Member").await;

    let team = repo
        .create_team("Platform", "platform", Some("infra"))
        .await
        .unwrap();
    assert_eq!(team.status, "active");
    let updated = repo
        .update_team(team.id, "Platform Core", None)
        .await
        .unwrap();
    assert_eq!(updated.name, "Platform Core");
    assert_eq!(updated.description, None);

    let m1 = repo.add_team_member(team.id, lead, "lead").await.unwrap();
    assert_eq!(m1.team_role, "lead");
    repo.add_team_member(team.id, member, "member")
        .await
        .unwrap();

    let teams = repo.list_user_active_teams(member).await.unwrap();
    assert_eq!(teams.len(), 1);
    assert_eq!(teams[0].id, team.id);

    let scoped = repo.manager_scope_members(lead).await.unwrap();
    let names: Vec<&str> = scoped.iter().map(|m| m.full_name.as_str()).collect();
    assert_eq!(names, vec!["Lead", "Member"]);
    assert!(repo.manager_scope_members(member).await.unwrap().is_empty());

    assert_eq!(repo.remove_team_member(team.id, member).await.unwrap(), 1);
    assert_eq!(repo.remove_team_member(team.id, member).await.unwrap(), 0);

    let archived = repo.archive_team(team.id).await.unwrap();
    assert_eq!(archived.status, "archived");
    assert!(repo.list_user_active_teams(lead).await.unwrap().is_empty());

    let holiday = repo
        .upsert_work_calendar_day(d(2026, 12, 25), true, false, Some("Natal"))
        .await
        .unwrap();
    assert_eq!(holiday.calendar_date, d(2026, 12, 25));
    let again_id = repo
        .upsert_calendar_day_id(d(2026, 12, 25), true, false, Some("Hari Natal"))
        .await
        .unwrap();
    assert_eq!(again_id, holiday.id);
    let range = repo
        .work_calendar_range(d(2026, 12, 1), d(2026, 12, 31))
        .await
        .unwrap();
    assert_eq!(range.len(), 1);
    assert_eq!(range[0].label.as_deref(), Some("Hari Natal"));
    let flags = repo
        .calendar_flags(d(2026, 12, 1), d(2026, 12, 31))
        .await
        .unwrap();
    assert_eq!(flags.len(), 1);
    assert!(flags[0].is_holiday && !flags[0].is_workday);

    sqlx::query!(
        "INSERT INTO diary_entries (user_id, entry_date, status) VALUES ($1, $2, 'draft'), ($1, $3, 'published')",
        member,
        d(2026, 12, 7) as _,
        d(2026, 12, 8) as _,
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut statuses = repo
        .diary_statuses(member, d(2026, 12, 1), d(2026, 12, 31))
        .await
        .unwrap();
    statuses.sort_by_key(|s| s.entry_date);
    assert_eq!(statuses[0].status, "draft");
    assert_eq!(statuses[1].entry_date, d(2026, 12, 8));
    assert_eq!(
        repo.count_draft_entries(d(2026, 12, 1), d(2026, 12, 31))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        repo.count_published_or_locked_entries(d(2026, 12, 1), d(2026, 12, 31))
            .await
            .unwrap(),
        1
    );
    assert!(repo
        .integration_activity_dates(member, d(2026, 12, 1), d(2026, 12, 31))
        .await
        .unwrap()
        .is_empty());
    assert_eq!(repo.count_failed_integration_events().await.unwrap(), 0);
    assert_eq!(repo.count_queued_for_mapping_events().await.unwrap(), 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn org_repository_admin_roles_settings_audit_and_logs(pool: PgPool) {
    let repo = OrgRepository::new(pool.clone());
    let admin = insert_user(&pool, "ORG-020", "Admin").await;

    assert!(!repo.has_active_role(admin, "admin").await.unwrap());
    let role_id = repo
        .upsert_user_role(admin, "admin", "global", None, true)
        .await
        .unwrap();
    assert!(repo.has_active_role(admin, "admin").await.unwrap());
    assert!(repo
        .has_active_role_with_scope(admin, "admin", "global")
        .await
        .unwrap());
    assert!(!repo
        .has_active_role_with_scope(admin, "admin", "branch")
        .await
        .unwrap());
    let revoked_id = repo
        .upsert_user_role(admin, "viewer", "global", None, false)
        .await
        .unwrap();
    assert_ne!(revoked_id, role_id);
    assert!(!repo.has_active_role(admin, "viewer").await.unwrap());

    let values = InstallationSettingsValues {
        organization_name: "Daylog Test".to_string(),
        default_timezone: "Asia/Jakarta".to_string(),
        identity_mode: "nusawork".to_string(),
        google_sso_enabled: true,
        google_allowed_domains: vec!["daylog.test".to_string()],
        local_auth_enabled: true,
        edit_lock_hours_after_day_end: 24,
        work_days: vec![1, 2, 3, 4, 5],
        diary_retention_days: 365,
        audit_log_retention_days: 730,
        ai_daily_quota_per_user: 10,
        settings_json: json!({"k": "v"}),
    };
    let settings_id = repo.upsert_installation_settings(&values).await.unwrap();
    let again = repo.upsert_installation_settings(&values).await.unwrap();
    assert_eq!(settings_id, again);
    let read = repo
        .installation_settings()
        .await
        .unwrap()
        .expect("settings");
    assert_eq!(read.organization_name, "Daylog Test");
    assert_eq!(read.work_days, vec![1, 2, 3, 4, 5]);
    assert_eq!(read.settings_json, json!({"k": "v"}));

    repo.insert_audit_log(
        admin,
        "security",
        "test.action",
        "users",
        Some(admin),
        json!({"x": 1}),
    )
    .await
    .unwrap();
    repo.insert_audit_log(admin, "admin", "test.other", "users", None, json!({}))
        .await
        .unwrap();
    let security = repo
        .audit_logs_by_categories(&["security".to_string()], 50)
        .await
        .unwrap();
    assert_eq!(security.len(), 1);
    assert_eq!(security[0].action, "test.action");
    assert_eq!(security[0].entity_id, Some(admin));
    assert_eq!(security[0].metadata, json!({"x": 1}));
    let both = repo
        .audit_logs_by_categories(&["security".to_string(), "admin".to_string()], 1)
        .await
        .unwrap();
    assert_eq!(both.len(), 1, "limit applies");

    assert!(repo.diary_version_logs(10).await.unwrap().is_empty());
    assert!(repo.integration_event_logs(10).await.unwrap().is_empty());
    assert!(repo.ai_usage_logs(10).await.unwrap().is_empty());

    let entry_id = sqlx::query_scalar!(
        "INSERT INTO diary_entries (user_id, entry_date, content_html, status) VALUES ($1, $2, '<p>hi</p>', 'published') RETURNING id",
        admin,
        d(2026, 12, 9) as _,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        repo.published_diary_content(entry_id)
            .await
            .unwrap()
            .as_deref(),
        Some("<p>hi</p>")
    );
    assert_eq!(
        repo.published_diary_content(Uuid::new_v4()).await.unwrap(),
        None
    );
}
