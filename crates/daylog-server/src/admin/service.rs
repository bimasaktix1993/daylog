use super::*;

#[derive(Clone)]
pub struct AdminService {
    pub(super) pool: PgPool,
}

impl AdminService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub(super) async fn has_role_with_scope(
        &self,
        user_id: Uuid,
        role_code: &str,
        scope_type: Option<&str>,
    ) -> Result<bool, AdminError> {
        let exists = match scope_type {
            Some(scope) => {
                daylog_db::org::query_scalar::<_, bool>(daylog_db::org::SQL_ADMIN_01)
                    .bind(user_id)
                    .bind(role_code)
                    .bind(scope)
                    .fetch_one(&self.pool)
                    .await?
            }
            None => {
                daylog_db::org::query_scalar::<_, bool>(daylog_db::org::SQL_ADMIN_02)
                    .bind(user_id)
                    .bind(role_code)
                    .fetch_one(&self.pool)
                    .await?
            }
        };
        Ok(exists)
    }

    pub(super) async fn ensure_admin(&self, actor_id: Uuid) -> Result<(), AdminError> {
        if !self.has_role_with_scope(actor_id, "admin", None).await? {
            return Err(AdminError::Forbidden("admin role required".to_string()));
        }
        Ok(())
    }

    pub(super) async fn write_audit(
        &self,
        actor_id: Uuid,
        category: AuditCategory,
        action: &str,
        entity_type: &str,
        entity_id: Option<Uuid>,
        metadata: Value,
    ) -> Result<(), AdminError> {
        daylog_db::org::query(daylog_db::org::SQL_ADMIN_03)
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
        let row = daylog_db::org::query(daylog_db::org::SQL_ADMIN_04)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| {
                AdminError::NotFound("installation_settings not initialized".to_string())
            })?;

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

        let settings_id: Uuid = daylog_db::org::query_scalar(daylog_db::org::SQL_ADMIN_05)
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
        let id: Uuid = daylog_db::org::query_scalar(daylog_db::org::SQL_ADMIN_06)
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

        let id: Uuid = daylog_db::org::query_scalar(daylog_db::org::SQL_ADMIN_07)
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
        let rows = daylog_db::org::query(daylog_db::org::SQL_ADMIN_08)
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
        let affected = daylog_db::org::query(daylog_db::org::SQL_ADMIN_09)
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
}
