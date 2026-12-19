use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use daylog_core::audit::AuditCategory;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{PgPool, Row};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum AdminError {
    #[error("unauthorized")]
    Unauthorized,
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

impl IntoResponse for AdminError {
    fn into_response(self) -> Response {
        let (status, msg) = match &self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, self.to_string()),
            Self::Forbidden(_) => (StatusCode::FORBIDDEN, self.to_string()),
            Self::NotFound(_) => (StatusCode::NOT_FOUND, self.to_string()),
            Self::InvalidInput(_) => (StatusCode::BAD_REQUEST, self.to_string()),
            Self::Database(_) => (StatusCode::INTERNAL_SERVER_ERROR, self.to_string()),
        };
        (status, Json(json!({ "error": msg }))).into_response()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallationSettingsDto {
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
    pub settings_json: Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateCalendarDayRequest {
    pub calendar_date: NaiveDate,
    pub is_holiday: bool,
    pub is_workday: bool,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssignUserRoleRequest {
    pub user_id: Uuid,
    pub role_code: String,
    pub scope_type: String,
    pub scope_target_id: Option<Uuid>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ToggleIntegrationRequest {
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct IntegrationSourceSummary {
    pub id: Uuid,
    pub name: String,
    pub source_type: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LogFilterQuery {
    #[serde(default = "default_log_limit")]
    pub limit: i64,
}

fn default_log_limit() -> i64 {
    50
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditLogEntryDto {
    pub id: Uuid,
    pub actor_user_id: Option<Uuid>,
    pub category: String,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub metadata: Value,
    pub created_at: DateTime<Utc>,
}

/// Metadata-only diary version log (never exposes `content_snapshot` to Admin without read scope).
#[derive(Debug, Clone, Serialize)]
pub struct DiaryVersionLogDto {
    pub id: Uuid,
    pub diary_entry_id: Uuid,
    pub version_number: i32,
    pub edited_by: Uuid,
    pub edit_reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Metadata-only AI usage log (never exposes `output_text` to Admin).
#[derive(Debug, Clone, Serialize)]
pub struct AiUsageLogDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub feature: String,
    pub provider: String,
    pub model: String,
    pub prompt_tokens: i32,
    pub completion_tokens: i32,
    pub redaction_count: i32,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IntegrationEventLogDto {
    pub id: Uuid,
    pub batch_id: String,
    pub integration_source_id: Uuid,
    pub external_id: Option<String>,
    pub event_type: String,
    pub payload_status: String,
    pub error_message: Option<String>,
    pub retry_count: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct AdminService {
    pool: PgPool,
}

impl AdminService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn has_role_with_scope(
        &self,
        user_id: Uuid,
        role_code: &str,
        scope_type: Option<&str>,
    ) -> Result<bool, AdminError> {
        let exists = match scope_type {
            Some(scope) => {
                sqlx::query_scalar::<_, bool>(
                    r#"
                    SELECT EXISTS(
                        SELECT 1 FROM user_roles
                        WHERE user_id = $1
                          AND role_code = $2
                          AND scope_type = $3
                          AND is_active = TRUE
                          AND revoked_at IS NULL
                    )
                    "#,
                )
                .bind(user_id)
                .bind(role_code)
                .bind(scope)
                .fetch_one(&self.pool)
                .await?
            }
            None => {
                sqlx::query_scalar::<_, bool>(
                    r#"
                    SELECT EXISTS(
                        SELECT 1 FROM user_roles
                        WHERE user_id = $1
                          AND role_code = $2
                          AND is_active = TRUE
                          AND revoked_at IS NULL
                    )
                    "#,
                )
                .bind(user_id)
                .bind(role_code)
                .fetch_one(&self.pool)
                .await?
            }
        };
        Ok(exists)
    }

    async fn ensure_admin(&self, actor_id: Uuid) -> Result<(), AdminError> {
        if !self.has_role_with_scope(actor_id, "admin", None).await? {
            return Err(AdminError::Forbidden("admin role required".to_string()));
        }
        Ok(())
    }

    async fn write_audit(
        &self,
        actor_id: Uuid,
        category: AuditCategory,
        action: &str,
        entity_type: &str,
        entity_id: Option<Uuid>,
        metadata: Value,
    ) -> Result<(), AdminError> {
        sqlx::query(
            r#"
            INSERT INTO audit_logs (
                actor_user_id, category, action, entity_type, entity_id, metadata
            )
            VALUES ($1, $2, $3, $4, $5, $6)
            "#,
        )
        .bind(actor_id)
        .bind(category.as_db_str())
        .bind(action)
        .bind(entity_type)
        .bind(entity_id)
        .bind(metadata)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn get_settings(
        &self,
        actor_id: Uuid,
    ) -> Result<InstallationSettingsDto, AdminError> {
        self.ensure_admin(actor_id).await?;
        let row = sqlx::query(
            r#"
            SELECT organization_name, default_timezone, identity_mode, google_sso_enabled,
                   google_allowed_domains, local_auth_enabled, edit_lock_hours_after_day_end,
                   work_days, diary_retention_days, audit_log_retention_days,
                   ai_daily_quota_per_user, settings_json
            FROM installation_settings
            WHERE singleton_key = TRUE
            "#,
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AdminError::NotFound("installation_settings not initialized".to_string()))?;

        Ok(InstallationSettingsDto {
            organization_name: row.get("organization_name"),
            default_timezone: row.get("default_timezone"),
            identity_mode: row.get("identity_mode"),
            google_sso_enabled: row.get("google_sso_enabled"),
            google_allowed_domains: row.get("google_allowed_domains"),
            local_auth_enabled: row.get("local_auth_enabled"),
            edit_lock_hours_after_day_end: row.get("edit_lock_hours_after_day_end"),
            work_days: row.get("work_days"),
            diary_retention_days: row.get("diary_retention_days"),
            audit_log_retention_days: row.get("audit_log_retention_days"),
            ai_daily_quota_per_user: row.get("ai_daily_quota_per_user"),
            settings_json: row.get("settings_json"),
        })
    }

    pub async fn update_settings(
        &self,
        actor_id: Uuid,
        req: InstallationSettingsDto,
    ) -> Result<InstallationSettingsDto, AdminError> {
        self.ensure_admin(actor_id).await?;

        req.default_timezone
            .parse::<Tz>()
            .map_err(|_| AdminError::InvalidInput("invalid IANA timezone".to_string()))?;
        if !matches!(
            req.identity_mode.as_str(),
            "nusawork" | "external_idp" | "standalone"
        ) {
            return Err(AdminError::InvalidInput(
                "invalid identity_mode".to_string(),
            ));
        }
        if req.edit_lock_hours_after_day_end < 0 {
            return Err(AdminError::InvalidInput(
                "edit_lock_hours_after_day_end must be >= 0".to_string(),
            ));
        }
        if req.diary_retention_days <= 0 {
            return Err(AdminError::InvalidInput(
                "diary_retention_days must be > 0".to_string(),
            ));
        }
        if req.audit_log_retention_days < 730 {
            return Err(AdminError::InvalidInput(
                "audit_log_retention_days must be >= 730".to_string(),
            ));
        }
        if req.ai_daily_quota_per_user < 0 {
            return Err(AdminError::InvalidInput(
                "ai_daily_quota_per_user must be >= 0".to_string(),
            ));
        }
        if req.work_days.iter().any(|d| !(1..=7).contains(d)) {
            return Err(AdminError::InvalidInput(
                "work_days entries must be in 1..=7".to_string(),
            ));
        }

        let settings_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO installation_settings (
                singleton_key, organization_name, default_timezone, identity_mode,
                google_sso_enabled, google_allowed_domains, local_auth_enabled,
                edit_lock_hours_after_day_end, work_days, diary_retention_days,
                audit_log_retention_days, ai_daily_quota_per_user, settings_json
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
            RETURNING id
            "#,
        )
        .bind(&req.organization_name)
        .bind(&req.default_timezone)
        .bind(&req.identity_mode)
        .bind(req.google_sso_enabled)
        .bind(&req.google_allowed_domains)
        .bind(req.local_auth_enabled)
        .bind(req.edit_lock_hours_after_day_end)
        .bind(&req.work_days)
        .bind(req.diary_retention_days)
        .bind(req.audit_log_retention_days)
        .bind(req.ai_daily_quota_per_user)
        .bind(&req.settings_json)
        .fetch_one(&self.pool)
        .await?;

        self.write_audit(
            actor_id,
            AuditCategory::Admin,
            "admin.settings.updated",
            "installation_settings",
            Some(settings_id),
            json!({
                "organization_name": req.organization_name,
                "default_timezone": req.default_timezone,
                "edit_lock_hours_after_day_end": req.edit_lock_hours_after_day_end,
                "diary_retention_days": req.diary_retention_days,
                "audit_log_retention_days": req.audit_log_retention_days,
                "ai_daily_quota_per_user": req.ai_daily_quota_per_user,
            }),
        )
        .await?;

        Ok(req)
    }

    pub async fn upsert_calendar_day(
        &self,
        actor_id: Uuid,
        req: UpdateCalendarDayRequest,
    ) -> Result<Uuid, AdminError> {
        self.ensure_admin(actor_id).await?;
        let id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO work_calendars (calendar_date, is_holiday, is_workday, label)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (calendar_date) DO UPDATE SET
                is_holiday = EXCLUDED.is_holiday,
                is_workday = EXCLUDED.is_workday,
                label = EXCLUDED.label
            RETURNING id
            "#,
        )
        .bind(req.calendar_date)
        .bind(req.is_holiday)
        .bind(req.is_workday)
        .bind(&req.label)
        .fetch_one(&self.pool)
        .await?;

        self.write_audit(
            actor_id,
            AuditCategory::Admin,
            "admin.calendar.updated",
            "work_calendars",
            Some(id),
            json!({
                "calendar_date": req.calendar_date.to_string(),
                "is_holiday": req.is_holiday,
                "is_workday": req.is_workday,
                "label": req.label,
            }),
        )
        .await?;

        Ok(id)
    }

    pub async fn assign_user_role(
        &self,
        actor_id: Uuid,
        req: AssignUserRoleRequest,
    ) -> Result<Uuid, AdminError> {
        self.ensure_admin(actor_id).await?;
        if !matches!(
            req.role_code.as_str(),
            "member" | "manager" | "viewer" | "admin"
        ) {
            return Err(AdminError::InvalidInput("invalid role_code".to_string()));
        }
        if !matches!(
            req.scope_type.as_str(),
            "global" | "branch" | "department" | "division" | "team" | "self"
        ) {
            return Err(AdminError::InvalidInput("invalid scope_type".to_string()));
        }

        let id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO user_roles (user_id, role_code, scope_type, scope_target_id, is_active)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (user_id, role_code, scope_type, scope_target_id) DO UPDATE SET
                is_active = EXCLUDED.is_active,
                revoked_at = CASE WHEN EXCLUDED.is_active THEN NULL ELSE NOW() END
            RETURNING id
            "#,
        )
        .bind(req.user_id)
        .bind(&req.role_code)
        .bind(&req.scope_type)
        .bind(req.scope_target_id)
        .bind(req.is_active)
        .fetch_one(&self.pool)
        .await?;

        self.write_audit(
            actor_id,
            AuditCategory::Security,
            "admin.user_role.updated",
            "user_roles",
            Some(id),
            json!({
                "target_user_id": req.user_id,
                "role_code": req.role_code,
                "scope_type": req.scope_type,
                "scope_target_id": req.scope_target_id,
                "is_active": req.is_active,
            }),
        )
        .await?;

        Ok(id)
    }

    pub async fn list_integrations(
        &self,
        actor_id: Uuid,
    ) -> Result<Vec<IntegrationSourceSummary>, AdminError> {
        self.ensure_admin(actor_id).await?;
        let rows = sqlx::query(
            r#"
            SELECT id, name, source_type, is_active, created_at
            FROM integration_sources
            ORDER BY name ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| IntegrationSourceSummary {
                id: r.get("id"),
                name: r.get("name"),
                source_type: r.get("source_type"),
                is_active: r.get("is_active"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn toggle_integration(
        &self,
        actor_id: Uuid,
        source_id: Uuid,
        is_active: bool,
    ) -> Result<(), AdminError> {
        self.ensure_admin(actor_id).await?;
        let affected =
            sqlx::query(r#"UPDATE integration_sources SET is_active = $2 WHERE id = $1"#)
                .bind(source_id)
                .bind(is_active)
                .execute(&self.pool)
                .await?
                .rows_affected();
        if affected == 0 {
            return Err(AdminError::NotFound(
                "integration source not found".to_string(),
            ));
        }

        self.write_audit(
            actor_id,
            AuditCategory::Integration,
            "admin.integration.toggled",
            "integration_sources",
            Some(source_id),
            json!({ "is_active": is_active }),
        )
        .await?;
        Ok(())
    }

    /// Log 1/6: Diary Version History (metadata-only for Admin — never exposes diary content).
    pub async fn list_diary_version_logs(
        &self,
        actor_id: Uuid,
        limit: i64,
    ) -> Result<Vec<DiaryVersionLogDto>, AdminError> {
        self.ensure_admin(actor_id).await?;
        let rows = sqlx::query(
            r#"
            SELECT id, diary_entry_id, version_number, edited_by, edit_reason, created_at
            FROM diary_entry_versions
            ORDER BY created_at DESC
            LIMIT $1
            "#,
        )
        .bind(limit.clamp(1, 200))
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| DiaryVersionLogDto {
                id: r.get("id"),
                diary_entry_id: r.get("diary_entry_id"),
                version_number: r.get("version_number"),
                edited_by: r.get("edited_by"),
                edit_reason: r.get("edit_reason"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    async fn list_audit_by_categories(
        &self,
        actor_id: Uuid,
        categories: &[&str],
        limit: i64,
    ) -> Result<Vec<AuditLogEntryDto>, AdminError> {
        self.ensure_admin(actor_id).await?;
        let cats: Vec<String> = categories.iter().map(|s| (*s).to_string()).collect();
        let rows = sqlx::query(
            r#"
            SELECT id, actor_user_id, category, action, entity_type, entity_id, metadata, created_at
            FROM audit_logs
            WHERE category = ANY($1)
            ORDER BY created_at DESC
            LIMIT $2
            "#,
        )
        .bind(&cats)
        .bind(limit.clamp(1, 200))
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| AuditLogEntryDto {
                id: r.get("id"),
                actor_user_id: r.get("actor_user_id"),
                category: r.get("category"),
                action: r.get("action"),
                entity_type: r.get("entity_type"),
                entity_id: r.get("entity_id"),
                metadata: r.get("metadata"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    /// Log 2/6: User Activity Logs.
    pub async fn list_user_activity_logs(
        &self,
        actor_id: Uuid,
        limit: i64,
    ) -> Result<Vec<AuditLogEntryDto>, AdminError> {
        self.list_audit_by_categories(actor_id, &["diary", "admin"], limit)
            .await
    }

    /// Log 3/6: Security Audit Logs.
    pub async fn list_security_logs(
        &self,
        actor_id: Uuid,
        limit: i64,
    ) -> Result<Vec<AuditLogEntryDto>, AdminError> {
        self.list_audit_by_categories(actor_id, &["security"], limit)
            .await
    }

    /// Log 4/6: Integration Event Logs.
    pub async fn list_integration_logs(
        &self,
        actor_id: Uuid,
        limit: i64,
    ) -> Result<Vec<IntegrationEventLogDto>, AdminError> {
        self.ensure_admin(actor_id).await?;
        let rows = sqlx::query(
            r#"
            SELECT id, batch_id, integration_source_id, external_id, event_type,
                   payload_status, error_message, retry_count, created_at
            FROM integration_events
            ORDER BY created_at DESC
            LIMIT $1
            "#,
        )
        .bind(limit.clamp(1, 200))
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| IntegrationEventLogDto {
                id: r.get("id"),
                batch_id: r.get("batch_id"),
                integration_source_id: r.get("integration_source_id"),
                external_id: r.get("external_id"),
                event_type: r.get("event_type"),
                payload_status: r.get("payload_status"),
                error_message: r.get("error_message"),
                retry_count: r.get("retry_count"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    /// Log 5/6: MCP Audit Logs.
    pub async fn list_mcp_logs(
        &self,
        actor_id: Uuid,
        limit: i64,
    ) -> Result<Vec<AuditLogEntryDto>, AdminError> {
        self.list_audit_by_categories(actor_id, &["mcp"], limit)
            .await
    }

    /// Log 6/6: AI Usage Logs (metadata-only — never exposes `output_text`).
    pub async fn list_ai_usage_logs(
        &self,
        actor_id: Uuid,
        limit: i64,
    ) -> Result<Vec<AiUsageLogDto>, AdminError> {
        self.ensure_admin(actor_id).await?;
        let rows = sqlx::query(
            r#"
            SELECT id, user_id, feature, provider, model, prompt_tokens,
                   completion_tokens, redaction_count, status, created_at
            FROM ai_generations
            ORDER BY created_at DESC
            LIMIT $1
            "#,
        )
        .bind(limit.clamp(1, 200))
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| AiUsageLogDto {
                id: r.get("id"),
                user_id: r.get("user_id"),
                feature: r.get("feature"),
                provider: r.get("provider"),
                model: r.get("model"),
                prompt_tokens: r.get("prompt_tokens"),
                completion_tokens: r.get("completion_tokens"),
                redaction_count: r.get("redaction_count"),
                status: r.get("status"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    /// Explicit RBAC Scenario 7 guard: Admin CANNOT read diary content without a separate global viewer scope.
    pub async fn read_diary_content_for_admin(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
    ) -> Result<String, AdminError> {
        self.ensure_admin(actor_id).await?;
        let has_viewer_global = self
            .has_role_with_scope(actor_id, "viewer", Some("global"))
            .await?;
        if !has_viewer_global {
            return Err(AdminError::Forbidden(
                "admin cannot read diary content without a separate global viewer scope"
                    .to_string(),
            ));
        }

        let html: String = sqlx::query_scalar(
            r#"SELECT content_html FROM diary_entries WHERE id = $1 AND status IN ('published', 'locked')"#,
        )
        .bind(diary_entry_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AdminError::NotFound("diary entry not found".to_string()))?;

        self.write_audit(
            actor_id,
            AuditCategory::Security,
            "admin.diary_content.read_with_viewer_scope",
            "diary_entries",
            Some(diary_entry_id),
            json!({}),
        )
        .await?;

        Ok(html)
    }
}

fn extract_actor_id(headers: &HeaderMap) -> Result<Uuid, AdminError> {
    headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(AdminError::Unauthorized)
}

async fn get_settings_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
) -> Result<Json<InstallationSettingsDto>, AdminError> {
    Ok(Json(s.get_settings(extract_actor_id(&headers)?).await?))
}

async fn update_settings_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Json(req): Json<InstallationSettingsDto>,
) -> Result<Json<InstallationSettingsDto>, AdminError> {
    Ok(Json(
        s.update_settings(extract_actor_id(&headers)?, req).await?,
    ))
}

async fn upsert_calendar_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Json(req): Json<UpdateCalendarDayRequest>,
) -> Result<Json<Value>, AdminError> {
    let id = s
        .upsert_calendar_day(extract_actor_id(&headers)?, req)
        .await?;
    Ok(Json(json!({ "id": id })))
}

async fn assign_role_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Json(req): Json<AssignUserRoleRequest>,
) -> Result<Json<Value>, AdminError> {
    let id = s.assign_user_role(extract_actor_id(&headers)?, req).await?;
    Ok(Json(json!({ "id": id })))
}

async fn list_integrations_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
) -> Result<Json<Vec<IntegrationSourceSummary>>, AdminError> {
    Ok(Json(
        s.list_integrations(extract_actor_id(&headers)?).await?,
    ))
}

async fn toggle_integration_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<ToggleIntegrationRequest>,
) -> Result<StatusCode, AdminError> {
    s.toggle_integration(extract_actor_id(&headers)?, id, req.is_active)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn diary_version_logs_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Query(q): Query<LogFilterQuery>,
) -> Result<Json<Vec<DiaryVersionLogDto>>, AdminError> {
    Ok(Json(
        s.list_diary_version_logs(extract_actor_id(&headers)?, q.limit)
            .await?,
    ))
}

async fn user_activity_logs_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Query(q): Query<LogFilterQuery>,
) -> Result<Json<Vec<AuditLogEntryDto>>, AdminError> {
    Ok(Json(
        s.list_user_activity_logs(extract_actor_id(&headers)?, q.limit)
            .await?,
    ))
}

async fn security_logs_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Query(q): Query<LogFilterQuery>,
) -> Result<Json<Vec<AuditLogEntryDto>>, AdminError> {
    Ok(Json(
        s.list_security_logs(extract_actor_id(&headers)?, q.limit)
            .await?,
    ))
}

async fn integration_logs_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Query(q): Query<LogFilterQuery>,
) -> Result<Json<Vec<IntegrationEventLogDto>>, AdminError> {
    Ok(Json(
        s.list_integration_logs(extract_actor_id(&headers)?, q.limit)
            .await?,
    ))
}

async fn mcp_logs_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Query(q): Query<LogFilterQuery>,
) -> Result<Json<Vec<AuditLogEntryDto>>, AdminError> {
    Ok(Json(
        s.list_mcp_logs(extract_actor_id(&headers)?, q.limit)
            .await?,
    ))
}

async fn ai_usage_logs_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Query(q): Query<LogFilterQuery>,
) -> Result<Json<Vec<AiUsageLogDto>>, AdminError> {
    Ok(Json(
        s.list_ai_usage_logs(extract_actor_id(&headers)?, q.limit)
            .await?,
    ))
}

async fn diary_content_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, AdminError> {
    let html = s
        .read_diary_content_for_admin(extract_actor_id(&headers)?, id)
        .await?;
    Ok(Json(json!({ "content_html": html })))
}

pub fn admin_router(service: AdminService) -> Router {
    Router::new()
        .route(
            "/api/v1/admin/settings",
            get(get_settings_h).put(update_settings_h),
        )
        .route("/api/v1/admin/calendar", put(upsert_calendar_h))
        .route("/api/v1/admin/roles", post(assign_role_h))
        .route("/api/v1/admin/integrations", get(list_integrations_h))
        .route(
            "/api/v1/admin/integrations/:id/toggle",
            post(toggle_integration_h),
        )
        .route(
            "/api/v1/admin/logs/diary-versions",
            get(diary_version_logs_h),
        )
        .route(
            "/api/v1/admin/logs/user-activity",
            get(user_activity_logs_h),
        )
        .route("/api/v1/admin/logs/security", get(security_logs_h))
        .route("/api/v1/admin/logs/integrations", get(integration_logs_h))
        .route("/api/v1/admin/logs/mcp", get(mcp_logs_h))
        .route("/api/v1/admin/logs/ai-usage", get(ai_usage_logs_h))
        .route("/api/v1/admin/diaries/:id/content", get(diary_content_h))
        .with_state(service)
}
