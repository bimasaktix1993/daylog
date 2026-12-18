use std::sync::Arc;

use bytes::Bytes;
use chrono::{NaiveDate, Utc};
use daylog_db::{CreateUser, UserRepository};
use daylog_server::collaboration::{
    extract_mentions, CollaborationError, CollaborationService, CreateDiaryTemplate,
    UpdateDiaryTemplate, MAX_ATTACHMENT_BYTES,
};
use daylog_server::diary::DiaryService;
use object_store::memory::InMemory;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

fn test_service(pool: &PgPool) -> CollaborationService<'_> {
    CollaborationService::new(
        pool,
        Arc::new(InMemory::new()),
        b"daylog-test-signing-secret-32bytes!".to_vec(),
    )
}

async fn create_org_unit(pool: &PgPool, code: &str, name: &str, unit_type: &str) -> Uuid {
    sqlx::query_scalar(
        r#"
        INSERT INTO organizational_units (external_id, name, type)
        VALUES ($1, $2, $3)
        RETURNING id
        "#,
    )
    .bind(code)
    .bind(name)
    .bind(unit_type)
    .fetch_one(pool)
    .await
    .expect("create org unit")
}

async fn create_team(pool: &PgPool, name: &str) -> Uuid {
    let slug = name.to_ascii_lowercase().replace(' ', "-");
    sqlx::query_scalar("INSERT INTO teams (name, slug) VALUES ($1, $2) RETURNING id")
        .bind(name)
        .bind(slug)
        .fetch_one(pool)
        .await
        .expect("create team")
}

