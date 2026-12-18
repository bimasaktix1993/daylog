use std::collections::HashSet;

use chrono::{Duration, Utc};
use daylog_core::audit::{
    AuditCategory, AuditEventInput, AuditLogWriter, InMemoryAuditSink, REDACTED_VALUE,
};
use daylog_core::rbac::{
    authorize, resolve_active_subordinates, DataScope, DenyReason, DiaryResource, DiaryStatus,
    Operation, ReportingEdge, ResourceTarget, Role, RoleAssignment, ScopeMappingError, Subject,
    UserStatus,
};
use serde_json::json;
use uuid::Uuid;

fn set_of(ids: &[Uuid]) -> HashSet<Uuid> {
    ids.iter().copied().collect()
}

fn published_diary(
    owner_id: Uuid,
    branch_id: Option<Uuid>,
    dept_id: Option<Uuid>,
    team_ids: &[Uuid],
) -> ResourceTarget {
    ResourceTarget::Diary(DiaryResource {
        owner_id,
        owner_branch_id: branch_id,
        owner_dept_id: dept_id,
        owner_team_ids: set_of(team_ids),
        status: DiaryStatus::Published,
    })
}

#[test]
fn scenario_1_multi_team_member_has_union_access_across_active_teams() {
    let user_id = Uuid::new_v4();
    let peer_a = Uuid::new_v4();
    let peer_b = Uuid::new_v4();
    let outsider = Uuid::new_v4();
    let team_a = Uuid::new_v4();
    let team_b = Uuid::new_v4();
    let team_c = Uuid::new_v4();

    let member = Subject {
        user_id,
        status: UserStatus::Active,
        roles: vec![RoleAssignment::new(
            Role::Member,
            DataScope::AssignedTeams(set_of(&[team_a, team_b])),
        )],
        active_team_ids: set_of(&[team_a, team_b]),
        team_peer_read_enabled: true,
        active_subordinate_ids: HashSet::new(),
    };

    assert!(authorize(
        &member,
        Operation::ReadDiary,
        &published_diary(peer_a, None, None, &[team_a])
    )
    .is_ok());
    assert!(authorize(
        &member,
        Operation::ReadDiary,
        &published_diary(peer_b, None, None, &[team_b])
    )
    .is_ok());
    assert!(authorize(
        &member,
        Operation::CommentOrReactDiary,
        &published_diary(peer_b, None, None, &[team_b])
    )
    .is_ok());

    let err = authorize(
        &member,
        Operation::ReadDiary,
        &published_diary(outsider, None, None, &[team_c]),
    )
    .expect_err("outsider team diary must be denied");
    assert_eq!(err.status_code, 403);
}

#[test]
fn scenario_2_manager_sees_cross_department_and_cross_branch_subordinates() {
    let manager_id = Uuid::new_v4();
    let subordinate_id = Uuid::new_v4();
    let branch_medan = Uuid::new_v4();
    let branch_jakarta = Uuid::new_v4();
    let dept_sales = Uuid::new_v4();
    let now = Utc::now();

    let edges = vec![ReportingEdge {
        employee_id: subordinate_id,
        manager_id,
        effective_from: now - Duration::days(30),
        effective_to: None,
    }];

    let subordinates = resolve_active_subordinates(manager_id, &edges, now);
    assert!(subordinates.contains(&subordinate_id));

    let manager = Subject {
        user_id: manager_id,
        status: UserStatus::Active,
        roles: vec![RoleAssignment::new(Role::Manager, DataScope::OrgHierarchy)],
        active_team_ids: HashSet::new(),
        team_peer_read_enabled: false,
        active_subordinate_ids: subordinates,
    };

    // Subordinate is in a completely different branch and department
    let sub_diary = published_diary(subordinate_id, Some(branch_jakarta), Some(dept_sales), &[]);
    assert!(authorize(&manager, Operation::ReadDiary, &sub_diary).is_ok());
    assert!(authorize(&manager, Operation::ExportDiary, &sub_diary).is_ok());
    assert!(authorize(&manager, Operation::UseAiSummaryAndQa, &sub_diary).is_ok());

    // Non-subordinate in Medan branch is still denied
    let unrelated = published_diary(Uuid::new_v4(), Some(branch_medan), None, &[]);
    let err = authorize(&manager, Operation::ReadDiary, &unrelated)
        .expect_err("non-subordinate must be denied");
    assert_eq!(err.status_code, 403);
}

