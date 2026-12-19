use daylog_server::standalone_auth::{
    evaluate_google_signin_policy, GoogleSignupPolicy, IdentityMode, StandaloneAuthError,
    StandaloneAuthService,
};
use sqlx::PgPool;
use uuid::Uuid;

#[test]
fn mode3_rejects_uninvited_google_email_by_default_invitation_only_policy() {
    let err = evaluate_google_signin_policy(
        IdentityMode::Standalone,
        GoogleSignupPolicy::InvitationOnly,
        false,
    )
    .expect_err("uninvited Google email must be rejected in Mode 3 invitation-only");
    assert!(matches!(err, StandaloneAuthError::InvitationRequired));

    evaluate_google_signin_policy(
        IdentityMode::Standalone,
        GoogleSignupPolicy::InvitationOnly,
        true,
    )
    .expect("invited Google email must be allowed in Mode 3");

    evaluate_google_signin_policy(
        IdentityMode::Nusawork,
        GoogleSignupPolicy::InvitationOnly,
        false,
    )
    .expect("non-standalone mode must not enforce Mode 3 invitation-only guard");
}

#[sqlx::test(migrations = "../../crates/daylog-db/migrations")]
async fn standalone_mode_rejects_uninvited_google_and_provisions_invited_user(pool: PgPool) {
    let service = StandaloneAuthService::new(pool.clone());

    // Ensure installation_settings singleton row exists
    sqlx::query(
        r#"
        INSERT INTO installation_settings (organization_name, identity_mode)
        VALUES ('Standalone Corp', 'nusawork')
        ON CONFLICT (singleton_key) DO NOTHING
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    // Admin user
    let admin_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO users (nik, email, full_name)
        VALUES ('ADM-001', 'admin@standalone.test', 'Admin Standalone')
        RETURNING id
        "#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    // Switch to Mode 3 (standalone) with default Google Sign-In invitation-only
    service.enable_standalone_mode().await.unwrap();

    // Uninvited Google email must be rejected
    let uninvited = service
        .handle_google_signin_mode3("stranger@external.test", "sub-stranger", "Stranger")
        .await;
    assert!(matches!(
        uninvited,
        Err(StandaloneAuthError::InvitationRequired)
    ));

    // Create manual branch & department without Nusawork
    let branch_id = service
        .create_manual_unit("branch", "Kantor Pusat Medan", None)
        .await
        .unwrap();
    let dept_id = service
        .create_manual_unit("department", "Engineering", Some(branch_id))
        .await
        .unwrap();

    // Invite employee by email
    service
        .invite_employee_by_email(
            "sari@standalone.test",
            "Sari Wulandari",
            "employee",
            Some(branch_id),
            Some(dept_id),
            Some(admin_id),
            admin_id,
        )
        .await
        .unwrap();

    // Invited Google email signs in and is provisioned safely
    let user_id = service
        .handle_google_signin_mode3("sari@standalone.test", "sub-sari", "Sari Wulandari")
        .await
        .unwrap();

    let status: String = sqlx::query_scalar(
        r#"SELECT status FROM standalone_invitations WHERE email = 'sari@standalone.test'"#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(status, "accepted");

    let provider_subject: String = sqlx::query_scalar(
        r#"SELECT provider_subject FROM user_identities WHERE user_id = $1 AND provider = 'google'"#,
    )
    .bind(user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(provider_subject, "sub-sari");
}