async fn add_team_member(pool: &PgPool, team_id: Uuid, user_id: Uuid) {
    sqlx::query(
        r#"
        INSERT INTO team_memberships (team_id, user_id, team_role)
        VALUES ($1, $2, 'member')
        "#,
    )
    .bind(team_id)
    .bind(user_id)
    .execute(pool)
    .await
    .expect("add team member");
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
async fn department_template_crud_and_automatic_suggestion_for_new_entry(pool: PgPool) {
    let svc = test_service(&pool);
    let eng_dept = create_org_unit(&pool, "DEPT-ENG", "Engineering", "department").await;
    let sales_dept = create_org_unit(&pool, "DEPT-SALES", "Sales", "department").await;

    let users = UserRepository::new(&pool);
    let eng_user = users
        .create(CreateUser {
            nik: "EMP-701".to_string(),
            email: "andi@daylog.co.id".to_string(),
            full_name: "Andi Wijaya".to_string(),
            job_title: Some("Software Engineer".to_string()),
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: Some(eng_dept),
        })
        .await
        .expect("create eng user");

    // Create default template for Engineering
    let tpl1 = svc
        .create_template(CreateDiaryTemplate {
            org_unit_id: eng_dept,
            name: "Engineering Daily Standup".to_string(),
            schema_json: json!({
                "sections": ["Shipped Today", "In Progress", "Blockers"]
            }),
            is_default: true,
            created_by: Some(eng_user.id),
        })
        .await
        .expect("create engineering default template");
    assert!(tpl1.is_default);

    // Create a Sales template (must not interfere with Engineering suggestion)
    let _sales_tpl = svc
        .create_template(CreateDiaryTemplate {
            org_unit_id: sales_dept,
            name: "Sales Pipeline Log".to_string(),
            schema_json: json!({ "sections": ["New Leads", "Follow-ups"] }),
            is_default: true,
            created_by: None,
        })
        .await
        .expect("create sales template");

    // Suggesting template for eng_user automatically returns Engineering default
    let suggested = svc
        .suggest_template_for_user(eng_user.id)
        .await
        .expect("suggest template")
        .expect("should suggest engineering default template");
    assert_eq!(suggested.id, tpl1.id);

    // Creating a second Engineering template as default flips tpl1.is_default to false
    let tpl2 = svc
        .create_template(CreateDiaryTemplate {
            org_unit_id: eng_dept,
            name: "Engineering Sprint Template v2".to_string(),
            schema_json: json!({ "sections": ["PRs Merged", "Incidents", "Tomorrow"] }),
            is_default: true,
            created_by: Some(eng_user.id),
        })
        .await
        .expect("create second default template");
    assert!(tpl2.is_default);

    let suggested_v2 = svc
        .suggest_template_for_user(eng_user.id)
        .await
        .expect("suggest v2")
        .expect("should suggest tpl2");
    assert_eq!(suggested_v2.id, tpl2.id);

    // Update template name and schema
    let updated = svc
        .update_template(
            tpl2.id,
            UpdateDiaryTemplate {
                name: Some("Engineering Sprint Template v2.1".to_string()),
                schema_json: None,
                is_default: Some(true),
            },
        )
        .await
        .expect("update template");
    assert_eq!(updated.name, "Engineering Sprint Template v2.1");

    // List active templates for Engineering
    let listed = svc
        .list_templates_for_org_unit(eng_dept)
        .await
        .expect("list templates");
    assert_eq!(listed.len(), 2);

    // Delete (archive) tpl2 -> suggestion falls back to remaining active template tpl1
    svc.delete_template(tpl2.id).await.expect("delete template");
    let listed_after = svc
        .list_templates_for_org_unit(eng_dept)
        .await
        .expect("list after delete");
    assert_eq!(listed_after.len(), 1);
    assert_eq!(listed_after[0].id, tpl1.id);
}

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn attachment_upload_rejects_disallowed_mime_extension_and_oversized_files(pool: PgPool) {
    let svc = test_service(&pool);
    let diary_svc = DiaryService::new(&pool);
    let users = UserRepository::new(&pool);

    let owner = users
        .create(CreateUser {
            nik: "EMP-702".to_string(),
            email: "budi@daylog.co.id".to_string(),
            full_name: "Budi Santoso".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .expect("create owner");
    assign_role(&pool, owner.id, "member", "self", None).await;

    let entry = diary_svc
        .create_draft(
            owner.id,
            NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
            "<p>Daily progress</p>",
            json!({}),
        )
        .await
        .expect("create draft");

    // 1. Disallowed executable extension
    let err_exe = svc
        .upload_attachment(
            owner.id,
            entry.id,
            "malware.exe",
            "application/octet-stream",
            Bytes::from_static(b"MZ..."),
        )
        .await
        .expect_err("must reject .exe");
    assert!(matches!(err_exe, CollaborationError::InvalidFileType(_)));

    // 2. Disallowed script / XSS extension (.html, .svg)
    let err_html = svc
        .upload_attachment(
            owner.id,
            entry.id,
            "xss.html",
            "text/html",
            Bytes::from_static(b"<script>alert(1)</script>"),
        )
        .await
        .expect_err("must reject .html");
    assert!(matches!(err_html, CollaborationError::InvalidFileType(_)));

    // 3. MIME / extension mismatch (spoofed MIME on .png)
    let err_spoof = svc
        .upload_attachment(
            owner.id,
            entry.id,
            "photo.png",
            "application/x-msdownload",
            Bytes::from_static(b"fake"),
        )
        .await
        .expect_err("must reject mismatched MIME");
    assert!(matches!(err_spoof, CollaborationError::InvalidFileType(_)));

    // 4. Empty file
    let err_empty = svc
        .upload_attachment(owner.id, entry.id, "notes.txt", "text/plain", Bytes::new())
        .await
        .expect_err("must reject empty file");
    assert!(matches!(err_empty, CollaborationError::EmptyFile));

    // 5. Single file > 10 MB
    let too_big = Bytes::from(vec![b'a'; MAX_ATTACHMENT_BYTES + 1]);
    let err_big = svc
        .upload_attachment(owner.id, entry.id, "huge.pdf", "application/pdf", too_big)
        .await
        .expect_err("must reject file > 10 MB");
    assert!(matches!(err_big, CollaborationError::FileTooLarge));

    // 6. Cumulative entry quota > 25 MB (10 MB + 10 MB = 20 MB OK, then + 6 MB = 26 MB rejected)
    let ten_mb = Bytes::from(vec![b'x'; MAX_ATTACHMENT_BYTES]);
    svc.upload_attachment(
        owner.id,
        entry.id,
        "part1.pdf",
        "application/pdf",
        ten_mb.clone(),
    )
    .await
    .expect("first 10 MB file should succeed");
    svc.upload_attachment(owner.id, entry.id, "part2.pdf", "application/pdf", ten_mb)
        .await
        .expect("second 10 MB file should succeed");

    let six_mb = Bytes::from(vec![b'y'; 6 * 1024 * 1024]);
    let err_quota = svc
        .upload_attachment(owner.id, entry.id, "part3.pdf", "application/pdf", six_mb)
        .await
        .expect_err("third file pushing total to 26 MB must be rejected");
    assert!(matches!(
        err_quota,
        CollaborationError::EntryAttachmentQuotaExceeded
    ));
}

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn rbac_enforces_attachment_download_comments_reactions_and_mentions(pool: PgPool) {
    let svc = test_service(&pool);
    let diary_svc = DiaryService::new(&pool);
    let users = UserRepository::new(&pool);

    let branch_a = create_org_unit(&pool, "BR-JKT", "Jakarta", "branch").await;
    let branch_b = create_org_unit(&pool, "BR-SBY", "Surabaya", "branch").await;
    let team_alpha = create_team(&pool, "Team Alpha").await;
    let team_beta = create_team(&pool, "Team Beta").await;

    let owner = users
        .create(CreateUser {
            nik: "EMP-710".to_string(),
            email: "citra@daylog.co.id".to_string(),
            full_name: "Citra Dewi".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_a),
            primary_dept_id: None,
        })
        .await
        .expect("create owner");

    let manager = users
        .create(CreateUser {
            nik: "MGR-711".to_string(),
            email: "hendra@daylog.co.id".to_string(),
            full_name: "Hendra Gunawan".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_a),
            primary_dept_id: None,
        })
        .await
        .expect("create manager");

    let teammate = users
        .create(CreateUser {
            nik: "EMP-712".to_string(),
            email: "dewi@daylog.co.id".to_string(),
            full_name: "Dewi Lestari".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_a),
            primary_dept_id: None,
        })
        .await
        .expect("create teammate");

    let outsider = users
        .create(CreateUser {
            nik: "EMP-713".to_string(),
            email: "fajar@daylog.co.id".to_string(),
            full_name: "Fajar Nugroho".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_b),
            primary_dept_id: None,
        })
        .await
        .expect("create outsider");

    let admin = users
        .create(CreateUser {
            nik: "ADM-714".to_string(),
            email: "admin@daylog.co.id".to_string(),
            full_name: "System Admin".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_a),
            primary_dept_id: None,
        })
        .await
        .expect("create admin");

    let viewer = users
        .create(CreateUser {
            nik: "VWR-715".to_string(),
            email: "viewer@daylog.co.id".to_string(),
            full_name: "Branch Viewer".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch_a),
            primary_dept_id: None,
        })
        .await
        .expect("create viewer");

    // Team & reporting setup
    add_team_member(&pool, team_alpha, owner.id).await;
    add_team_member(&pool, team_alpha, teammate.id).await;
    add_team_member(&pool, team_beta, outsider.id).await;
    add_reporting_edge(&pool, owner.id, manager.id).await;

    // Roles
    assign_role(&pool, owner.id, "member", "team", None).await;
    assign_role(&pool, teammate.id, "member", "team", None).await;
    assign_role(&pool, manager.id, "manager", "division", None).await;
    assign_role(&pool, outsider.id, "member", "team", None).await;
    assign_role(&pool, admin.id, "admin", "global", None).await;
    assign_role(&pool, viewer.id, "viewer", "branch", Some(branch_a)).await;

    // Owner creates draft, uploads valid PDF & adds tag, then publishes
    let draft = diary_svc
        .create_draft(
            owner.id,
            NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
            "<p>Finished Q4 architecture review</p>",
            json!({}),
        )
        .await
        .expect("save draft");

    let payload = Bytes::from_static(b"%PDF-1.7 mock pdf content");
    let att = svc
        .upload_attachment(
            owner.id,
            draft.id,
            "architecture-q4.pdf",
            "application/pdf",
            payload.clone(),
        )
        .await
        .expect("owner upload attachment");

    let tag = svc
        .add_tag(owner.id, draft.id, "  Architecture  ")
        .await
        .expect("owner add tag");
    assert_eq!(tag.tag_name, "architecture");

    // While entry is still DRAFT, even manager cannot download attachment or comment
    let err_draft_dl = svc
        .create_signed_download_url(manager.id, att.id, Some(60))
        .await
        .expect_err("manager cannot download attachment on draft diary");
    assert!(matches!(err_draft_dl, CollaborationError::AccessDenied(_)));

    let err_draft_comment = svc
        .add_comment(manager.id, draft.id, "Early feedback")
        .await
        .expect_err("manager cannot comment on draft diary");
    assert!(matches!(
        err_draft_comment,
        CollaborationError::AccessDenied(_)
    ));

    // Publish the diary
    diary_svc
        .publish(owner.id, draft.id, draft.version)
        .await
        .expect("publish diary");

    // Authorized manager & viewer can generate signed URL and download bytes
    let signed_mgr = svc
        .create_signed_download_url(manager.id, att.id, Some(120))
        .await
        .expect("manager signed URL");
    let (dl_att, dl_bytes) = svc
        .download_attachment_with_signed_url(
            manager.id,
            att.id,
            signed_mgr.expires_at,
            &signed_mgr.signature,
        )
        .await
        .expect("manager download attachment");
    assert_eq!(dl_att.id, att.id);
    assert_eq!(dl_bytes, payload);

    // Tampered signature or expired URL must fail
    let err_tampered = svc
        .download_attachment_with_signed_url(manager.id, att.id, signed_mgr.expires_at, "deadbeef")
        .await
        .expect_err("tampered signature must fail");
    assert!(matches!(
        err_tampered,
        CollaborationError::InvalidOrExpiredSignedUrl
    ));

    let err_expired = svc
        .download_attachment_with_signed_url(
            manager.id,
            att.id,
            Utc::now().timestamp() - 10,
            &signed_mgr.signature,
        )
        .await
        .expect_err("expired signed URL must fail");
    assert!(matches!(
        err_expired,
        CollaborationError::InvalidOrExpiredSignedUrl
    ));

    // Unauthorized outsider & Administrator (without Viewer scope) CANNOT download or comment
    let err_outsider_dl = svc
        .create_signed_download_url(outsider.id, att.id, Some(60))
        .await
        .expect_err("outsider must be denied attachment download");
    assert!(matches!(
        err_outsider_dl,
        CollaborationError::AccessDenied(_)
    ));

    let err_admin_dl = svc
        .create_signed_download_url(admin.id, att.id, Some(60))
        .await
        .expect_err("admin without viewer scope must be denied attachment download");
    assert!(matches!(err_admin_dl, CollaborationError::AccessDenied(_)));

    let err_outsider_comment = svc
        .add_comment(outsider.id, draft.id, "Unauthorized comment")
        .await
        .expect_err("outsider must be denied commenting");
    assert!(matches!(
        err_outsider_comment,
        CollaborationError::AccessDenied(_)
    ));

    // Read-only Viewer can download attachment, but CANNOT comment or react
    let signed_viewer = svc
        .create_signed_download_url(viewer.id, att.id, Some(60))
        .await
        .expect("branch viewer can read attachment");
    assert_eq!(signed_viewer.attachment_id, att.id);

    let err_viewer_comment = svc
        .add_comment(viewer.id, draft.id, "Viewer comment")
        .await
        .expect_err("read-only viewer must be denied commenting");
    assert!(matches!(
        err_viewer_comment,
        CollaborationError::AccessDenied(_)
    ));

    let err_viewer_react = svc
        .add_reaction(viewer.id, draft.id, "👍")
        .await
        .expect_err("read-only viewer must be denied reacting");
    assert!(matches!(
        err_viewer_react,
        CollaborationError::AccessDenied(_)
    ));

    // Manager can react & comment with @mentions:
    // @dewi (teammate, CAN read), @EMP-713 (outsider, CANNOT read), @ADM-714 (admin, CANNOT read)
    let reaction = svc
        .add_reaction(manager.id, draft.id, "🎉")
        .await
        .expect("manager can react");
    assert_eq!(reaction.emoji, "🎉");

    let comment_res = svc
        .add_comment(
            manager.id,
            draft.id,
            "Great work @citra! Looping in @dewi, @EMP-713, and @ADM-714 (ignore mail@example.com).",
        )
        .await
        .expect("manager can comment with mentions");

    // Only authorized readers (owner citra + teammate dewi) should get notification events!
    assert_eq!(comment_res.notified_user_ids.len(), 2);
    assert!(comment_res.notified_user_ids.contains(&owner.id));
    assert!(comment_res.notified_user_ids.contains(&teammate.id));
    assert!(!comment_res.notified_user_ids.contains(&outsider.id));
    assert!(!comment_res.notified_user_ids.contains(&admin.id));

    let events = svc
        .list_mention_events_for_entry(draft.id)
        .await
        .expect("list mention events");
    assert_eq!(events.len(), 2);
    assert!(events.iter().all(|e| e.status == "pending"));

    // Verify pure mention extractor skips embedded emails
    let tokens = extract_mentions("Hi @alice, cc @EMP-01 and test@company.com + @bob.smith!");
    assert_eq!(tokens, vec!["alice", "EMP-01", "bob.smith"]);
}