#[test]
fn scenario_3_employee_branch_transfer_switches_viewer_access_immediately() {
    let employee_id = Uuid::new_v4();
    let old_branch = Uuid::new_v4();
    let new_branch = Uuid::new_v4();

    let old_branch_viewer = Subject {
        user_id: Uuid::new_v4(),
        status: UserStatus::Active,
        roles: vec![RoleAssignment::new(
            Role::Viewer,
            DataScope::Branch(old_branch),
        )],
        active_team_ids: HashSet::new(),
        team_peer_read_enabled: false,
        active_subordinate_ids: HashSet::new(),
    };
    let new_branch_viewer = Subject {
        user_id: Uuid::new_v4(),
        status: UserStatus::Active,
        roles: vec![RoleAssignment::new(
            Role::Viewer,
            DataScope::Branch(new_branch),
        )],
        active_team_ids: HashSet::new(),
        team_peer_read_enabled: false,
        active_subordinate_ids: HashSet::new(),
    };

    // After transfer, employee's primary branch is new_branch (same internal user_id)
    let transferred_diary = published_diary(employee_id, Some(new_branch), None, &[]);

    let err = authorize(&old_branch_viewer, Operation::ReadDiary, &transferred_diary)
        .expect_err("old branch viewer must lose access after transfer");
    assert_eq!(err.status_code, 403);

    assert!(authorize(&new_branch_viewer, Operation::ReadDiary, &transferred_diary).is_ok());
}

#[test]
fn scenario_4_manager_change_grants_new_manager_and_revokes_old_manager_br009() {
    let employee_id = Uuid::new_v4();
    let old_manager_id = Uuid::new_v4();
    let new_manager_id = Uuid::new_v4();
    let now = Utc::now();

    let edges = vec![
        ReportingEdge {
            employee_id,
            manager_id: old_manager_id,
            effective_from: now - Duration::days(180),
            effective_to: Some(now - Duration::hours(1)),
        },
        ReportingEdge {
            employee_id,
            manager_id: new_manager_id,
            effective_from: now - Duration::hours(1),
            effective_to: None,
        },
    ];

    let old_mgr = Subject {
        user_id: old_manager_id,
        status: UserStatus::Active,
        roles: vec![RoleAssignment::new(Role::Manager, DataScope::OrgHierarchy)],
        active_team_ids: HashSet::new(),
        team_peer_read_enabled: false,
        active_subordinate_ids: resolve_active_subordinates(old_manager_id, &edges, now),
    };
    let new_mgr = Subject {
        user_id: new_manager_id,
        status: UserStatus::Active,
        roles: vec![RoleAssignment::new(Role::Manager, DataScope::OrgHierarchy)],
        active_team_ids: HashSet::new(),
        team_peer_read_enabled: false,
        active_subordinate_ids: resolve_active_subordinates(new_manager_id, &edges, now),
    };

    // Historical locked diary written while under old manager
    let historical_diary = ResourceTarget::Diary(DiaryResource {
        owner_id: employee_id,
        owner_branch_id: None,
        owner_dept_id: None,
        owner_team_ids: HashSet::new(),
        status: DiaryStatus::Locked,
    });

    let err = authorize(&old_mgr, Operation::ReadDiary, &historical_diary)
        .expect_err("old manager must lose access immediately (BR-009)");
    assert_eq!(err.status_code, 403);

    assert!(authorize(&new_mgr, Operation::ReadDiary, &historical_diary).is_ok());
}

