use std::collections::HashSet;

use daylog_core::rbac::{
    DataScope, DiaryResource, DiaryStatus, Operation, Role, RoleAssignment, Subject, UserStatus,
};
use daylog_core::security::{
    build_production_csp_header, enforce_idor_guard, pre_filter_authorized_diaries,
    sanitize_rich_text_html, validate_csrf_request, CsrfError,
};
use uuid::Uuid;

fn make_subject(user_id: Uuid, roles: Vec<RoleAssignment>) -> Subject {
    Subject {
        user_id,
        status: UserStatus::Active,
        roles,
        active_team_ids: HashSet::new(),
        team_peer_read_enabled: false,
        active_subordinate_ids: HashSet::new(),
    }
}

#[test]
fn xss_sanitizer_strips_scripts_event_handlers_and_javascript_urls() {
    let dirty = r#"<p>Update <strong>sprint</strong></p><script>alert('xss')</script><img src="x" onerror="fetch('https://evil.test')" /><a href="javascript:alert(1)" onclick="steal()">klik</a><a href="https://daylog.internal/docs">dokumen</a><iframe src="https://evil.test"></iframe>"#;

    let clean = sanitize_rich_text_html(dirty);

    assert!(clean.contains("<p>Update <strong>sprint</strong></p>"));
    assert!(clean.contains(r#"<a href="https://daylog.internal/docs">dokumen</a>"#));
    assert!(!clean.to_lowercase().contains("<script"));
    assert!(!clean.to_lowercase().contains("<iframe"));
    assert!(!clean.to_lowercase().contains("onerror"));
    assert!(!clean.to_lowercase().contains("onclick"));
    assert!(!clean.to_lowercase().contains("javascript:"));
}

#[test]
fn csrf_validator_rejects_cross_origin_and_mismatched_tokens() {
    let allowed = ["https://daylog.company.co.id"];

    assert!(validate_csrf_request(
        "POST",
        Some("https://daylog.company.co.id"),
        Some("tok-123"),
        Some("tok-123"),
        &allowed,
    )
    .is_ok());

    assert_eq!(
        validate_csrf_request(
            "POST",
            Some("https://evil.example.com"),
            Some("tok-123"),
            Some("tok-123"),
            &allowed,
        ),
        Err(CsrfError::InvalidOrigin)
    );

    assert_eq!(
        validate_csrf_request(
            "PUT",
            Some("https://daylog.company.co.id"),
            Some("tok-123"),
            Some("tok-other"),
            &allowed,
        ),
        Err(CsrfError::TokenMismatch)
    );

    // Safe read-only methods pass without CSRF token.
    assert!(validate_csrf_request("GET", None, None, None, &allowed).is_ok());
}

#[test]
fn idor_and_rbac_pre_filter_blocks_cross_branch_draft_and_admin_leakage() {
    let branch_a = Uuid::new_v4();
    let branch_b = Uuid::new_v4();
    let alice = Uuid::new_v4();
    let bob = Uuid::new_v4();
    let charlie = Uuid::new_v4();
    let admin_id = Uuid::new_v4();

    let diaries = vec![
        (
            "alice-published",
            DiaryResource {
                owner_id: alice,
                owner_branch_id: Some(branch_a),
                owner_dept_id: None,
                owner_team_ids: HashSet::new(),
                status: DiaryStatus::Published,
            },
        ),
        (
            "alice-draft",
            DiaryResource {
                owner_id: alice,
                owner_branch_id: Some(branch_a),
                owner_dept_id: None,
                owner_team_ids: HashSet::new(),
                status: DiaryStatus::Draft,
            },
        ),
        (
            "bob-branch-b",
            DiaryResource {
                owner_id: bob,
                owner_branch_id: Some(branch_b),
                owner_dept_id: None,
                owner_team_ids: HashSet::new(),
                status: DiaryStatus::Published,
            },
        ),
    ];

    // Branch A Viewer should ONLY see alice-published (never alice-draft, never bob-branch-b).
    let branch_a_viewer = make_subject(
        charlie,
        vec![RoleAssignment {
            role: Role::Viewer,
            scope: DataScope::Branch(branch_a),
            allow_comments: false,
            allow_export: true,
            allow_audit_log: false,
        }],
    );

    let visible_for_viewer =
        pre_filter_authorized_diaries(&branch_a_viewer, Operation::ReadDiary, &diaries);
    let ids: Vec<&str> = visible_for_viewer.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, vec!["alice-published"]);

    // Pure Administrator (Scenario 7) must NOT see any diary content in Comparator/Search/Export/AI.
    let pure_admin = make_subject(
        admin_id,
        vec![RoleAssignment::new(Role::Administrator, DataScope::OrgWide)],
    );
    let visible_for_admin =
        pre_filter_authorized_diaries(&pure_admin, Operation::ReadDiary, &diaries);
    assert!(visible_for_admin.is_empty());

    // Anti-IDOR guard returns uniform 403 Forbidden for both unauthorized & missing entries (no 404 existence oracle).
    let denied_cross_branch =
        enforce_idor_guard(&branch_a_viewer, Operation::ReadDiary, Some(&diaries[2].1));
    let denied_missing = enforce_idor_guard(&branch_a_viewer, Operation::ReadDiary, None);
    assert_eq!(denied_cross_branch.unwrap_err().status_code, 403);
    assert_eq!(denied_missing.unwrap_err().status_code, 403);
}

#[test]
fn production_csp_header_blocks_framing_objects_and_unsafe_eval() {
    let csp = build_production_csp_header();
    assert!(csp.contains("default-src 'self'"));
    assert!(csp.contains("object-src 'none'"));
    assert!(csp.contains("frame-ancestors 'none'"));
    assert!(csp.contains("base-uri 'self'"));
    assert!(csp.contains("form-action 'self'"));
    assert!(!csp.contains("unsafe-eval"));
}
