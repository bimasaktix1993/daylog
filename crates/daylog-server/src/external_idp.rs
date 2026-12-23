use std::collections::{HashMap, HashSet};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use daylog_db::users::UsersRepository;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum IdentityMigrationError {
    #[error("unauthorized")]
    Unauthorized,
    #[error("identity migration conflict: {0}")]
    Conflict(String),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

impl IntoResponse for IdentityMigrationError {
    fn into_response(self) -> Response {
        crate::error::AppError::from(self).into_response()
    }
}

/// Mode 2 External IdP configuration (OIDC / SAML 2.0 / SCIM 2.0).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalIdpConfig {
    pub protocol: String,
    pub issuer_url: String,
    pub email_attribute: String,
    pub name_attribute: String,
    pub group_role_mapping: HashMap<String, String>,
}

/// Mapping row linking an existing internal `user_id` to a new IdP identity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationMappingEntry {
    pub user_id: Uuid,
    pub email: String,
    pub target_provider: String,
    pub target_subject: String,
}

/// Output of the Identity Mode Migration Wizard dry-run step.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DryRunReport {
    pub matched_users: usize,
    pub conflicts: Vec<String>,
    pub can_commit: bool,
}

/// Pure dry-run validator detecting duplicate target subjects and collisions with existing identities.
pub fn dry_run_identity_migration(
    existing_subjects: &HashMap<(String, String), Uuid>,
    mappings: &[MigrationMappingEntry],
) -> DryRunReport {
    let mut seen_subjects = HashSet::<(String, String)>::new();
    let mut conflicts = Vec::new();

    for entry in mappings {
        let key = (
            entry.target_provider.trim().to_lowercase(),
            entry.target_subject.trim().to_string(),
        );
        if !seen_subjects.insert(key.clone()) {
            conflicts.push(format!("Duplicate target identity {}:{}", key.0, key.1));
            continue;
        }
        if let Some(existing_owner) = existing_subjects.get(&key) {
            if *existing_owner != entry.user_id {
                conflicts.push(format!(
                    "Target identity {}:{} already bound to another user",
                    key.0, key.1
                ));
            }
        }
    }

    DryRunReport {
        matched_users: mappings.len(),
        can_commit: conflicts.is_empty(),
        conflicts,
    }
}

#[derive(Clone)]
pub struct ExternalIdpService {
    pool: PgPool,
}

impl ExternalIdpService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn save_idp_config(
        &self,
        config: &ExternalIdpConfig,
    ) -> Result<(), IdentityMigrationError> {
        if !matches!(config.protocol.as_str(), "oidc" | "saml") {
            return Err(IdentityMigrationError::InvalidInput(
                "protocol must be oidc or saml".to_string(),
            ));
        }
        let val = serde_json::to_value(config)
            .map_err(|e| IdentityMigrationError::InvalidInput(e.to_string()))?;
        UsersRepository::new(self.pool.clone())
            .save_external_idp_config(val)
            .await?;
        Ok(())
    }

    /// SCIM 2.0 provisioning helper creating/updating a user with an external IdP identity.
    pub async fn scim_provision_user(
        &self,
        nik: &str,
        email: &str,
        full_name: &str,
        provider: &str,
        subject: &str,
    ) -> Result<Uuid, IdentityMigrationError> {
        if !matches!(provider, "oidc" | "saml") {
            return Err(IdentityMigrationError::InvalidInput(
                "provider must be oidc or saml".to_string(),
            ));
        }
        let mut tx = self.pool.begin().await?;
        let user_id = UsersRepository::upsert_scim_user(
            &mut *tx,
            nik,
            &email.trim().to_lowercase(),
            full_name.trim(),
        )
        .await?;

        UsersRepository::upsert_active_identity(&mut *tx, user_id, provider, subject).await?;

        tx.commit().await?;
        Ok(user_id)
    }

    /// Executes an atomic identity mode migration inside a single transaction.
    /// Preserves 100% of internal `user_id` ownership (`diary_entries`, etc.),
    /// revokes previous active identities, and rolls back cleanly on any conflict (`Edge Case #20`).
    pub async fn migrate_identities_atomic(
        &self,
        target_mode: &str,
        mappings: &[MigrationMappingEntry],
    ) -> Result<usize, IdentityMigrationError> {
        if !matches!(target_mode, "nusawork" | "external_idp" | "standalone") {
            return Err(IdentityMigrationError::InvalidInput(
                "invalid target_mode".to_string(),
            ));
        }

        let mut tx = self.pool.begin().await?;

        let existing_rows = UsersRepository::list_active_identity_subjects(&mut *tx).await?;
        let existing_map: HashMap<(String, String), Uuid> = existing_rows
            .into_iter()
            .map(|(p, s, u)| ((p, s), u))
            .collect();

        let dry_run = dry_run_identity_migration(&existing_map, mappings);
        if !dry_run.can_commit {
            // Transaction drops and rolls back automatically
            return Err(IdentityMigrationError::Conflict(
                dry_run.conflicts.join("; "),
            ));
        }

        for entry in mappings {
            UsersRepository::revoke_other_provider_identities(
                &mut *tx,
                entry.user_id,
                &entry.target_provider,
            )
            .await?;

            UsersRepository::rebind_identity(
                &mut *tx,
                entry.user_id,
                &entry.target_provider,
                &entry.target_subject,
            )
            .await?;
        }

        UsersRepository::set_identity_mode(&mut *tx, target_mode).await?;

        tx.commit().await?;
        Ok(mappings.len())
    }
}