#[test]
fn scenario_5_inactive_user_is_denied_all_access_but_archived_diary_stays_readable() {
    let resigned_user_id = Uuid::new_v4();
    let branch_id = Uuid::new_v4();

    let inactive_actor = Subject {
        user_id: resigned_user_id,
        status: UserStatus::Inactive,
        roles: vec![
            RoleAssignment::new(Role::Member, DataScope::Own),
            RoleAssignment::new(Role::Administrator, DataScope::OrgWide),
        ],
        active_team_ids: HashSet::new(),
        team_peer_read_enabled: true,
        active_subordinate_ids: HashSet::new(),
    };

    let own_diary = published_diary(resigned_user_id, Some(branch_id), None, &[]);
    let err = authorize(&inactive_actor, Operation::ReadDiary, &own_diary)
        .expect_err("inactive user must be denied even on own diary");
    assert_eq!(err.status_code, 403);
    assert_eq!(err.reason, DenyReason::ActorInactive);

    let err_sys = authorize(
        &inactive_actor,
        Operation::ViewSystemAuditLogs,
        &ResourceTarget::System,
    )
    .expect_err("inactive admin must be denied system operations");
    assert_eq!(err_sys.status_code, 403);
    assert_eq!(err_sys.reason, DenyReason::ActorInactive);

    // Authorized branch viewer can still read archived historical diary
    let active_viewer = Subject {
        user_id: Uuid::new_v4(),
        status: UserStatus::Active,
        roles: vec![RoleAssignment::new(
            Role::Viewer,
            DataScope::Branch(branch_id),
        )],
        active_team_ids: HashSet::new(),
        team_peer_read_enabled: false,
        active_subordinate_ids: HashSet::new(),
    };
    assert!(authorize(&active_viewer, Operation::ReadDiary, &own_diary).is_ok());
}

#[test]
fn scenario_6_scoped_viewer_is_strictly_read_only_within_branch_or_department() {
    let branch_medan = Uuid::new_v4();
    let branch_surabaya = Uuid::new_v4();
    let dept_sales = Uuid::new_v4();
    let dept_eng = Uuid::new_v4();

    let medan_viewer = Subject {
        user_id: Uuid::new_v4(),
        status: UserStatus::Active,
        roles: vec![RoleAssignment::new(
            Role::Viewer,
            DataScope::Branch(branch_medan),
        )],
        active_team_ids: HashSet::new(),
        team_peer_read_enabled: false,
        active_subordinate_ids: HashSet::new(),
    };

    let in_scope = published_diary(Uuid::new_v4(), Some(branch_medan), Some(dept_sales), &[]);
    let out_of_scope = published_diary(Uuid::new_v4(), Some(branch_surabaya), Some(dept_eng), &[]);

    assert!(authorize(&medan_viewer, Operation::ReadDiary, &in_scope).is_ok());
    assert!(authorize(&medan_viewer, Operation::UseAiSummaryAndQa, &in_scope).is_ok());

    let err_out = authorize(&medan_viewer, Operation::ReadDiary, &out_of_scope)
        .expect_err("out-of-scope branch must return 403");
    assert_eq!(err_out.status_code, 403);

    let err_write = authorize(&medan_viewer, Operation::UpdateDiary, &in_scope)
        .expect_err("viewer cannot update diary");
    assert_eq!(err_write.status_code, 403);

    let err_comment = authorize(&medan_viewer, Operation::CommentOrReactDiary, &in_scope)
        .expect_err("viewer cannot comment by default");
    assert_eq!(err_comment.status_code, 403);
}

