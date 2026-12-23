use chrono::{Duration, Utc};
use daylog_db::users::{NewStandaloneInvitation, UsersRepository};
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

async fn insert_identity(pool: &PgPool, user_id: Uuid, provider: &str, subject: &str) {
    sqlx::query!(
        "INSERT INTO user_identities (user_id, provider, provider_subject) VALUES ($1, $2, $3)",
        user_id,
        provider,
        subject,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_settings(pool: &PgPool) {
    sqlx::query!(
        "INSERT INTO installation_settings (organization_name, settings_json) VALUES ('Daylog Test', '{}'::jsonb)"
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn users_repository_tracks_sessions_and_login_attempts(pool: PgPool) {
    let repo = UsersRepository::new(pool.clone());
    let alice = insert_user(&pool, "USR-001").await;
    let bob = insert_user(&pool, "USR-002").await;

    repo.upsert_session("sid-1", alice).await.unwrap();
    repo.upsert_session("sid-2", alice).await.unwrap();
    // Re-binding an existing session id moves it to the new user.
    repo.upsert_session("sid-2", bob).await.unwrap();

    assert!(repo.session_exists("sid-1").await.unwrap());
    assert!(!repo.session_exists("sid-missing").await.unwrap());
    assert_eq!(
        repo.session_ids_for_user(alice).await.unwrap(),
        vec!["sid-1".to_string()]
    );
    assert_eq!(repo.delete_user_sessions(alice).await.unwrap(), 1);
    assert!(!repo.session_exists("sid-1").await.unwrap());
    assert!(repo.session_exists("sid-2").await.unwrap());

    let since = Utc::now() - Duration::minutes(15);
    repo.record_login_attempt("USR-001", false).await.unwrap();
    repo.record_login_attempt("USR-001", false).await.unwrap();
    repo.record_login_attempt("USR-001", true).await.unwrap();
    repo.record_login_attempt("USR-002", false).await.unwrap();
    assert_eq!(
        repo.count_recent_failed_attempts("USR-001", since)
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        repo.count_recent_failed_attempts("USR-001", Utc::now() + Duration::minutes(1))
            .await
            .unwrap(),
        0
    );
    assert_eq!(repo.clear_failed_attempts("USR-001").await.unwrap(), 2);
    assert_eq!(
        repo.count_recent_failed_attempts("USR-001", since)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        repo.count_recent_failed_attempts("USR-002", since)
            .await
            .unwrap(),
        1
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn users_repository_manages_local_credentials_and_reset_tokens(pool: PgPool) {
    let repo = UsersRepository::new(pool.clone());
    let alice = insert_user(&pool, "USR-010").await;

    assert!(repo.local_credentials(alice).await.unwrap().is_none());

    repo.upsert_local_password(alice, "USR-010", "hash-1")
        .await
        .unwrap();
    repo.upsert_local_password(alice, "USR-010", "hash-2")
        .await
        .unwrap();
    let creds = repo.local_credentials(alice).await.unwrap().unwrap();
    assert_eq!(creds.password_hash.as_deref(), Some("hash-2"));
    assert!(!creds.mfa_enabled);
    assert_eq!(creds.totp_secret, None);

    assert_eq!(repo.enable_mfa_totp(alice, "SECRET").await.unwrap(), 1);
    let creds = repo.local_credentials(alice).await.unwrap().unwrap();
    assert!(creds.mfa_enabled);
    assert_eq!(creds.totp_secret.as_deref(), Some("SECRET"));

    repo.insert_password_reset_token(alice, "tok-live", Utc::now() + Duration::minutes(30))
        .await
        .unwrap();
    repo.insert_password_reset_token(alice, "tok-expired", Utc::now() - Duration::minutes(1))
        .await
        .unwrap();
    assert_eq!(
        repo.consume_password_reset_token("tok-live").await.unwrap(),
        Some(alice)
    );
    // Tokens are single use.
    assert_eq!(
        repo.consume_password_reset_token("tok-live").await.unwrap(),
        None
    );
    assert_eq!(
        repo.consume_password_reset_token("tok-expired")
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn users_repository_revokes_identities_and_deactivates_users(pool: PgPool) {
    let repo = UsersRepository::new(pool.clone());
    let alice = insert_user(&pool, "USR-020").await;
    insert_identity(&pool, alice, "google", "g-alice").await;
    insert_identity(&pool, alice, "local", "USR-020").await;

    assert!(!repo.has_revoked_google_identity(alice).await.unwrap());
    assert_eq!(repo.count_active_identities(alice).await.unwrap(), 2);

    assert_eq!(
        repo.revoke_identity_provider(alice, "google")
            .await
            .unwrap(),
        1
    );
    assert!(repo.has_revoked_google_identity(alice).await.unwrap());
    assert_eq!(repo.count_active_identities(alice).await.unwrap(), 1);
    // Already revoked identities are not touched again.
    assert_eq!(
        repo.revoke_identity_provider(alice, "google")
            .await
            .unwrap(),
        0
    );

    assert_eq!(repo.mark_user_inactive(alice).await.unwrap(), 1);
    assert_eq!(repo.revoke_all_identities(alice).await.unwrap(), 1);
    assert_eq!(repo.count_active_identities(alice).await.unwrap(), 0);
    let status = sqlx::query_scalar!("SELECT status FROM users WHERE id = $1", alice)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "inactive");
}

#[sqlx::test(migrations = "./migrations")]
async fn users_repository_supports_standalone_onboarding(pool: PgPool) {
    let repo = UsersRepository::new(pool.clone());
    insert_settings(&pool).await;
    let admin = insert_user(&pool, "USR-030").await;
    let manager = insert_user(&pool, "USR-031").await;

    let before = repo.identity_signup_settings().await.unwrap();
    assert_eq!(before.identity_mode, "nusawork");
    assert_eq!(before.google_signup_policy, None);

    assert_eq!(repo.enable_standalone_mode().await.unwrap(), 1);
    let after = repo.identity_signup_settings().await.unwrap();
    assert_eq!(after.identity_mode, "standalone");
    assert_eq!(
        after.google_signup_policy.as_deref(),
        Some("invitation_only")
    );

    let branch = repo
        .create_org_unit("branch", "Jakarta", None)
        .await
        .unwrap();
    let dept = repo
        .create_org_unit("department", "Sales", Some(branch))
        .await
        .unwrap();
    assert_ne!(branch, dept);

    let invitation_id = repo
        .create_standalone_invitation(NewStandaloneInvitation {
            email: "new.hire@daylog.test",
            full_name: "New Hire",
            role_code: "employee",
            branch_id: Some(branch),
            department_id: Some(dept),
            supervisor_id: Some(manager),
            invited_by: admin,
            token_hash: "inv-hash",
            expires_at: Utc::now() + Duration::days(7),
        })
        .await
        .unwrap();

    let mut tx = pool.begin().await.unwrap();
    assert_eq!(
        UsersRepository::find_active_user_id_by_email(&mut *tx, "new.hire@daylog.test")
            .await
            .unwrap(),
        None
    );
    let invitation = UsersRepository::pending_invitation_by_email(&mut *tx, "new.hire@daylog.test")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(invitation.id, invitation_id);
    assert_eq!(invitation.full_name, "New Hire");
    assert_eq!(invitation.branch_id, Some(branch));
    assert_eq!(invitation.department_id, Some(dept));
    assert_eq!(invitation.supervisor_id, Some(manager));

    let user_id = UsersRepository::insert_standalone_user(
        &mut *tx,
        "STD-0001",
        "new.hire@daylog.test",
        "New Hire",
        Some(branch),
        Some(dept),
    )
    .await
    .unwrap();
    UsersRepository::insert_google_identity(&mut *tx, user_id, "g-new")
        .await
        .unwrap();
    assert_eq!(
        UsersRepository::link_google_identity_if_absent(&mut *tx, user_id, "g-new")
            .await
            .unwrap(),
        0
    );
    UsersRepository::insert_direct_report_override(&mut *tx, user_id, manager)
        .await
        .unwrap();
    assert_eq!(
        UsersRepository::mark_invitation_accepted(&mut *tx, invitation_id)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        UsersRepository::find_active_user_id_by_email(&mut *tx, "new.hire@daylog.test")
            .await
            .unwrap(),
        Some(user_id)
    );
    assert!(
        UsersRepository::pending_invitation_by_email(&mut *tx, "new.hire@daylog.test")
            .await
            .unwrap()
            .is_none()
    );
    tx.commit().await.unwrap();

    assert_eq!(
        repo.active_user_id_by_email("new.hire@daylog.test")
            .await
            .unwrap(),
        Some(user_id)
    );
    assert_eq!(
        repo.active_user_id_by_email("nobody@daylog.test")
            .await
            .unwrap(),
        None
    );
    let edge = sqlx::query!(
        "SELECT manager_id, relationship_type, source FROM reporting_relationships WHERE employee_id = $1",
        user_id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(edge.manager_id, manager);
    assert_eq!(edge.relationship_type, "direct");
    assert_eq!(edge.source, "admin_override");

    repo.insert_recovery_token(user_id, "rec-hash", Utc::now() + Duration::hours(1))
        .await
        .unwrap();
    let stored = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM standalone_recovery_tokens WHERE user_id = $1 AND token_hash = 'rec-hash'"#,
        user_id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn users_repository_supports_external_idp_migration(pool: PgPool) {
    let repo = UsersRepository::new(pool.clone());
    insert_settings(&pool).await;

    let config = json!({ "protocol": "oidc", "issuer_url": "https://idp.test" });
    assert_eq!(
        repo.save_external_idp_config(config.clone()).await.unwrap(),
        1
    );
    let stored = sqlx::query_scalar!(
        r#"SELECT settings_json->'external_idp' AS "cfg!" FROM installation_settings"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, config);

    let mut tx = pool.begin().await.unwrap();
    let user_id =
        UsersRepository::upsert_scim_user(&mut *tx, "SCIM-1", "scim@daylog.test", "Scim User")
            .await
            .unwrap();
    // Upserting the same email keeps the same internal user id.
    let again =
        UsersRepository::upsert_scim_user(&mut *tx, "SCIM-1", "scim@daylog.test", "Scim Renamed")
            .await
            .unwrap();
    assert_eq!(user_id, again);
    UsersRepository::upsert_active_identity(&mut *tx, user_id, "oidc", "sub-1")
        .await
        .unwrap();
    tx.commit().await.unwrap();

    insert_identity(&pool, user_id, "google", "g-scim").await;
    let mut subjects = repo.active_identity_subjects().await.unwrap();
    subjects.sort();
    assert_eq!(
        subjects,
        vec![
            ("google".to_string(), "g-scim".to_string(), user_id),
            ("oidc".to_string(), "sub-1".to_string(), user_id),
        ]
    );

    let mut tx = pool.begin().await.unwrap();
    assert_eq!(
        UsersRepository::list_active_identity_subjects(&mut *tx)
            .await
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        UsersRepository::revoke_other_provider_identities(&mut *tx, user_id, "saml")
            .await
            .unwrap(),
        2
    );
    UsersRepository::rebind_identity(&mut *tx, user_id, "saml", "saml-1")
        .await
        .unwrap();
    assert_eq!(
        UsersRepository::set_identity_mode(&mut *tx, "external_idp")
            .await
            .unwrap(),
        1
    );
    tx.commit().await.unwrap();

    assert_eq!(
        repo.active_identity_subjects().await.unwrap(),
        vec![("saml".to_string(), "saml-1".to_string(), user_id)]
    );
    assert_eq!(
        repo.identity_signup_settings().await.unwrap().identity_mode,
        "external_idp"
    );
}
