//! Repository queries for the `users` domain (authentication, standalone
//! onboarding and external IdP identity migration).
//!
//! Every static query here is checked against the schema at compile time
//! through the `sqlx::query*!` macros (offline cache in `.sqlx/`).
//!
//! Queries that callers run inside a transaction are exposed as associated
//! functions taking any [`sqlx::PgExecutor`] so the caller keeps control of
//! the transaction boundary.

use chrono::{DateTime, Utc};
use serde_json::Value as JsonValue;
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

/// Local (NIK + password) credentials of a user.
#[derive(Debug, Clone)]
pub struct LocalCredentials {
    pub password_hash: Option<String>,
    pub mfa_enabled: bool,
    pub totp_secret: Option<String>,
}

/// Identity mode and Google sign-up policy of the installation.
#[derive(Debug, Clone)]
pub struct IdentitySignupSettings {
    pub identity_mode: String,
    pub google_signup_policy: Option<String>,
}

/// Pending, unexpired standalone invitation.
#[derive(Debug, Clone)]
pub struct PendingInvitation {
    pub id: Uuid,
    pub full_name: String,
    pub branch_id: Option<Uuid>,
    pub department_id: Option<Uuid>,
    pub supervisor_id: Option<Uuid>,
}

/// Input for [`UsersRepository::create_standalone_invitation`].
#[derive(Debug, Clone)]
pub struct NewStandaloneInvitation<'a> {
    pub email: &'a str,
    pub full_name: &'a str,
    pub role_code: &'a str,
    pub branch_id: Option<Uuid>,
    pub department_id: Option<Uuid>,
    pub supervisor_id: Option<Uuid>,
    pub invited_by: Uuid,
    pub token_hash: &'a str,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct UsersRepository {
    pool: PgPool,
}

