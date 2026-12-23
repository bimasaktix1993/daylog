use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use chrono::{Duration, Utc};
use daylog_db::users::{NewStandaloneInvitation, UsersRepository};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityMode {
    Nusawork,
    ExternalIdp,
    Standalone,
}

impl IdentityMode {
    fn from_db(value: &str) -> Self {
        match value {
            "standalone" => Self::Standalone,
            "external_idp" => Self::ExternalIdp,
            _ => Self::Nusawork,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoogleSignupPolicy {
    InvitationOnly,
    AllowDomain,
}

impl GoogleSignupPolicy {
    fn from_db(value: Option<&str>) -> Self {
        match value {
            Some("allow_domain") => Self::AllowDomain,
            _ => Self::InvitationOnly,
        }
    }
}

#[derive(Debug, Error)]
pub enum StandaloneAuthError {
    #[error("unauthorized")]
    Unauthorized,
    #[error("google sign-in requires an admin invitation in standalone mode")]
    InvitationRequired,
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

impl IntoResponse for StandaloneAuthError {
    fn into_response(self) -> Response {
        crate::error::AppError::from(self).into_response()
    }
}

/// Pure policy check enforcing default **invitation-only** Google Sign-In on Mode 3 (Standalone).
pub fn evaluate_google_signin_policy(
    identity_mode: IdentityMode,
    google_signup_policy: GoogleSignupPolicy,
    has_pending_invitation: bool,
) -> Result<(), StandaloneAuthError> {
    if identity_mode == IdentityMode::Standalone
        && google_signup_policy == GoogleSignupPolicy::InvitationOnly
        && !has_pending_invitation
    {
        return Err(StandaloneAuthError::InvitationRequired);
    }
    Ok(())
}

fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

#[derive(Clone)]
pub struct StandaloneAuthService {
    pool: PgPool,
}

impl StandaloneAuthService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn users_repo(&self) -> UsersRepository {
        UsersRepository::new(self.pool.clone())
    }

    /// Switches installation to Mode 3 (`standalone`) with default `google_signup_policy = invitation_only`.
    pub async fn enable_standalone_mode(&self) -> Result<(), StandaloneAuthError> {
        self.users_repo().enable_standalone_mode().await?;
        Ok(())
    }

    /// Creates a manual branch, department, or division without HRIS Nusawork.
    pub async fn create_manual_unit(
        &self,
        unit_type: &str,
        name: &str,
        parent_unit_id: Option<Uuid>,
    ) -> Result<Uuid, StandaloneAuthError> {
        if !matches!(unit_type, "branch" | "department" | "division") {
            return Err(StandaloneAuthError::InvalidInput(
                "type must be branch, department, or division".to_string(),
            ));
        }
        if name.trim().is_empty() {
            return Err(StandaloneAuthError::InvalidInput(
                "unit name is required".to_string(),
            ));
        }
        let id = self
            .users_repo()
            .create_org_unit(unit_type, name.trim(), parent_unit_id)
            .await?;
        Ok(id)
    }

    /// Invites an employee by email for Mode 3 onboarding.
    #[allow(clippy::too_many_arguments)]
    pub async fn invite_employee_by_email(
        &self,
        email: &str,
        full_name: &str,
        role_code: &str,
        branch_id: Option<Uuid>,
        department_id: Option<Uuid>,
        supervisor_id: Option<Uuid>,
        invited_by: Uuid,
    ) -> Result<(Uuid, String), StandaloneAuthError> {
        let normalized_email = email.trim().to_lowercase();
        if normalized_email.is_empty() || !normalized_email.contains('@') {
            return Err(StandaloneAuthError::InvalidInput(
                "valid email is required".to_string(),
            ));
        }
        if full_name.trim().is_empty() {
            return Err(StandaloneAuthError::InvalidInput(
                "full_name is required".to_string(),
            ));
        }

        let raw_token = format!("inv_{}", Uuid::new_v4().simple());
        let token_hash = sha256_hex(&raw_token);
        let expires_at = Utc::now() + Duration::days(7);

        let id = self
            .users_repo()
            .create_standalone_invitation(NewStandaloneInvitation {
                email: &normalized_email,
                full_name: full_name.trim(),
                role_code: role_code.trim(),
                branch_id,
                department_id,
                supervisor_id,
                invited_by,
                token_hash: &token_hash,
                expires_at,
            })
            .await?;

        Ok((id, raw_token))
    }

    /// Handles Google Sign-In on Mode 3: rejects uninvited emails when `invitation_only`
    /// is active, and safely provisions invited users with their org placement and hierarchy.
    pub async fn handle_google_signin_mode3(
        &self,
        email: &str,
        google_sub: &str,
        display_name: &str,
    ) -> Result<Uuid, StandaloneAuthError> {
        let normalized_email = email.trim().to_lowercase();

        let settings = self.users_repo().identity_signup_settings().await?;

        let mode = IdentityMode::from_db(&settings.identity_mode);
        let policy = GoogleSignupPolicy::from_db(settings.google_signup_policy.as_deref());

        let mut tx = self.pool.begin().await?;

        if let Some(existing_user_id) =
            UsersRepository::find_active_user_id_by_email(&mut *tx, &normalized_email).await?
        {
            UsersRepository::link_google_identity_if_absent(&mut *tx, existing_user_id, google_sub)
                .await?;
            tx.commit().await?;
            return Ok(existing_user_id);
        }

        let invitation =
            UsersRepository::pending_invitation_by_email(&mut *tx, &normalized_email).await?;

        evaluate_google_signin_policy(mode, policy, invitation.is_some())?;

        let (inv_id, full_name, branch_id, dept_id, supervisor_id) = match invitation {
            Some(inv) => (
                Some(inv.id),
                inv.full_name,
                inv.branch_id,
                inv.department_id,
                inv.supervisor_id,
            ),
            None => (None, display_name.trim().to_string(), None, None, None),
        };

        let generated_nik = format!("STD-{}", &Uuid::new_v4().simple().to_string()[..8]);
        let user_id = UsersRepository::insert_standalone_user(
            &mut *tx,
            &generated_nik,
            &normalized_email,
            &full_name,
            branch_id,
            dept_id,
        )
        .await?;

        UsersRepository::insert_google_identity(&mut *tx, user_id, google_sub).await?;

        if let Some(manager_id) = supervisor_id {
            UsersRepository::insert_direct_report_override(&mut *tx, user_id, manager_id).await?;
        }

        if let Some(invitation_id) = inv_id {
            UsersRepository::mark_invitation_accepted(&mut *tx, invitation_id).await?;
        }

        tx.commit().await?;
        Ok(user_id)
    }

    /// Generates a hashed account recovery token for a local/standalone user.
    pub async fn request_account_recovery(
        &self,
        email: &str,
    ) -> Result<Option<String>, StandaloneAuthError> {
        let user_id = self
            .users_repo()
            .active_user_id_by_email(&email.trim().to_lowercase())
            .await?;

        let Some(uid) = user_id else {
            return Ok(None);
        };

        let raw_token = format!("rec_{}", Uuid::new_v4().simple());
        let token_hash = sha256_hex(&raw_token);
        let expires_at = Utc::now() + Duration::hours(1);

        self.users_repo()
            .insert_recovery_token(uid, &token_hash, expires_at)
            .await?;

        Ok(Some(raw_token))
    }
}

fn extract_actor_id(headers: &HeaderMap) -> Result<Uuid, StandaloneAuthError> {
    headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(StandaloneAuthError::Unauthorized)
}

#[derive(Debug, Deserialize)]
struct InviteRequest {
    email: String,
    full_name: String,
    #[serde(default = "default_role")]
    role_code: String,
    branch_id: Option<Uuid>,
    department_id: Option<Uuid>,
    supervisor_id: Option<Uuid>,
}

fn default_role() -> String {
    "employee".to_string()
}

#[derive(Debug, Deserialize)]
struct UnitRequest {
    #[serde(default = "default_unit_type")]
    unit_type: String,
    name: String,
    parent_unit_id: Option<Uuid>,
}

fn default_unit_type() -> String {
    "branch".to_string()
}

#[derive(Debug, Deserialize)]
struct GoogleSigninRequest {
    email: String,
    google_sub: String,
    display_name: String,
}

#[derive(Debug, Deserialize)]
struct RecoveryRequest {
    email: String,
}

async fn enable_mode_handler(
    State(service): State<StandaloneAuthService>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, StandaloneAuthError> {
    let _actor = extract_actor_id(&headers)?;
    service.enable_standalone_mode().await?;
    Ok(Json(serde_json::json!({
        "identity_mode": "standalone",
        "google_signup_policy": "invitation_only"
    })))
}

async fn invite_handler(
    State(service): State<StandaloneAuthService>,
    headers: HeaderMap,
    Json(req): Json<InviteRequest>,
) -> Result<(StatusCode, Json<serde_json::Value>), StandaloneAuthError> {
    let actor = extract_actor_id(&headers)?;
    let (id, _) = service
        .invite_employee_by_email(
            &req.email,
            &req.full_name,
            &req.role_code,
            req.branch_id,
            req.department_id,
            req.supervisor_id,
            actor,
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "id": id, "status": "pending" })),
    ))
}

