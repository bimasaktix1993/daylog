#![deny(clippy::unwrap_used)]
#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod ai;
pub mod audit;
pub mod collaboration;
pub mod comparator;
pub mod diary;
pub mod integrations;
pub mod mcp;
pub mod notifications;
pub mod org;
pub mod search;
pub mod users;

use chrono::{DateTime, Utc};
use serde_json::Value as JsonValue;
use sqlx::migrate::Migrator;
use sqlx::PgPool;
use thiserror::Error;
use uuid::Uuid;

pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

#[derive(Debug, Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),
}

pub type DbResult<T> = Result<T, DbError>;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct InstallationSettings {
    pub id: Uuid,
    pub organization_name: String,
    pub default_timezone: String,
    pub identity_mode: String,
    pub google_sso_enabled: bool,
    pub google_allowed_domains: Vec<String>,
    pub local_auth_enabled: bool,
    pub edit_lock_hours_after_day_end: i32,
    pub work_days: Vec<i16>,
    pub diary_retention_days: i32,
    pub audit_log_retention_days: i32,
    pub ai_daily_quota_per_user: i32,
    pub settings_json: JsonValue,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct UpsertInstallationSettings {
    pub organization_name: String,
    pub default_timezone: String,
    pub identity_mode: String,
    pub google_sso_enabled: bool,
    pub google_allowed_domains: Vec<String>,
    pub local_auth_enabled: bool,
    pub edit_lock_hours_after_day_end: i32,
    pub work_days: Vec<i16>,
    pub diary_retention_days: i32,
    pub audit_log_retention_days: i32,
    pub ai_daily_quota_per_user: i32,
    pub settings_json: JsonValue,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct User {
    pub id: Uuid,
    pub nik: String,
    pub email: String,
    pub full_name: String,
    pub job_title: Option<String>,
    pub status: String,
    pub timezone: String,
    pub primary_branch_id: Option<Uuid>,
    pub primary_dept_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct CreateUser {
    pub nik: String,
    pub email: String,
    pub full_name: String,
    pub job_title: Option<String>,
    pub timezone: String,
    pub primary_branch_id: Option<Uuid>,
    pub primary_dept_id: Option<Uuid>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct UserIdentity {
    pub id: Uuid,
    pub user_id: Uuid,
    pub provider: String,
    pub provider_subject: String,
    pub password_hash: Option<String>,
    pub mfa_enabled: bool,
    pub is_active: bool,
    pub revoked_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct CreateUserIdentity {
    pub user_id: Uuid,
    pub provider: String,
    pub provider_subject: String,
    pub password_hash: Option<String>,
    pub mfa_enabled: bool,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct OrganizationalUnit {
    pub id: Uuid,
    pub external_id: Option<String>,
    #[sqlx(rename = "type")]
    pub unit_type: String,
    pub name: String,
    pub parent_unit_id: Option<Uuid>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct CreateOrganizationalUnit {
    pub external_id: Option<String>,
    pub unit_type: String,
    pub name: String,
    pub parent_unit_id: Option<Uuid>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Team {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct CreateTeam {
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TeamMembership {
    pub id: Uuid,
    pub team_id: Uuid,
    pub user_id: Uuid,
    pub team_role: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct UserRole {
    pub id: Uuid,
    pub user_id: Uuid,
    pub role_code: String,
    pub scope_type: String,
    pub scope_target_id: Option<Uuid>,
    pub is_active: bool,
    pub revoked_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ReportingRelationship {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub manager_id: Uuid,
    pub relationship_type: String,
    pub source: String,
    pub effective_from: DateTime<Utc>,
    pub effective_to: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AuditLog {
    pub id: Uuid,
    pub actor_user_id: Option<Uuid>,
    pub category: String,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub metadata: JsonValue,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct CreateAuditLog {
    pub actor_user_id: Option<Uuid>,
    pub category: String,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub metadata: JsonValue,
}

pub struct InstallationSettingsRepository<'a> {
    pool: &'a PgPool,
}

impl<'a> InstallationSettingsRepository<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub async fn get(&self) -> DbResult<Option<InstallationSettings>> {
        let row = sqlx::query_as!(
            InstallationSettings,
            r#"
            SELECT
                id,
                organization_name,
                default_timezone,
                identity_mode,
                google_sso_enabled,
                google_allowed_domains,
                local_auth_enabled,
                edit_lock_hours_after_day_end,
                work_days,
                diary_retention_days,
                audit_log_retention_days,
                ai_daily_quota_per_user,
                settings_json,
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            FROM installation_settings
            WHERE singleton_key = TRUE
            "#,
        )
        .fetch_optional(self.pool)
        .await?;

        Ok(row)
    }

    pub async fn upsert(
        &self,
        input: UpsertInstallationSettings,
    ) -> DbResult<InstallationSettings> {
        let row = sqlx::query_as!(
            InstallationSettings,
            r#"
            INSERT INTO installation_settings (
                singleton_key,
                organization_name,
                default_timezone,
                identity_mode,
                google_sso_enabled,
                google_allowed_domains,
                local_auth_enabled,
                edit_lock_hours_after_day_end,
                work_days,
                diary_retention_days,
                audit_log_retention_days,
                ai_daily_quota_per_user,
                settings_json
            )
            VALUES (TRUE, $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            ON CONFLICT (singleton_key) DO UPDATE SET
                organization_name = EXCLUDED.organization_name,
                default_timezone = EXCLUDED.default_timezone,
                identity_mode = EXCLUDED.identity_mode,
                google_sso_enabled = EXCLUDED.google_sso_enabled,
                google_allowed_domains = EXCLUDED.google_allowed_domains,
                local_auth_enabled = EXCLUDED.local_auth_enabled,
                edit_lock_hours_after_day_end = EXCLUDED.edit_lock_hours_after_day_end,
                work_days = EXCLUDED.work_days,
                diary_retention_days = EXCLUDED.diary_retention_days,
                audit_log_retention_days = EXCLUDED.audit_log_retention_days,
                ai_daily_quota_per_user = EXCLUDED.ai_daily_quota_per_user,
                settings_json = EXCLUDED.settings_json
            RETURNING
                id,
                organization_name,
                default_timezone,
                identity_mode,
                google_sso_enabled,
                google_allowed_domains,
                local_auth_enabled,
                edit_lock_hours_after_day_end,
                work_days,
                diary_retention_days,
                audit_log_retention_days,
                ai_daily_quota_per_user,
                settings_json,
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            "#,
            input.organization_name,
            input.default_timezone,
            input.identity_mode,
            input.google_sso_enabled,
            &input.google_allowed_domains,
            input.local_auth_enabled,
            input.edit_lock_hours_after_day_end,
            &input.work_days,
            input.diary_retention_days,
            input.audit_log_retention_days,
            input.ai_daily_quota_per_user,
            input.settings_json,
        )
        .fetch_one(self.pool)
        .await?;

        Ok(row)
    }
}

pub struct UserRepository<'a> {
    pool: &'a PgPool,
}

impl<'a> UserRepository<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub async fn create(&self, input: CreateUser) -> DbResult<User> {
        let row = sqlx::query_as!(
            User,
            r#"
            INSERT INTO users (
                nik,
                email,
                full_name,
                job_title,
                timezone,
                primary_branch_id,
                primary_dept_id
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING
                id,
                nik,
                email,
                full_name,
                job_title,
                status,
                timezone,
                primary_branch_id,
                primary_dept_id,
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            "#,
            input.nik,
            input.email,
            input.full_name,
            input.job_title,
            input.timezone,
            input.primary_branch_id,
            input.primary_dept_id,
        )
        .fetch_one(self.pool)
        .await?;

        Ok(row)
    }

    pub async fn find_by_id(&self, id: Uuid) -> DbResult<Option<User>> {
        let row = sqlx::query_as!(
            User,
            r#"
            SELECT
                id,
                nik,
                email,
                full_name,
                job_title,
                status,
                timezone,
                primary_branch_id,
                primary_dept_id,
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            FROM users
            WHERE id = $1
            "#,
            id,
        )
        .fetch_optional(self.pool)
        .await?;

        Ok(row)
    }

    pub async fn find_by_nik(&self, nik: &str) -> DbResult<Option<User>> {
        let row = sqlx::query_as!(
            User,
            r#"
            SELECT
                id,
                nik,
                email,
                full_name,
                job_title,
                status,
                timezone,
                primary_branch_id,
                primary_dept_id,
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            FROM users
            WHERE nik = $1
            "#,
            nik,
        )
        .fetch_optional(self.pool)
        .await?;

        Ok(row)
    }

    pub async fn find_by_email(&self, email: &str) -> DbResult<Option<User>> {
        let row = sqlx::query_as!(
            User,
            r#"
            SELECT
                id,
                nik,
                email,
                full_name,
                job_title,
                status,
                timezone,
                primary_branch_id,
                primary_dept_id,
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            FROM users
            WHERE email = $1
            "#,
            email,
        )
        .fetch_optional(self.pool)
        .await?;

        Ok(row)
    }
}

pub struct UserIdentityRepository<'a> {
    pool: &'a PgPool,
}

impl<'a> UserIdentityRepository<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub async fn create(&self, input: CreateUserIdentity) -> DbResult<UserIdentity> {
        let row = sqlx::query_as!(
            UserIdentity,
            r#"
            INSERT INTO user_identities (
                user_id,
                provider,
                provider_subject,
                password_hash,
                mfa_enabled
            )
            VALUES ($1, $2, $3, $4, $5)
            RETURNING
                id,
                user_id,
                provider,
                provider_subject,
                password_hash,
                mfa_enabled,
                is_active,
                revoked_at as "revoked_at?: DateTime<Utc>",
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            "#,
            input.user_id,
            input.provider,
            input.provider_subject,
            input.password_hash,
            input.mfa_enabled,
        )
        .fetch_one(self.pool)
        .await?;

        Ok(row)
    }

    pub async fn find_by_provider_subject(
        &self,
        provider: &str,
        provider_subject: &str,
    ) -> DbResult<Option<UserIdentity>> {
        let row = sqlx::query_as!(
            UserIdentity,
            r#"
            SELECT
                id,
                user_id,
                provider,
                provider_subject,
                password_hash,
                mfa_enabled,
                is_active,
                revoked_at as "revoked_at?: DateTime<Utc>",
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            FROM user_identities
            WHERE provider = $1 AND provider_subject = $2
            "#,
            provider,
            provider_subject,
        )
        .fetch_optional(self.pool)
        .await?;

        Ok(row)
    }
}

pub struct OrganizationalUnitRepository<'a> {
    pool: &'a PgPool,
}

impl<'a> OrganizationalUnitRepository<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub async fn create(&self, input: CreateOrganizationalUnit) -> DbResult<OrganizationalUnit> {
        let row = sqlx::query_as!(
            OrganizationalUnit,
            r#"
            INSERT INTO organizational_units (
                external_id,
                type,
                name,
                parent_unit_id
            )
            VALUES ($1, $2, $3, $4)
            RETURNING
                id,
                external_id,
                type as unit_type,
                name,
                parent_unit_id,
                status,
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            "#,
            input.external_id,
            input.unit_type,
            input.name,
            input.parent_unit_id,
        )
        .fetch_one(self.pool)
        .await?;

        Ok(row)
    }
}

pub struct TeamRepository<'a> {
    pool: &'a PgPool,
}

impl<'a> TeamRepository<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub async fn create(&self, input: CreateTeam) -> DbResult<Team> {
        let row = sqlx::query_as!(
            Team,
            r#"
            INSERT INTO teams (name, slug, description)
            VALUES ($1, $2, $3)
            RETURNING
                id,
                name,
                slug,
                description,
                status,
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            "#,
            input.name,
            input.slug,
            input.description,
        )
        .fetch_one(self.pool)
        .await?;

        Ok(row)
    }

    pub async fn add_member(
        &self,
        team_id: Uuid,
        user_id: Uuid,
        team_role: &str,
    ) -> DbResult<TeamMembership> {
        let row = sqlx::query_as!(
            TeamMembership,
            r#"
            INSERT INTO team_memberships (team_id, user_id, team_role)
            VALUES ($1, $2, $3)
            RETURNING
                id,
                team_id,
                user_id,
                team_role,
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            "#,
            team_id,
            user_id,
            team_role,
        )
        .fetch_one(self.pool)
        .await?;

        Ok(row)
    }
}

pub struct UserRoleRepository<'a> {
    pool: &'a PgPool,
}