impl UsersRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    // ---------------------------------------------------------------------
    // Sessions & login attempts
    // ---------------------------------------------------------------------

    pub async fn upsert_session(&self, session_id: &str, user_id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO user_sessions (session_id, user_id)
            VALUES ($1, $2)
            ON CONFLICT (session_id) DO UPDATE SET user_id = EXCLUDED.user_id
            "#,
            session_id,
            user_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn session_ids_for_user(&self, user_id: Uuid) -> Result<Vec<String>, sqlx::Error> {
        sqlx::query_scalar!(
            "SELECT session_id FROM user_sessions WHERE user_id = $1",
            user_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn delete_user_sessions(&self, user_id: Uuid) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!("DELETE FROM user_sessions WHERE user_id = $1", user_id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected())
    }

    pub async fn session_exists(&self, session_id: &str) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM user_sessions WHERE session_id = $1) AS "exists!""#,
            session_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn count_recent_failed_attempts(
        &self,
        identifier: &str,
        since: DateTime<Utc>,
    ) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!"
            FROM login_attempts
            WHERE identifier = $1
              AND succeeded = FALSE
              AND attempted_at >= $2
            "#,
            identifier,
            since as _,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn record_login_attempt(
        &self,
        identifier: &str,
        succeeded: bool,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "INSERT INTO login_attempts (identifier, succeeded) VALUES ($1, $2)",
            identifier,
            succeeded,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn clear_failed_attempts(&self, identifier: &str) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            "DELETE FROM login_attempts WHERE identifier = $1 AND succeeded = FALSE",
            identifier,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    // ---------------------------------------------------------------------
    // Local credentials, MFA & password reset
    // ---------------------------------------------------------------------

    pub async fn upsert_local_password(
        &self,
        user_id: Uuid,
        nik: &str,
        password_hash: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO user_identities (
                user_id,
                provider,
                provider_subject,
                password_hash,
                is_active
            )
            VALUES ($1, 'local', $2, $3, TRUE)
            ON CONFLICT (provider, provider_subject) DO UPDATE SET
                password_hash = EXCLUDED.password_hash,
                is_active = TRUE,
                revoked_at = NULL
            "#,
            user_id,
            nik,
            password_hash,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn local_credentials(
        &self,
        user_id: Uuid,
    ) -> Result<Option<LocalCredentials>, sqlx::Error> {
        sqlx::query_as!(
            LocalCredentials,
            r#"
            SELECT password_hash, mfa_enabled, totp_secret
            FROM user_identities
            WHERE user_id = $1 AND provider = 'local' AND is_active = TRUE
            "#,
            user_id,
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn enable_mfa_totp(
        &self,
        user_id: Uuid,
        totp_secret: &str,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE user_identities
            SET mfa_enabled = TRUE, totp_secret = $2
            WHERE user_id = $1 AND provider = 'local' AND is_active = TRUE
            "#,
            user_id,
            totp_secret,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn insert_password_reset_token(
        &self,
        user_id: Uuid,
        token_hash: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO password_reset_tokens (user_id, token_hash, expires_at)
            VALUES ($1, $2, $3)
            "#,
            user_id,
            token_hash,
            expires_at as _,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Marks an unused, unexpired reset token as used and returns its owner.
    pub async fn consume_password_reset_token(
        &self,
        token_hash: &str,
    ) -> Result<Option<Uuid>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            UPDATE password_reset_tokens
            SET used_at = NOW()
            WHERE token_hash = $1
              AND used_at IS NULL
              AND expires_at > NOW()
            RETURNING user_id
            "#,
            token_hash,
        )
        .fetch_optional(&self.pool)
        .await
    }

    // ---------------------------------------------------------------------
    // Identity lifecycle
    // ---------------------------------------------------------------------

    pub async fn has_revoked_google_identity(&self, user_id: Uuid) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM user_identities
                WHERE user_id = $1
                  AND provider = 'google'
                  AND (is_active = FALSE OR revoked_at IS NOT NULL)
            ) AS "exists!"
            "#,
            user_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn count_active_identities(&self, user_id: Uuid) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!"
            FROM user_identities
            WHERE user_id = $1 AND is_active = TRUE
            "#,
            user_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn revoke_identity_provider(
        &self,
        user_id: Uuid,
        provider: &str,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE user_identities
            SET is_active = FALSE, revoked_at = NOW()
            WHERE user_id = $1 AND provider = $2 AND is_active = TRUE
            "#,
            user_id,
            provider,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn mark_user_inactive(&self, user_id: Uuid) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            "UPDATE users SET status = 'inactive' WHERE id = $1",
            user_id
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn revoke_all_identities(&self, user_id: Uuid) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE user_identities
            SET is_active = FALSE, revoked_at = NOW()
            WHERE user_id = $1 AND is_active = TRUE
            "#,
            user_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    // ---------------------------------------------------------------------
    // Standalone identity mode (Mode 3)
    // ---------------------------------------------------------------------

    pub async fn enable_standalone_mode(&self) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE installation_settings
            SET identity_mode = 'standalone',
                settings_json = jsonb_set(
                    COALESCE(settings_json, '{}'::jsonb),
                    '{google_signup_policy}',
                    '"invitation_only"'::jsonb,
                    true
                )
            WHERE singleton_key = TRUE
            "#,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn create_org_unit(
        &self,
        unit_type: &str,
        name: &str,
        parent_unit_id: Option<Uuid>,
    ) -> Result<Uuid, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            INSERT INTO organizational_units (type, name, parent_unit_id, status)
            VALUES ($1, $2, $3, 'active')
            RETURNING id
            "#,
            unit_type,
            name,
            parent_unit_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn create_standalone_invitation(
        &self,
        input: NewStandaloneInvitation<'_>,
    ) -> Result<Uuid, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            INSERT INTO standalone_invitations (
                email, full_name, role_code, branch_id, department_id,
                supervisor_id, invited_by, token_hash, status, expires_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'pending', $9)
            RETURNING id
            "#,
            input.email,
            input.full_name,
            input.role_code,
            input.branch_id,
            input.department_id,
            input.supervisor_id,
            input.invited_by,
            input.token_hash,
            input.expires_at as _,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn identity_signup_settings(&self) -> Result<IdentitySignupSettings, sqlx::Error> {
        sqlx::query_as!(
            IdentitySignupSettings,
            r#"
            SELECT identity_mode, settings_json->>'google_signup_policy' AS google_signup_policy
            FROM installation_settings
            WHERE singleton_key = TRUE
            "#,
        )
        .fetch_one(&self.pool)
        .await
    }

    /// Pool-backed variant of [`Self::find_active_user_id_by_email`].
    pub async fn active_user_id_by_email(
        &self,
        normalized_email: &str,
    ) -> Result<Option<Uuid>, sqlx::Error> {
        Self::find_active_user_id_by_email(&self.pool, normalized_email).await
    }

    /// Looks up an active user by lower-cased email.
    pub async fn find_active_user_id_by_email(
        executor: impl PgExecutor<'_>,
        normalized_email: &str,
    ) -> Result<Option<Uuid>, sqlx::Error> {
        sqlx::query_scalar!(
            "SELECT id FROM users WHERE LOWER(email) = $1 AND status = 'active'",
            normalized_email,
        )
        .fetch_optional(executor)
        .await
    }

    pub async fn link_google_identity_if_absent(
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        google_sub: &str,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            INSERT INTO user_identities (user_id, provider, provider_subject, is_active)
            VALUES ($1, 'google', $2, TRUE)
            ON CONFLICT (provider, provider_subject) DO NOTHING
            "#,
            user_id,
            google_sub,
        )
        .execute(executor)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn pending_invitation_by_email(
        executor: impl PgExecutor<'_>,
        normalized_email: &str,
    ) -> Result<Option<PendingInvitation>, sqlx::Error> {
        sqlx::query_as!(
            PendingInvitation,
            r#"
            SELECT id, full_name, branch_id, department_id, supervisor_id
            FROM standalone_invitations
            WHERE LOWER(email) = $1
              AND status = 'pending'
              AND expires_at > NOW()
            ORDER BY created_at DESC
            LIMIT 1
            "#,
            normalized_email,
        )
        .fetch_optional(executor)
        .await
    }

    pub async fn insert_standalone_user(
        executor: impl PgExecutor<'_>,
        nik: &str,
        email: &str,
        full_name: &str,
        branch_id: Option<Uuid>,
        dept_id: Option<Uuid>,
    ) -> Result<Uuid, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            INSERT INTO users (nik, email, full_name, status, primary_branch_id, primary_dept_id)
            VALUES ($1, $2, $3, 'active', $4, $5)
            RETURNING id
            "#,
            nik,
            email,
            full_name,
            branch_id,
            dept_id,
        )
        .fetch_one(executor)
        .await
    }

    pub async fn insert_google_identity(
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        google_sub: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO user_identities (user_id, provider, provider_subject, is_active)
            VALUES ($1, 'google', $2, TRUE)
            "#,
            user_id,
            google_sub,
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn insert_direct_report_override(
        executor: impl PgExecutor<'_>,
        employee_id: Uuid,
        manager_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO reporting_relationships (employee_id, manager_id, relationship_type, source)
            VALUES ($1, $2, 'direct', 'admin_override')
            "#,
            employee_id,
            manager_id,
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn mark_invitation_accepted(
        executor: impl PgExecutor<'_>,
        invitation_id: Uuid,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE standalone_invitations
            SET status = 'accepted', accepted_at = NOW()
            WHERE id = $1
            "#,
            invitation_id,
        )
        .execute(executor)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn insert_recovery_token(
        &self,
        user_id: Uuid,
        token_hash: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO standalone_recovery_tokens (user_id, token_hash, expires_at)
            VALUES ($1, $2, $3)
            "#,
            user_id,
            token_hash,
            expires_at as _,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // ---------------------------------------------------------------------
    // External IdP (Mode 2) & identity migration
    // ---------------------------------------------------------------------

    pub async fn save_external_idp_config(&self, config: JsonValue) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE installation_settings
            SET settings_json = jsonb_set(
                COALESCE(settings_json, '{}'::jsonb),
                '{external_idp}',
                $1,
                true
            )
            WHERE singleton_key = TRUE
            "#,
            config,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn upsert_scim_user(
        executor: impl PgExecutor<'_>,
        nik: &str,
        email: &str,
        full_name: &str,
    ) -> Result<Uuid, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            INSERT INTO users (nik, email, full_name, status)
            VALUES ($1, $2, $3, 'active')
            ON CONFLICT (email) DO UPDATE SET full_name = EXCLUDED.full_name, status = 'active'
            RETURNING id
            "#,
            nik,
            email,
            full_name,
        )
        .fetch_one(executor)
        .await
    }

    pub async fn upsert_active_identity(
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        provider: &str,
        subject: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO user_identities (user_id, provider, provider_subject, is_active)
            VALUES ($1, $2, $3, TRUE)
            ON CONFLICT (provider, provider_subject) DO UPDATE SET is_active = TRUE, revoked_at = NULL
            "#,
            user_id,
            provider,
            subject,
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    /// Pool-backed variant of [`Self::list_active_identity_subjects`].
    pub async fn active_identity_subjects(
        &self,
    ) -> Result<Vec<(String, String, Uuid)>, sqlx::Error> {
        Self::list_active_identity_subjects(&self.pool).await
    }

    /// Returns `(provider, provider_subject, user_id)` for every active identity.
    pub async fn list_active_identity_subjects(
        executor: impl PgExecutor<'_>,
    ) -> Result<Vec<(String, String, Uuid)>, sqlx::Error> {
        let rows = sqlx::query!(
            "SELECT provider, provider_subject, user_id FROM user_identities WHERE is_active = TRUE"
        )
        .fetch_all(executor)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.provider, r.provider_subject, r.user_id))
            .collect())
    }

    pub async fn revoke_other_provider_identities(
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        keep_provider: &str,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE user_identities
            SET is_active = FALSE, revoked_at = NOW()
            WHERE user_id = $1 AND provider <> $2
            "#,
            user_id,
            keep_provider,
        )
        .execute(executor)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn rebind_identity(
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        provider: &str,
        subject: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO user_identities (user_id, provider, provider_subject, is_active)
            VALUES ($1, $2, $3, TRUE)
            ON CONFLICT (provider, provider_subject) DO UPDATE
                SET user_id = EXCLUDED.user_id, is_active = TRUE, revoked_at = NULL
            "#,
            user_id,
            provider,
            subject,
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn set_identity_mode(
        executor: impl PgExecutor<'_>,
        identity_mode: &str,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE installation_settings
            SET identity_mode = $1
            WHERE singleton_key = TRUE
            "#,
            identity_mode,
        )
        .execute(executor)
        .await?;
        Ok(res.rows_affected())
    }
}