#[test]
fn scenario_7_administrator_cannot_read_diary_content_without_separate_viewer_scope() {
    let admin_id = Uuid::new_v4();
    let employee_id = Uuid::new_v4();
    let branch_id = Uuid::new_v4();

    let admin_only = Subject {
        user_id: admin_id,
        status: UserStatus::Active,
        roles: vec![RoleAssignment::new(Role::Administrator, DataScope::OrgWide)],
        active_team_ids: HashSet::new(),
        team_peer_read_enabled: false,
        active_subordinate_ids: HashSet::new(),
    };

    // Allowed admin operations
    assert!(authorize(
        &admin_only,
        Operation::ManageIntegrations,
        &ResourceTarget::System
    )
    .is_ok());
    assert!(authorize(
        &admin_only,
        Operation::ManageUsersAndTeams,
        &ResourceTarget::System
    )
    .is_ok());
    assert!(authorize(
        &admin_only,
        Operation::ViewSystemAuditLogs,
        &ResourceTarget::System
    )
    .is_ok());
    assert!(authorize(
        &admin_only,
        Operation::ExportComplianceAggregate,
        &ResourceTarget::System
    )
    .is_ok());

    let locked_diary = ResourceTarget::Diary(DiaryResource {
        owner_id: employee_id,
        owner_branch_id: Some(branch_id),
        owner_dept_id: None,
        owner_team_ids: HashSet::new(),
        status: DiaryStatus::Locked,
    });

    // Admin can unlock a locked diary (with audit reason), but CANNOT read, export, or MCP-read its content
    assert!(authorize(&admin_only, Operation::UnlockDiary, &locked_diary).is_ok());

    let err_read = authorize(&admin_only, Operation::ReadDiary, &locked_diary)
        .expect_err("admin must not automatically read employee diary content");
    assert_eq!(err_read.status_code, 403);
    assert_eq!(err_read.reason, DenyReason::AdminCannotReadDiaryContent);

    let err_export = authorize(&admin_only, Operation::ExportDiary, &locked_diary)
        .expect_err("admin must not export employee diary content");
    assert_eq!(err_export.status_code, 403);
    assert_eq!(err_export.reason, DenyReason::AdminCannotReadDiaryContent);

    let err_mcp = authorize(&admin_only, Operation::UseMcpRead, &locked_diary)
        .expect_err("admin must not read employee diary content via MCP");
    assert_eq!(err_mcp.status_code, 403);
    assert_eq!(err_mcp.reason, DenyReason::AdminCannotReadDiaryContent);

    // When explicitly granted a separate Viewer scope, read access succeeds
    let admin_with_viewer = Subject {
        roles: vec![
            RoleAssignment::new(Role::Administrator, DataScope::OrgWide),
            RoleAssignment::new(Role::Viewer, DataScope::Branch(branch_id)),
        ],
        ..admin_only
    };
    assert!(authorize(&admin_with_viewer, Operation::ReadDiary, &locked_diary).is_ok());
    assert!(authorize(&admin_with_viewer, Operation::UseMcpRead, &locked_diary).is_ok());
}

#[test]
fn assigned_teams_viewer_or_manager_in_team_a_can_monitor_assigned_team_b() {
    let team_a = Uuid::new_v4();
    let team_b = Uuid::new_v4();
    let team_b_member = Uuid::new_v4();

    // Viewer is an active member of Team A, but explicitly assigned Viewer scope on Team B
    let viewer = Subject {
        user_id: Uuid::new_v4(),
        status: UserStatus::Active,
        roles: vec![RoleAssignment::new(
            Role::Viewer,
            DataScope::AssignedTeams(set_of(&[team_b])),
        )],
        active_team_ids: set_of(&[team_a]),
        team_peer_read_enabled: false,
        active_subordinate_ids: HashSet::new(),
    };

    let team_b_diary = published_diary(team_b_member, None, None, &[team_b]);
    assert!(
        authorize(&viewer, Operation::ReadDiary, &team_b_diary).is_ok(),
        "Viewer assigned to Team B must read Team B diary even when active member of Team A"
    );

    let manager = Subject {
        user_id: Uuid::new_v4(),
        status: UserStatus::Active,
        roles: vec![RoleAssignment::new(
            Role::Manager,
            DataScope::AssignedTeams(set_of(&[team_b])),
        )],
        active_team_ids: set_of(&[team_a]),
        team_peer_read_enabled: false,
        active_subordinate_ids: HashSet::new(),
    };
    assert!(
        authorize(&manager, Operation::ReadDiary, &team_b_diary).is_ok(),
        "Manager assigned to Team B must read Team B diary even when active member of Team A"
    );
}

