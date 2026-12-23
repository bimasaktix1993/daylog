use super::*;
use daylog_db::integrations::ActivityPatch;

impl<'a> IntegrationApiService<'a> {
    pub async fn patch_activity(
        &self,
        source_id: Uuid,
        external_id: &str,
        request: PatchActivityRequest,
    ) -> Result<ActivityItem, IntegrationApiError> {
        let incoming_ts =
            parse_rfc3339_with_offset(&request.source_updated_at, "source_updated_at")?
                .with_timezone(&Utc);

        let updated = self
            .repo()
            .patch_activity(
                source_id,
                external_id,
                incoming_ts,
                ActivityPatch {
                    title: request.title,
                    description: request.description,
                    status: request.status,
                    source_url: request.source_url,
                    metadata: request.metadata,
                },
            )
            .await?
            .ok_or(IntegrationApiError::ActivityNotFound)?;

        Ok(updated)
    }

    pub async fn soft_delete_activity(
        &self,
        source_id: Uuid,
        external_id: &str,
        source_updated_at: &str,
    ) -> Result<ActivityItem, IntegrationApiError> {
        let incoming_ts =
            parse_rfc3339_with_offset(source_updated_at, "source_updated_at")?.with_timezone(&Utc);

        let updated = self
            .repo()
            .soft_delete_activity(source_id, external_id, incoming_ts)
            .await?
            .ok_or(IntegrationApiError::ActivityNotFound)?;

        Ok(updated)
    }

    pub async fn list_review_queue(
        &self,
        source_id: Uuid,
    ) -> Result<Vec<IntegrationEvent>, IntegrationApiError> {
        let rows = self.repo().review_queue(source_id).await?;
        Ok(rows)
    }

    pub async fn replay_event(
        &self,
        event_id: Uuid,
    ) -> Result<ActivityItemResult, IntegrationApiError> {
        let event = self
            .repo()
            .event_by_id(event_id)
            .await?
            .ok_or(IntegrationApiError::EventNotFound)?;

        let item: ActivityPayload = serde_json::from_value(event.payload).map_err(|e| {
            IntegrationApiError::ValidationFailed(format!("Payload replay invalid: {e}"))
        })?;

        let result = self
            .upsert_single_activity(event.integration_source_id, &event.batch_id, &item, false)
            .await?;

        let new_status = if result.status == "upserted" {
            "replayed"
        } else {
            "queued_for_mapping"
        };
        self.repo()
            .update_event_status(event_id, new_status)
            .await?;

        Ok(result)
    }

    pub async fn set_hidden_by_user(
        &self,
        activity_id: Uuid,
        actor_id: Uuid,
        hidden: bool,
    ) -> Result<ActivityItem, IntegrationApiError> {
        let existing_owner = self.repo().activity_owner(activity_id).await?;

        match existing_owner {
            None => return Err(IntegrationApiError::ActivityNotFound),
            Some(Some(owner_id)) if owner_id == actor_id => {}
            _ => return Err(IntegrationApiError::Forbidden),
        }

        let updated = self.repo().set_hidden_by_user(activity_id, hidden).await?;
        Ok(updated)
    }

    /// Lists activity items for a user/date. When `include_hidden` is `false` (default/public view),
    /// hidden items are excluded; authorized managers pass `include_hidden = true` and see them
    /// flagged with `is_hidden_by_user = true` (BR-007).
    pub async fn list_activities_for_viewer(
        &self,
        owner_id: Uuid,
        date: NaiveDate,
        include_hidden: bool,
    ) -> Result<Vec<ActivityItem>, IntegrationApiError> {
        let rows = self
            .repo()
            .activities_for_user_date(owner_id, date, include_hidden)
            .await?;
        Ok(rows)
    }
}

// -----------------------------------------------------------------------------
// Axum HTTP Handlers & OpenAPI 3.1 Annotations
// -----------------------------------------------------------------------------

pub(super) fn extract_api_key(headers: &HeaderMap) -> Option<&str> {
    if let Some(val) = headers.get("x-api-key").and_then(|v| v.to_str().ok()) {
        return Some(val.trim());
    }
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(str::trim)
}
