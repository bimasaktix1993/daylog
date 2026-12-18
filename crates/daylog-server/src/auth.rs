use std::str::FromStr;

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use chrono::{Duration, Utc};
use daylog_db::{CreateUserIdentity, User, UserIdentityRepository, UserRepository};
use daylog_integrations::google_oidc::{GoogleOidcClient, GoogleOidcError};
use rand::RngCore;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use thiserror::Error;
use totp_rs::{Algorithm, Secret, TOTP};
use tower_sessions::cookie::SameSite;
use tower_sessions::session::Id as SessionId;
use tower_sessions::{Expiry, Session, SessionManagerLayer, SessionStore};
use tower_sessions_sqlx_store::PostgresStore;
use uuid::Uuid;

pub const SESSION_USER_ID_KEY: &str = "auth_user_id";

#[derive(Debug, Clone)]
pub struct AuthPolicy {
    pub max_failed_attempts: i64,
    pub lockout_duration: Duration,
    pub reset_token_ttl: Duration,
}

impl Default for AuthPolicy {
    fn default() -> Self {
        Self {
            max_failed_attempts: 5,
            lockout_duration: Duration::minutes(15),
            reset_token_ttl: Duration::minutes(30),
        }
    }
}

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("Akun Anda sudah tidak aktif. Hubungi Administrator.")]
    AccountInactive,
    #[error("invalid NIK or password")]
    InvalidCredentials,
    #[error("too many failed login attempts; account temporarily locked")]
    LockedOut,
    #[error("invalid or expired password reset token")]
    InvalidResetToken,
    #[error("MFA TOTP code required or invalid")]
    InvalidTotpCode,
    #[error("cannot remove the last active login method")]
    CannotRemoveLastLoginMethod,
    #[error("user not provisioned for Google SSO auto-linking")]
    UserNotProvisioned,
    #[error("login identity has been revoked")]
    IdentityRevoked,
    #[error("Google OIDC verification failed: {0}")]
    GoogleOidc(#[from] GoogleOidcError),
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    #[error("session error: {0}")]
    Session(String),
    #[error("password hashing error: {0}")]
    PasswordHash(String),
}

pub fn build_session_layer(store: PostgresStore) -> SessionManagerLayer<PostgresStore> {
    SessionManagerLayer::new(store)
        .with_name("daylog_session")
        .with_http_only(true)
        .with_secure(true)
        .with_same_site(SameSite::Lax)
        .with_expiry(Expiry::OnInactivity(time::Duration::hours(24)))
}

pub fn hash_password(plain: &str) -> Result<String, AuthError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(plain.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AuthError::PasswordHash(e.to_string()))
}

pub fn verify_password(plain: &str, hash: &str) -> Result<bool, AuthError> {
    let parsed = PasswordHash::new(hash).map_err(|e| AuthError::PasswordHash(e.to_string()))?;
    Ok(Argon2::default()
        .verify_password(plain.as_bytes(), &parsed)
        .is_ok())
}

pub fn generate_totp_secret() -> String {
    Secret::generate_secret().to_encoded().to_string()
}

pub fn verify_totp_code(secret_base32: &str, code: &str) -> Result<bool, AuthError> {
    let bytes = Secret::Encoded(secret_base32.to_string())
        .to_bytes()
        .map_err(|_| AuthError::InvalidTotpCode)?;
    let totp = TOTP::new(
        Algorithm::SHA1,
        6,
        1,
        30,
        bytes,
        Some("Daylog".to_string()),
        "daylog-user".to_string(),
    )
    .map_err(|_| AuthError::InvalidTotpCode)?;
    totp.check_current(code)
        .map_err(|_| AuthError::InvalidTotpCode)
}

fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

fn generate_random_token_hex() -> String {
    let mut buf = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut buf);
    hex::encode(buf)
}

pub struct AuthService<'a> {
    pool: &'a PgPool,
    session_store: &'a PostgresStore,
    policy: AuthPolicy,
}

impl<'a> AuthService<'a> {
    pub fn new(pool: &'a PgPool, session_store: &'a PostgresStore, policy: AuthPolicy) -> Self {
        Self {
            pool,
            session_store,
            policy,
        }
    }

