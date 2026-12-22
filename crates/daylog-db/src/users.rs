//! Repository queries and SQL definitions for the `users` domain.

use sqlx::PgPool;

use sqlx::{
    postgres::PgArguments,
    query::{Query, QueryAs, QueryScalar},
    FromRow, Postgres,
};

#[inline]
pub fn query<'q>(sql: &'q str) -> Query<'q, Postgres, PgArguments> {
    sqlx::query(sql)
}

#[inline]
pub fn query_as<'q, DB, O>(sql: &'q str) -> QueryAs<'q, DB, O, DB::Arguments<'q>>
where
    DB: sqlx::Database,
    O: for<'r> FromRow<'r, DB::Row>,
{
    sqlx::query_as(sql)
}

#[inline]
pub fn query_scalar<'q, DB, O>(sql: &'q str) -> QueryScalar<'q, DB, O, DB::Arguments<'q>>
where
    DB: sqlx::Database,
    (O,): for<'r> FromRow<'r, DB::Row>,
{
    sqlx::query_scalar(sql)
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
}

pub const SQL_AUTH_01: &str = r#"
            INSERT INTO user_sessions (session_id, user_id)
            VALUES ($1, $2)
            ON CONFLICT (session_id) DO UPDATE SET user_id = EXCLUDED.user_id
            "#;

pub const SQL_AUTH_02: &str = r#"
                SELECT EXISTS (
                    SELECT 1
                    FROM user_identities
                    WHERE user_id = $1
                      AND provider = 'google'
                      AND (is_active = FALSE OR revoked_at IS NOT NULL)
                )
                "#;

pub const SQL_AUTH_03: &str = r#"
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
            "#;

pub const SQL_AUTH_04: &str = r#"
            SELECT COUNT(*)
            FROM login_attempts
            WHERE identifier = $1
              AND succeeded = FALSE
              AND attempted_at >= $2
            "#;

pub const SQL_AUTH_05: &str = "INSERT INTO login_attempts (identifier, succeeded) VALUES ($1, $2)";

pub const SQL_AUTH_06: &str =
    "DELETE FROM login_attempts WHERE identifier = $1 AND succeeded = FALSE";

pub const SQL_AUTH_07: &str = r#"
            SELECT password_hash, mfa_enabled, totp_secret
            FROM user_identities
            WHERE user_id = $1 AND provider = 'local' AND is_active = TRUE
            "#;

pub const SQL_AUTH_08: &str = r#"
            UPDATE user_identities
            SET mfa_enabled = TRUE, totp_secret = $2
            WHERE user_id = $1 AND provider = 'local' AND is_active = TRUE
            "#;

pub const SQL_AUTH_09: &str = r#"
            INSERT INTO password_reset_tokens (user_id, token_hash, expires_at)
            VALUES ($1, $2, $3)
            "#;

pub const SQL_AUTH_10: &str = r#"
            UPDATE password_reset_tokens
            SET used_at = NOW()
            WHERE token_hash = $1
              AND used_at IS NULL
              AND expires_at > NOW()
            RETURNING user_id
            "#;

pub const SQL_AUTH_11: &str = r#"
            SELECT COUNT(*)
            FROM user_identities
            WHERE user_id = $1 AND is_active = TRUE
            "#;

pub const SQL_AUTH_12: &str = r#"
            UPDATE user_identities
            SET is_active = FALSE, revoked_at = NOW()
            WHERE user_id = $1 AND provider = $2 AND is_active = TRUE
            "#;

pub const SQL_AUTH_13: &str = "SELECT session_id FROM user_sessions WHERE user_id = $1";

pub const SQL_AUTH_14: &str = "DELETE FROM user_sessions WHERE user_id = $1";

pub const SQL_AUTH_15: &str = "UPDATE users SET status = 'inactive' WHERE id = $1";

pub const SQL_AUTH_16: &str = r#"
            UPDATE user_identities
            SET is_active = FALSE, revoked_at = NOW()
            WHERE user_id = $1 AND is_active = TRUE
            "#;

pub const SQL_AUTH_17: &str = "SELECT EXISTS (SELECT 1 FROM user_sessions WHERE session_id = $1)";

pub const SQL_STANDALONE_AUTH_01: &str = r#"
            UPDATE installation_settings
            SET identity_mode = 'standalone',
                settings_json = jsonb_set(
                    COALESCE(settings_json, '{}'::jsonb),
                    '{google_signup_policy}',
                    '"invitation_only"'::jsonb,
                    true
                )
            WHERE singleton_key = TRUE
            "#;

pub const SQL_STANDALONE_AUTH_02: &str = r#"
            INSERT INTO organizational_units (type, name, parent_unit_id, status)
            VALUES ($1, $2, $3, 'active')
            RETURNING id
            "#;