#[test]
fn manager_with_own_scope_cannot_read_subordinate_diary() {
    let manager_id = Uuid::new_v4();
    let subordinate_id = Uuid::new_v4();

    let manager_own_only = Subject {
        user_id: manager_id,
        status: UserStatus::Active,
        roles: vec![RoleAssignment::new(Role::Manager, DataScope::Own)],
        active_team_ids: HashSet::new(),
        team_peer_read_enabled: false,
        active_subordinate_ids: set_of(&[subordinate_id]),
    };

    let own_diary = published_diary(manager_id, None, None, &[]);
    let sub_diary = published_diary(subordinate_id, None, None, &[]);

    assert!(authorize(&manager_own_only, Operation::ReadDiary, &own_diary).is_ok());

    let err = authorize(&manager_own_only, Operation::ReadDiary, &sub_diary)
        .expect_err("Manager restricted to DataScope::Own must not read subordinate diary");
    assert_eq!(err.status_code, 403);
    assert_eq!(err.reason, DenyReason::OutOfScope);
}

#[test]
fn draft_diary_is_private_to_owner_and_locked_diary_cannot_be_edited_by_owner() {
    let owner_id = Uuid::new_v4();
    let manager_id = Uuid::new_v4();

    let owner = Subject {
        user_id: owner_id,
        status: UserStatus::Active,
        roles: vec![RoleAssignment::new(Role::Member, DataScope::Own)],
        active_team_ids: HashSet::new(),
        team_peer_read_enabled: false,
        active_subordinate_ids: HashSet::new(),
    };
    let manager = Subject {
        user_id: manager_id,
        status: UserStatus::Active,
        roles: vec![RoleAssignment::new(Role::Manager, DataScope::OrgHierarchy)],
        active_team_ids: HashSet::new(),
        team_peer_read_enabled: false,
        active_subordinate_ids: set_of(&[owner_id]),
    };

    let draft = ResourceTarget::Diary(DiaryResource {
        owner_id,
        owner_branch_id: None,
        owner_dept_id: None,
        owner_team_ids: HashSet::new(),
        status: DiaryStatus::Draft,
    });
    assert!(authorize(&owner, Operation::ReadDiary, &draft).is_ok());
    assert!(authorize(&owner, Operation::UpdateDiary, &draft).is_ok());
    assert!(authorize(&owner, Operation::DeleteDraftDiary, &draft).is_ok());

    let err_mgr_draft = authorize(&manager, Operation::ReadDiary, &draft)
        .expect_err("manager cannot read subordinate draft diary (BR-002)");
    assert_eq!(err_mgr_draft.status_code, 403);
    assert_eq!(err_mgr_draft.reason, DenyReason::DraftIsPrivate);

    let locked = ResourceTarget::Diary(DiaryResource {
        owner_id,
        owner_branch_id: None,
        owner_dept_id: None,
        owner_team_ids: HashSet::new(),
        status: DiaryStatus::Locked,
    });
    let err_locked = authorize(&owner, Operation::UpdateDiary, &locked)
        .expect_err("owner cannot edit locked diary");
    assert_eq!(err_locked.status_code, 403);
    assert_eq!(err_locked.reason, DenyReason::EntryLocked);
}