    async fn establish_session(&self, user_id: Uuid, session: &Session) -> Result<(), AuthError> {
        session
            .insert(SESSION_USER_ID_KEY, user_id)
            .await
            .map_err(|e| AuthError::Session(e.to_string()))?;
        session
            .save()
            .await
            .map_err(|e| AuthError::Session(e.to_string()))?;

        let sid = session
            .id()
            .ok_or_else(|| AuthError::Session("session missing ID after save".to_string()))?
            .to_string();

        sqlx::query(
            r#"
            INSERT INTO user_sessions (session_id, user_id)
            VALUES ($1, $2)
            ON CONFLICT (session_id) DO UPDATE SET user_id = EXCLUDED.user_id
            "#,
        )
        .bind(sid)
        .bind(user_id)
        .execute(self.pool)
        .await?;

        Ok(())
    }

    pub async fn login_with_google(
        &self,
        oidc: &GoogleOidcClient,
        authorization_code: &str,
        session: &Session,
    ) -> Result<User, AuthError> {
        let verified = oidc.exchange_and_verify(authorization_code).await?;

        let users = UserRepository::new(self.pool);
        let identities = UserIdentityRepository::new(self.pool);

        let user = if let Some(existing_identity) = identities
            .find_by_provider_subject("google", &verified.sub)
            .await
            .map_err(|e| match e {
                daylog_db::DbError::Sqlx(se) => AuthError::Db(se),
            })? {
            let existing_user = users
                .find_by_id(existing_identity.user_id)
                .await
                .map_err(|e| match e {
                    daylog_db::DbError::Sqlx(se) => AuthError::Db(se),
                })?
                .ok_or(AuthError::UserNotProvisioned)?;

            if existing_user.status != "active" {
                self.revoke_all_user_sessions(existing_user.id).await?;
                return Err(AuthError::AccountInactive);
            }

            if !existing_identity.is_active || existing_identity.revoked_at.is_some() {
                return Err(AuthError::IdentityRevoked);
            }

            existing_user
        } else {
            // Anti-account takeover: auto-link ONLY to an existing provisioned active employee
            // matching the verified Workspace email, and never silently re-link an explicitly
            // revoked Google identity.
            let provisioned = users
                .find_by_email(&verified.email)
                .await
                .map_err(|e| match e {
                    daylog_db::DbError::Sqlx(se) => AuthError::Db(se),
                })?
                .ok_or(AuthError::UserNotProvisioned)?;

            if provisioned.status != "active" {
                return Err(AuthError::AccountInactive);
            }

            let has_revoked_google: bool = sqlx::query_scalar(
                r#"
                SELECT EXISTS (
                    SELECT 1
                    FROM user_identities
                    WHERE user_id = $1
                      AND provider = 'google'
                      AND (is_active = FALSE OR revoked_at IS NOT NULL)
                )
                "#,
            )
            .bind(provisioned.id)
            .fetch_one(self.pool)
            .await?;

            if has_revoked_google {
                return Err(AuthError::IdentityRevoked);
            }

            identities
                .create(CreateUserIdentity {
                    user_id: provisioned.id,
                    provider: "google".to_string(),
                    provider_subject: verified.sub,
                    password_hash: None,
                    mfa_enabled: false,
                })
                .await
                .map_err(|e| match e {
                    daylog_db::DbError::Sqlx(se) => AuthError::Db(se),
                })?;

            provisioned
        };

        if user.status != "active" {
            self.revoke_all_user_sessions(user.id).await?;
            return Err(AuthError::AccountInactive);
        }

        self.establish_session(user.id, session).await?;
        Ok(user)
    }

    pub async fn set_local_password(
        &self,
        user_id: Uuid,
        nik: &str,
        plain_password: &str,
    ) -> Result<(), AuthError> {
        let hash = hash_password(plain_password)?;
        sqlx::query(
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
        )
        .bind(user_id)
        .bind(nik)
        .bind(hash)
        .execute(self.pool)
        .await?;
        Ok(())
    }

