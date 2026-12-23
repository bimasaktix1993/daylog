use super::*;

impl AdminService {
    /// Log 1/6: Diary Version History (metadata-only for Admin — never exposes diary content).
    pub async fn list_diary_version_logs(
        &self,
        actor_id: Uuid,
        limit: i64,
    ) -> Result<Vec<DiaryVersionLogDto>, AdminError> {
        self.ensure_admin(actor_id).await?;
        let rows = self.repo().diary_version_logs(limit.clamp(1, 200)).await?;

        Ok(rows
            .into_iter()
            .map(|r| DiaryVersionLogDto {
                id: r.id,
                diary_entry_id: r.diary_entry_id,
                version_number: r.version_number,
                edited_by: r.edited_by,
                edit_reason: r.edit_reason,
                created_at: r.created_at,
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
        let rows = self
            .repo()
            .audit_logs_by_categories(&cats, limit.clamp(1, 200))
            .await?;

        Ok(rows
            .into_iter()
            .map(|r| AuditLogEntryDto {
                id: r.id,
                actor_user_id: r.actor_user_id,
                category: r.category,
                action: r.action,
                entity_type: r.entity_type,
                entity_id: r.entity_id,
                metadata: r.metadata,
                created_at: r.created_at,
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
        let rows = self
            .repo()
            .integration_event_logs(limit.clamp(1, 200))
            .await?;

        Ok(rows
            .into_iter()
            .map(|r| IntegrationEventLogDto {
                id: r.id,
                batch_id: r.batch_id,
                integration_source_id: r.integration_source_id,
                external_id: r.external_id,
                event_type: r.event_type,
                payload_status: r.payload_status,
                error_message: r.error_message,
                retry_count: r.retry_count,
                created_at: r.created_at,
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
        let rows = self.repo().ai_usage_logs(limit.clamp(1, 200)).await?;

        Ok(rows
            .into_iter()
            .map(|r| AiUsageLogDto {
                id: r.id,
                user_id: r.user_id,
                feature: r.feature,
                provider: r.provider,
                model: r.model,
                prompt_tokens: r.prompt_tokens,
                completion_tokens: r.completion_tokens,
                redaction_count: r.redaction_count,
                status: r.status,
                created_at: r.created_at,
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

        let html = self
            .repo()
            .published_diary_content(diary_entry_id)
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

pub(super) fn extract_actor_id(headers: &HeaderMap) -> Result<Uuid, AdminError> {
    headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(AdminError::Unauthorized)
}
