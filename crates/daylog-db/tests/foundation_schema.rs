use daylog_db::{
    AuditLogRepository, CreateAuditLog, CreateOrganizationalUnit, CreateTeam, CreateUser,
    CreateUserIdentity, DbError, InstallationSettingsRepository, OrganizationalUnitRepository,
    ReportingRelationshipRepository, TeamRepository, UpsertInstallationSettings,
    UserIdentityRepository, UserRepository, UserRoleRepository,
};
use serde_json::json;
use sqlx::PgPool;

fn is_unique_violation(err: &DbError) -> bool {
    match err {
        DbError::Sqlx(sqlx::Error::Database(db_err)) => db_err.code().as_deref() == Some("23505"),
        _ => false,
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn migrations_create_all_foundation_tables_without_tenant_id(pool: PgPool) {
    let expected_tables = [
        "installation_settings",
        "users",
        "user_identities",
        "organizational_units",
        "reporting_relationships",
        "teams",
        "team_memberships",
        "user_roles",
        "audit_logs",
    ];

    for table in expected_tables {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1
                FROM information_schema.tables
                WHERE table_schema = 'public' AND table_name = $1
            )",
        )
        .bind(table)
        .fetch_one(&pool)
        .await
        .expect("query table existence");

        assert!(exists, "expected table `{table}` to exist after migration");

        let has_tenant_id: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1
                FROM information_schema.columns
                WHERE table_schema = 'public'
                  AND table_name = $1
                  AND column_name = 'tenant_id'
            )",
        )
        .bind(table)
        .fetch_one(&pool)
        .await
        .expect("query tenant_id absence");

        assert!(
            !has_tenant_id,
            "single-tenant table `{table}` must not contain `tenant_id`"
        );

        for required_col in ["id", "created_at", "updated_at"] {
            let has_col: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                    SELECT 1
                    FROM information_schema.columns
                    WHERE table_schema = 'public'
                      AND table_name = $1
                      AND column_name = $2
                )",
            )
            .bind(table)
            .bind(required_col)
            .fetch_one(&pool)
            .await
            .expect("query standard columns");

            assert!(
                has_col,
                "expected table `{table}` to contain standard column `{required_col}`"
            );
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn users_nik_and_email_unique_constraints_are_enforced(pool: PgPool) {
    let users = UserRepository::new(&pool);

    let first = users
        .create(CreateUser {
            nik: "EMP-001".to_string(),
            email: "andi@company.co.id".to_string(),
            full_name: "Andi Pratama".to_string(),
            job_title: Some("Backend Engineer".to_string()),
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .expect("first user should insert");

    assert_eq!(first.nik, "EMP-001");
    assert_eq!(first.status, "active");

    let dup_nik_err = users
        .create(CreateUser {
            nik: "EMP-001".to_string(),
            email: "other@company.co.id".to_string(),
            full_name: "Duplicate NIK".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .expect_err("duplicate users.nik must fail");

    assert!(
        is_unique_violation(&dup_nik_err),
        "expected unique violation (23505) for users.nik, got: {dup_nik_err:?}"
    );

    let dup_email_err = users
        .create(CreateUser {
            nik: "EMP-002".to_string(),
            email: "andi@company.co.id".to_string(),
            full_name: "Duplicate Email".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .expect_err("duplicate users.email must fail");

    assert!(
        is_unique_violation(&dup_email_err),
        "expected unique violation (23505) for users.email, got: {dup_email_err:?}"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn user_identities_provider_subject_unique_constraint_is_enforced(pool: PgPool) {
    let users = UserRepository::new(&pool);
    let identities = UserIdentityRepository::new(&pool);

    let u1 = users
        .create(CreateUser {
            nik: "EMP-101".to_string(),
            email: "budi@company.co.id".to_string(),
            full_name: "Budi Santoso".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .expect("insert u1");

    let u2 = users
        .create(CreateUser {
            nik: "EMP-102".to_string(),
            email: "citra@company.co.id".to_string(),
            full_name: "Citra Dewi".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .expect("insert u2");

    identities
        .create(CreateUserIdentity {
            user_id: u1.id,
            provider: "google".to_string(),
            provider_subject: "google-sub-12345".to_string(),
            password_hash: None,
            mfa_enabled: false,
        })
        .await
        .expect("insert first identity");

    let dup_err = identities
        .create(CreateUserIdentity {
            user_id: u2.id,
            provider: "google".to_string(),
            provider_subject: "google-sub-12345".to_string(),
            password_hash: None,
            mfa_enabled: false,
        })
        .await
        .expect_err("duplicate (provider, provider_subject) must fail");

    assert!(
        is_unique_violation(&dup_err),
        "expected unique violation (23505) for user_identities(provider, provider_subject), got: {dup_err:?}"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn team_memberships_team_user_unique_constraint_is_enforced(pool: PgPool) {
    let users = UserRepository::new(&pool);
    let teams = TeamRepository::new(&pool);

    let user = users
        .create(CreateUser {
            nik: "EMP-201".to_string(),
            email: "dina@company.co.id".to_string(),
            full_name: "Dina Kartika".to_string(),
            job_title: None,
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: None,
            primary_dept_id: None,
        })
        .await
        .expect("insert user");

    let team = teams
        .create(CreateTeam {
            name: "Platform Core".to_string(),
            slug: "platform-core".to_string(),
            description: Some("Core infrastructure and backend team".to_string()),
        })
        .await
        .expect("insert team");

    teams
        .add_member(team.id, user.id, "member")
        .await
        .expect("first membership should succeed");

    let dup_err = teams
        .add_member(team.id, user.id, "lead")
        .await
        .expect_err("duplicate (team_id, user_id) must fail");

    assert!(
        is_unique_violation(&dup_err),
        "expected unique violation (23505) for team_memberships(team_id, user_id), got: {dup_err:?}"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn installation_settings_and_core_repositories_work_end_to_end(pool: PgPool) {
    let settings_repo = InstallationSettingsRepository::new(&pool);
    assert!(settings_repo.get().await.expect("get empty").is_none());

    let saved = settings_repo
        .upsert(UpsertInstallationSettings {
            organization_name: "PT Daylog Nusantara".to_string(),
            default_timezone: "Asia/Jakarta".to_string(),
            identity_mode: "nusawork".to_string(),
            google_sso_enabled: true,
            google_allowed_domains: vec!["daylog.co.id".to_string()],
            local_auth_enabled: true,
            edit_lock_hours_after_day_end: 24,
            work_days: vec![1, 2, 3, 4, 5],
            diary_retention_days: 1825,
            audit_log_retention_days: 1095,
            ai_daily_quota_per_user: 25,
            settings_json: json!({"reminder_hour": 17}),
        })
        .await
        .expect("upsert installation settings");

    assert_eq!(saved.organization_name, "PT Daylog Nusantara");

    let updated = settings_repo
        .upsert(UpsertInstallationSettings {
            organization_name: "PT Daylog Indonesia".to_string(),
            default_timezone: "Asia/Jakarta".to_string(),
            identity_mode: "nusawork".to_string(),
            google_sso_enabled: true,
            google_allowed_domains: vec!["daylog.co.id".to_string()],
            local_auth_enabled: true,
            edit_lock_hours_after_day_end: 24,
            work_days: vec![1, 2, 3, 4, 5],
            diary_retention_days: 1825,
            audit_log_retention_days: 1095,
            ai_daily_quota_per_user: 30,
            settings_json: json!({"reminder_hour": 16}),
        })
        .await
        .expect("update singleton installation settings");

    assert_eq!(saved.id, updated.id);
    assert_eq!(updated.organization_name, "PT Daylog Indonesia");
    assert_eq!(updated.ai_daily_quota_per_user, 30);

    let org_repo = OrganizationalUnitRepository::new(&pool);
    let branch = org_repo
        .create(CreateOrganizationalUnit {
            external_id: Some("NW-BR-01".to_string()),
            unit_type: "branch".to_string(),
            name: "Medan HQ".to_string(),
            parent_unit_id: None,
        })
        .await
        .expect("create branch");

    let dup_org_err = org_repo
        .create(CreateOrganizationalUnit {
            external_id: Some("NW-BR-01".to_string()),
            unit_type: "branch".to_string(),
            name: "Duplicate Branch".to_string(),
            parent_unit_id: None,
        })
        .await
        .expect_err("duplicate organizational_units(type, external_id) must fail");
    assert!(is_unique_violation(&dup_org_err));

    let users = UserRepository::new(&pool);
    let manager = users
        .create(CreateUser {
            nik: "EMP-300".to_string(),
            email: "manager@daylog.co.id".to_string(),
            full_name: "Eko Wijaya".to_string(),
            job_title: Some("Engineering Manager".to_string()),
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch.id),
            primary_dept_id: None,
        })
        .await
        .expect("create manager");

    let employee = users
        .create(CreateUser {
            nik: "EMP-301".to_string(),
            email: "staff@daylog.co.id".to_string(),
            full_name: "Fajar Nugroho".to_string(),
            job_title: Some("Software Engineer".to_string()),
            timezone: "Asia/Jakarta".to_string(),
            primary_branch_id: Some(branch.id),
            primary_dept_id: None,
        })
        .await
        .expect("create employee");

    assert_eq!(
        users
            .find_by_nik("EMP-301")
            .await
            .expect("find by nik")
            .unwrap()
            .id,
        employee.id
    );
    assert_eq!(
        users
            .find_by_email("staff@daylog.co.id")
            .await
            .expect("find by email")
            .unwrap()
            .id,
        employee.id
    );

    let reporting = ReportingRelationshipRepository::new(&pool);
    let rel = reporting
        .create(employee.id, manager.id, "direct", "nusawork")
        .await
        .expect("create reporting relationship");
    assert_eq!(rel.employee_id, employee.id);
    assert_eq!(rel.manager_id, manager.id);

    let roles = UserRoleRepository::new(&pool);
    roles
        .assign(manager.id, "admin", "global", None)
        .await
        .expect("assign global admin");
    let dup_role_err = roles
        .assign(manager.id, "admin", "global", None)
        .await
        .expect_err("duplicate global role must fail");
    assert!(is_unique_violation(&dup_role_err));

    let audit = AuditLogRepository::new(&pool);
    let entry = audit
        .append(CreateAuditLog {
            actor_user_id: Some(manager.id),
            category: "admin".to_string(),
            action: "installation_settings.updated".to_string(),
            entity_type: "installation_settings".to_string(),
            entity_id: Some(updated.id),
            ip_address: Some("127.0.0.1".to_string()),
            user_agent: Some("daylog-test".to_string()),
            metadata: json!({"field": "ai_daily_quota_per_user", "new": 30}),
        })
        .await
        .expect("append audit log");

    // Verify audit_logs immutability trigger rejects UPDATE
    let mutate_res = sqlx::query("UPDATE audit_logs SET action = 'tampered' WHERE id = $1")
        .bind(entry.id)
        .execute(&pool)
        .await;
    assert!(
        mutate_res.is_err(),
        "audit_logs must be immutable against UPDATE"
    );
}