    async fn is_locked_out(&self, identifier: &str) -> Result<bool, AuthError> {
        let cutoff = Utc::now() - self.policy.lockout_duration;
        let failed_count: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
            FROM login_attempts
            WHERE identifier = $1
              AND succeeded = FALSE
              AND attempted_at >= $2
            "#,
        )
        .bind(identifier)
        .bind(cutoff)
        .fetch_one(self.pool)
        .await?;
        Ok(failed_count >= self.policy.max_failed_attempts)
    }

    async fn record_login_attempt(
        &self,
        identifier: &str,
        succeeded: bool,
    ) -> Result<(), AuthError> {
        sqlx::query("INSERT INTO login_attempts (identifier, succeeded) VALUES ($1, $2)")
            .bind(identifier)
            .bind(succeeded)
            .execute(self.pool)
            .await?;
        Ok(())
    }

    async fn clear_failed_attempts(&self, identifier: &str) -> Result<(), AuthError> {
        sqlx::query("DELETE FROM login_attempts WHERE identifier = $1 AND succeeded = FALSE")
            .bind(identifier)
            .execute(self.pool)
            .await?;
        Ok(())
    }

    pub async fn login_with_local_nik(
        &self,
        nik: &str,
        plain_password: &str,
        totp_code: Option<&str>,
        session: &Session,
    ) -> Result<User, AuthError> {
        if self.is_locked_out(nik).await? {
            return Err(AuthError::LockedOut);
        }

        let users = UserRepository::new(self.pool);
        let Some(user) = users.find_by_nik(nik).await.map_err(|e| match e {
            daylog_db::DbError::Sqlx(se) => AuthError::Db(se),
        })?
        else {
            self.record_login_attempt(nik, false).await?;
            return Err(AuthError::InvalidCredentials);
        };

        if user.status != "active" {
            self.revoke_all_user_sessions(user.id).await?;
            return Err(AuthError::AccountInactive);
        }

        let row: Option<(Option<String>, bool, Option<String>)> = sqlx::query_as(
            r#"
            SELECT password_hash, mfa_enabled, totp_secret
            FROM user_identities
            WHERE user_id = $1 AND provider = 'local' AND is_active = TRUE
            "#,
        )
        .bind(user.id)
        .fetch_optional(self.pool)
        .await?;

        let Some((Some(password_hash), mfa_enabled, totp_secret)) = row else {
            self.record_login_attempt(nik, false).await?;
            return Err(AuthError::InvalidCredentials);
        };

        if !verify_password(plain_password, &password_hash)? {
            self.record_login_attempt(nik, false).await?;
            return Err(AuthError::InvalidCredentials);
        }

        if mfa_enabled {
            let valid = match (totp_secret.as_deref(), totp_code) {
                (Some(secret), Some(code)) => verify_totp_code(secret, code).unwrap_or(false),
                _ => false,
            };
            if !valid {
                self.record_login_attempt(nik, false).await?;
                return Err(AuthError::InvalidTotpCode);
            }
        }

        self.clear_failed_attempts(nik).await?;
        self.record_login_attempt(nik, true).await?;
        self.establish_session(user.id, session).await?;
        Ok(user)
    }

    pub async fn enable_mfa_totp(
        &self,
        user_id: Uuid,
        secret_base32: &str,
    ) -> Result<(), AuthError> {
        sqlx::query(
            r#"
            UPDATE user_identities
            SET mfa_enabled = TRUE, totp_secret = $2
            WHERE user_id = $1 AND provider = 'local' AND is_active = TRUE
            "#,
        )
        .bind(user_id)
        .bind(secret_base32)
        .execute(self.pool)
        .await?;
        Ok(())
    }

    pub async fn create_password_reset_token(&self, user_id: Uuid) -> Result<String, AuthError> {
        let raw_token = generate_random_token_hex();
        let token_hash = sha256_hex(&raw_token);
        let expires_at = Utc::now() + self.policy.reset_token_ttl;

        sqlx::query(
            r#"
            INSERT INTO password_reset_tokens (user_id, token_hash, expires_at)
            VALUES ($1, $2, $3)
            "#,
        )
        .bind(user_id)
        .bind(token_hash)
        .bind(expires_at)
        .execute(self.pool)
        .await?;

        Ok(raw_token)
    }

    pub async fn reset_password_with_token(
        &self,
        raw_token: &str,
        new_password: &str,
    ) -> Result<(), AuthError> {
        let token_hash = sha256_hex(raw_token);
        let user_id: Option<Uuid> = sqlx::query_scalar(
            r#"
            UPDATE password_reset_tokens
            SET used_at = NOW()
            WHERE token_hash = $1
              AND used_at IS NULL
              AND expires_at > NOW()
            RETURNING user_id
            "#,
        )
        .bind(token_hash)
        .fetch_optional(self.pool)
        .await?;

        let user_id = user_id.ok_or(AuthError::InvalidResetToken)?;
        let users = UserRepository::new(self.pool);
        let user = users
            .find_by_id(user_id)
            .await
            .map_err(|e| match e {
                daylog_db::DbError::Sqlx(se) => AuthError::Db(se),
            })?
            .ok_or(AuthError::InvalidResetToken)?;

        self.set_local_password(user.id, &user.nik, new_password)
            .await?;
        self.clear_failed_attempts(&user.nik).await?;
        self.revoke_all_user_sessions(user.id).await?;
        Ok(())
    }

    pub async fn unlink_identity(&self, user_id: Uuid, provider: &str) -> Result<(), AuthError> {
        let active_count: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
            FROM user_identities
            WHERE user_id = $1 AND is_active = TRUE
            "#,
        )
        .bind(user_id)
        .fetch_one(self.pool)
        .await?;

        if active_count <= 1 {
            return Err(AuthError::CannotRemoveLastLoginMethod);
        }

        sqlx::query(
            r#"
            UPDATE user_identities
            SET is_active = FALSE, revoked_at = NOW()
            WHERE user_id = $1 AND provider = $2 AND is_active = TRUE
            "#,
        )
        .bind(user_id)
        .bind(provider)
        .execute(self.pool)
        .await?;

        Ok(())
    }

    pub async fn revoke_all_user_sessions(&self, user_id: Uuid) -> Result<u64, AuthError> {
        let session_ids: Vec<String> =
            sqlx::query_scalar("SELECT session_id FROM user_sessions WHERE user_id = $1")
                .bind(user_id)
                .fetch_all(self.pool)
                .await?;

        let mut revoked = 0u64;
        for sid_str in &session_ids {
            if let Ok(sid) = SessionId::from_str(sid_str) {
                self.session_store
                    .delete(&sid)
                    .await
                    .map_err(|e| AuthError::Session(e.to_string()))?;
            }
            revoked += 1;
        }

        sqlx::query("DELETE FROM user_sessions WHERE user_id = $1")
            .bind(user_id)
            .execute(self.pool)
            .await?;

        Ok(revoked)
    }

    pub async fn deactivate_user(&self, user_id: Uuid) -> Result<u64, AuthError> {
        sqlx::query("UPDATE users SET status = 'inactive' WHERE id = $1")
            .bind(user_id)
            .execute(self.pool)
            .await?;

        sqlx::query(
            r#"
            UPDATE user_identities
            SET is_active = FALSE, revoked_at = NOW()
            WHERE user_id = $1 AND is_active = TRUE
            "#,
        )
        .bind(user_id)
        .execute(self.pool)
        .await?;

        self.revoke_all_user_sessions(user_id).await
    }

    pub async fn is_session_active(&self, session_id: &str) -> Result<bool, AuthError> {
        let tracked: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM user_sessions WHERE session_id = $1)")
                .bind(session_id)
                .fetch_one(self.pool)
                .await?;

        if !tracked {
            return Ok(false);
        }

        let sid = SessionId::from_str(session_id).map_err(|e| AuthError::Session(e.to_string()))?;
        let record = self
            .session_store
            .load(&sid)
            .await
            .map_err(|e| AuthError::Session(e.to_string()))?;

        Ok(record.is_some())
    }
}