impl<'a> UserRoleRepository<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub async fn assign(
        &self,
        user_id: Uuid,
        role_code: &str,
        scope_type: &str,
        scope_target_id: Option<Uuid>,
    ) -> DbResult<UserRole> {
        let row = sqlx::query_as!(
            UserRole,
            r#"
            INSERT INTO user_roles (user_id, role_code, scope_type, scope_target_id)
            VALUES ($1, $2, $3, $4)
            RETURNING
                id,
                user_id,
                role_code,
                scope_type,
                scope_target_id,
                is_active,
                revoked_at as "revoked_at?: DateTime<Utc>",
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            "#,
            user_id,
            role_code,
            scope_type,
            scope_target_id,
        )
        .fetch_one(self.pool)
        .await?;

        Ok(row)
    }
}

pub struct ReportingRelationshipRepository<'a> {
    pool: &'a PgPool,
}

impl<'a> ReportingRelationshipRepository<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub async fn create(
        &self,
        employee_id: Uuid,
        manager_id: Uuid,
        relationship_type: &str,
        source: &str,
    ) -> DbResult<ReportingRelationship> {
        let row = sqlx::query_as!(
            ReportingRelationship,
            r#"
            INSERT INTO reporting_relationships (
                employee_id,
                manager_id,
                relationship_type,
                source
            )
            VALUES ($1, $2, $3, $4)
            RETURNING
                id,
                employee_id,
                manager_id,
                relationship_type,
                source,
                effective_from as "effective_from: DateTime<Utc>",
                effective_to as "effective_to?: DateTime<Utc>",
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            "#,
            employee_id,
            manager_id,
            relationship_type,
            source,
        )
        .fetch_one(self.pool)
        .await?;

        Ok(row)
    }
}

pub struct AuditLogRepository<'a> {
    pool: &'a PgPool,
}

impl<'a> AuditLogRepository<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub async fn append(&self, input: CreateAuditLog) -> DbResult<AuditLog> {
        let row = sqlx::query_as!(
            AuditLog,
            r#"
            INSERT INTO audit_logs (
                actor_user_id,
                category,
                action,
                entity_type,
                entity_id,
                ip_address,
                user_agent,
                metadata
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            RETURNING
                id,
                actor_user_id,
                category,
                action,
                entity_type,
                entity_id,
                ip_address,
                user_agent,
                metadata,
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            "#,
            input.actor_user_id,
            input.category,
            input.action,
            input.entity_type,
            input.entity_id,
            input.ip_address,
            input.user_agent,
            input.metadata,
        )
        .fetch_one(self.pool)
        .await?;

        Ok(row)
    }
}