pub const SQL_STANDALONE_AUTH_03: &str = r#"
            INSERT INTO standalone_invitations (
                email, full_name, role_code, branch_id, department_id,
                supervisor_id, invited_by, token_hash, status, expires_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'pending', $9)
            RETURNING id
            "#;

pub const SQL_STANDALONE_AUTH_04: &str = r#"
            SELECT identity_mode, settings_json->>'google_signup_policy' AS google_signup_policy
            FROM installation_settings
            WHERE singleton_key = TRUE
            "#;

pub const SQL_STANDALONE_AUTH_05: &str =
    r#"SELECT id FROM users WHERE LOWER(email) = $1 AND status = 'active'"#;

pub const SQL_STANDALONE_AUTH_06: &str = r#"
                INSERT INTO user_identities (user_id, provider, provider_subject, is_active)
                VALUES ($1, 'google', $2, TRUE)
                ON CONFLICT (provider, provider_subject) DO NOTHING
                "#;

pub const SQL_STANDALONE_AUTH_07: &str = r#"
            SELECT id, full_name, branch_id, department_id, supervisor_id
            FROM standalone_invitations
            WHERE LOWER(email) = $1
              AND status = 'pending'
              AND expires_at > NOW()
            ORDER BY created_at DESC
            LIMIT 1
            "#;

pub const SQL_STANDALONE_AUTH_08: &str = r#"
            INSERT INTO users (nik, email, full_name, status, primary_branch_id, primary_dept_id)
            VALUES ($1, $2, $3, 'active', $4, $5)
            RETURNING id
            "#;

pub const SQL_STANDALONE_AUTH_09: &str = r#"
            INSERT INTO user_identities (user_id, provider, provider_subject, is_active)
            VALUES ($1, 'google', $2, TRUE)
            "#;

pub const SQL_STANDALONE_AUTH_10: &str = r#"
                INSERT INTO reporting_relationships (employee_id, manager_id, relationship_type, source)
                VALUES ($1, $2, 'direct', 'admin_override')
                "#;

pub const SQL_STANDALONE_AUTH_11: &str = r#"
                UPDATE standalone_invitations
                SET status = 'accepted', accepted_at = NOW()
                WHERE id = $1
                "#;

pub const SQL_STANDALONE_AUTH_12: &str =
    r#"SELECT id FROM users WHERE LOWER(email) = $1 AND status = 'active'"#;

pub const SQL_STANDALONE_AUTH_13: &str = r#"
            INSERT INTO standalone_recovery_tokens (user_id, token_hash, expires_at)
            VALUES ($1, $2, $3)
            "#;

pub const SQL_EXTERNAL_IDP_01: &str = r#"
            UPDATE installation_settings
            SET settings_json = jsonb_set(
                COALESCE(settings_json, '{}'::jsonb),
                '{external_idp}',
                $1,
                true
            )
            WHERE singleton_key = TRUE
            "#;

pub const SQL_EXTERNAL_IDP_02: &str = r#"
            INSERT INTO users (nik, email, full_name, status)
            VALUES ($1, $2, $3, 'active')
            ON CONFLICT (email) DO UPDATE SET full_name = EXCLUDED.full_name, status = 'active'
            RETURNING id
            "#;

pub const SQL_EXTERNAL_IDP_03: &str = r#"
            INSERT INTO user_identities (user_id, provider, provider_subject, is_active)
            VALUES ($1, $2, $3, TRUE)
            ON CONFLICT (provider, provider_subject) DO UPDATE SET is_active = TRUE, revoked_at = NULL
            "#;

pub const SQL_EXTERNAL_IDP_04: &str =
    r#"SELECT provider, provider_subject, user_id FROM user_identities WHERE is_active = TRUE"#;

pub const SQL_EXTERNAL_IDP_05: &str = r#"
                UPDATE user_identities
                SET is_active = FALSE, revoked_at = NOW()
                WHERE user_id = $1 AND provider <> $2
                "#;

pub const SQL_EXTERNAL_IDP_06: &str = r#"
                INSERT INTO user_identities (user_id, provider, provider_subject, is_active)
                VALUES ($1, $2, $3, TRUE)
                ON CONFLICT (provider, provider_subject) DO UPDATE
                    SET user_id = EXCLUDED.user_id, is_active = TRUE, revoked_at = NULL
                "#;

pub const SQL_EXTERNAL_IDP_07: &str = r#"
            UPDATE installation_settings
            SET identity_mode = $1
            WHERE singleton_key = TRUE
            "#;

pub const SQL_EXTERNAL_IDP_08: &str =
    r#"SELECT provider, provider_subject, user_id FROM user_identities WHERE is_active = TRUE"#;