#[test]
fn db_contract_mappings_match_daylog_db_schema_constraints() {
    // AuditCategory <-> audit_logs.category CHECK constraint
    let categories = [
        (AuditCategory::Security, "security"),
        (AuditCategory::Admin, "admin"),
        (AuditCategory::Diary, "diary"),
        (AuditCategory::Integration, "integration"),
        (AuditCategory::Ai, "ai"),
        (AuditCategory::Mcp, "mcp"),
    ];
    for (cat, db_str) in categories {
        assert_eq!(cat.as_db_str(), db_str);
        assert_eq!(AuditCategory::from_db_str(db_str), Some(cat));
    }
    assert_eq!(AuditCategory::from_db_str("unknown"), None);

    // Role <-> user_roles.role_code CHECK constraint
    for (role, code) in [
        (Role::Member, "member"),
        (Role::Manager, "manager"),
        (Role::Viewer, "viewer"),
        (Role::Administrator, "admin"),
    ] {
        assert_eq!(role.as_db_code(), code);
        assert_eq!(Role::from_db_code(code), Some(role));
    }

    // DataScope <-> user_roles.scope_type CHECK constraint
    let target = Uuid::new_v4();
    assert_eq!(DataScope::Own.db_scope_type(), "self");
    assert_eq!(DataScope::from_db_scope("self", None), Ok(DataScope::Own));
    assert_eq!(DataScope::OrgWide.db_scope_type(), "global");
    assert_eq!(
        DataScope::from_db_scope("global", None),
        Ok(DataScope::OrgWide)
    );
    assert_eq!(DataScope::Branch(target).db_scope_type(), "branch");
    assert_eq!(
        DataScope::from_db_scope("branch", Some(target)),
        Ok(DataScope::Branch(target))
    );
    assert_eq!(
        DataScope::from_db_scope("branch", None),
        Err(ScopeMappingError::MissingTargetId("branch"))
    );
    assert_eq!(DataScope::Department(target).db_scope_type(), "department");
    assert_eq!(
        DataScope::from_db_scope("department", Some(target)),
        Ok(DataScope::Department(target))
    );
    assert_eq!(DataScope::OrgHierarchy.db_scope_type(), "division");
    assert_eq!(
        DataScope::from_db_scope("division", None),
        Ok(DataScope::OrgHierarchy)
    );
    assert_eq!(DataScope::DirectTeam.db_scope_type(), "team");
    assert_eq!(
        DataScope::from_db_scope("team", None),
        Ok(DataScope::DirectTeam)
    );
    assert_eq!(
        DataScope::from_db_scope("team", Some(target)),
        Ok(DataScope::AssignedTeams(set_of(&[target])))
    );
}

#[test]
fn audit_log_writer_redacts_sensitive_fields_and_preserves_operational_metadata() {
    let sink = InMemoryAuditSink::new();
    let writer = AuditLogWriter::new(sink);
    let actor_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    let recorded = writer
        .record(AuditEventInput {
            actor_user_id: Some(actor_id),
            category: AuditCategory::Security,
            action: "auth.login_failed".to_string(),
            entity_type: "users".to_string(),
            entity_id: Some(target_id),
            ip_address: Some("10.0.0.15".to_string()),
            user_agent: Some("daylog-web/1.0".to_string()),
            metadata: json!({
                "reason": "invalid_credentials",
                "password": "SuperSecretPassword123!",
                "access_token": "eyJhbGciOiJIUzI1NiJ9.secret.sig",
                "webhook_secret": "whsec_live_987654",
                "nested": {
                    "api_key": "sk-live-1234567890",
                    "authorization": "Bearer secret-jwt-token",
                    "safe_flag": true
                },
                "items": [
                    { "token": "ghp_1234567890abcdef" },
                    { "note": "Authorization: Bearer abcdef123456" }
                ]
            }),
        })
        .expect("append sanitized audit event");

    assert_eq!(recorded.category.as_db_str(), "security");
    assert_eq!(recorded.metadata["reason"], "invalid_credentials");
    assert_eq!(recorded.metadata["password"], REDACTED_VALUE);
    assert_eq!(recorded.metadata["access_token"], REDACTED_VALUE);
    assert_eq!(recorded.metadata["webhook_secret"], REDACTED_VALUE);
    assert_eq!(recorded.metadata["nested"]["api_key"], REDACTED_VALUE);
    assert_eq!(recorded.metadata["nested"]["authorization"], REDACTED_VALUE);
    assert_eq!(recorded.metadata["nested"]["safe_flag"], true);
    assert_eq!(recorded.metadata["items"][0]["token"], REDACTED_VALUE);
    assert_eq!(recorded.metadata["items"][1]["note"], REDACTED_VALUE);

    let stored = writer.sink().events();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0], recorded);
}