fn extract_actor_id(headers: &HeaderMap) -> Result<Uuid, IdentityMigrationError> {
    headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(IdentityMigrationError::Unauthorized)
}

#[derive(Debug, Deserialize)]
struct DryRunRequest {
    mappings: Vec<MigrationMappingEntry>,
}

#[derive(Debug, Deserialize)]
struct ExecuteMigrationRequest {
    target_mode: String,
    mappings: Vec<MigrationMappingEntry>,
}

#[derive(Debug, Deserialize)]
struct ScimUserRequest {
    nik: String,
    email: String,
    full_name: String,
    provider: String,
    subject: String,
}

async fn save_config_handler(
    State(service): State<ExternalIdpService>,
    headers: HeaderMap,
    Json(config): Json<ExternalIdpConfig>,
) -> Result<StatusCode, IdentityMigrationError> {
    let _actor = extract_actor_id(&headers)?;
    service.save_idp_config(&config).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn scim_provision_handler(
    State(service): State<ExternalIdpService>,
    headers: HeaderMap,
    Json(req): Json<ScimUserRequest>,
) -> Result<(StatusCode, Json<serde_json::Value>), IdentityMigrationError> {
    let _actor = extract_actor_id(&headers)?;
    let user_id = service
        .scim_provision_user(
            &req.nik,
            &req.email,
            &req.full_name,
            &req.provider,
            &req.subject,
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "id": user_id })),
    ))
}

async fn dry_run_handler(
    State(service): State<ExternalIdpService>,
    headers: HeaderMap,
    Json(req): Json<DryRunRequest>,
) -> Result<Json<DryRunReport>, IdentityMigrationError> {
    let _actor = extract_actor_id(&headers)?;
    let rows = UsersRepository::new(service.pool.clone())
        .active_identity_subjects()
        .await?;
    let existing_map: HashMap<(String, String), Uuid> =
        rows.into_iter().map(|(p, s, u)| ((p, s), u)).collect();
    Ok(Json(dry_run_identity_migration(
        &existing_map,
        &req.mappings,
    )))
}

async fn execute_handler(
    State(service): State<ExternalIdpService>,
    headers: HeaderMap,
    Json(req): Json<ExecuteMigrationRequest>,
) -> Result<Json<serde_json::Value>, IdentityMigrationError> {
    let _actor = extract_actor_id(&headers)?;
    let count = service
        .migrate_identities_atomic(&req.target_mode, &req.mappings)
        .await?;
    Ok(Json(serde_json::json!({
        "identity_mode": req.target_mode,
        "migrated_count": count
    })))
}

pub fn external_idp_router(service: ExternalIdpService) -> Router {
    Router::new()
        .route("/api/v1/admin/idp/config", post(save_config_handler))
        .route("/api/v1/admin/idp/scim/users", post(scim_provision_handler))
        .route("/api/v1/admin/idp/migration/dry-run", post(dry_run_handler))
        .route("/api/v1/admin/idp/migration/execute", post(execute_handler))
        .with_state(service)
}