async fn create_unit_handler(
    State(service): State<StandaloneAuthService>,
    headers: HeaderMap,
    Json(req): Json<UnitRequest>,
) -> Result<(StatusCode, Json<serde_json::Value>), StandaloneAuthError> {
    let _actor = extract_actor_id(&headers)?;
    let id = service
        .create_manual_unit(&req.unit_type, &req.name, req.parent_unit_id)
        .await?;
    Ok((StatusCode::CREATED, Json(serde_json::json!({ "id": id }))))
}

async fn google_signin_handler(
    State(service): State<StandaloneAuthService>,
    Json(req): Json<GoogleSigninRequest>,
) -> Result<Json<serde_json::Value>, StandaloneAuthError> {
    let user_id = service
        .handle_google_signin_mode3(&req.email, &req.google_sub, &req.display_name)
        .await?;
    Ok(Json(serde_json::json!({ "user_id": user_id })))
}

async fn recovery_handler(
    State(service): State<StandaloneAuthService>,
    Json(req): Json<RecoveryRequest>,
) -> Result<Json<serde_json::Value>, StandaloneAuthError> {
    let _ = service.request_account_recovery(&req.email).await?;
    Ok(Json(serde_json::json!({
        "message": "Jika email terdaftar, instruksi pemulihan akun telah dikirim."
    })))
}

pub fn standalone_auth_router(service: StandaloneAuthService) -> Router {
    Router::new()
        .route("/api/v1/admin/standalone/mode", post(enable_mode_handler))
        .route("/api/v1/admin/standalone/invitations", post(invite_handler))
        .route("/api/v1/admin/standalone/units", post(create_unit_handler))
        .route(
            "/api/v1/auth/standalone/google-signin",
            post(google_signin_handler),
        )
        .route("/api/v1/auth/standalone/recovery", post(recovery_handler))
        .with_state(service)
}
