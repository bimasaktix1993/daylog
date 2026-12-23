//! Repository queries for the `integrations` domain (Data Integration API,
//! webhooks and the Sales external context panel).
//!
//! Every static query here is checked against the schema at compile time
//! through the `sqlx::query*!` macros (offline cache in `.sqlx/`).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

/// Registered integration source (credentials are never returned).
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct IntegrationSource {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub auth_type: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Activity item ingested from an integration source.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ActivityItem {
    pub id: Uuid,
    pub integration_source_id: Uuid,
    pub external_id: String,
    pub user_id: Option<Uuid>,
    pub team_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub activity_type: String,
    pub title: String,
    pub description: Option<String>,
    pub activity_date: NaiveDate,
    pub activity_timestamp: DateTime<Utc>,
    pub received_timestamp: DateTime<Utc>,
    pub source_url: Option<String>,
    pub status: String,
    pub is_hidden_by_user: bool,
    pub user_note: Option<String>,
    pub is_late: bool,
    pub is_deleted: bool,
    pub source_updated_at: DateTime<Utc>,
    pub metadata: JsonValue,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Raw integration event (batch record, unmapped activity, replay state).
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct IntegrationEvent {
    pub id: Uuid,
    pub batch_id: String,
    pub integration_source_id: Uuid,
    pub idempotency_key: Option<String>,
    pub external_id: Option<String>,
    pub event_type: String,
    pub payload: JsonValue,
    pub payload_status: String,
    pub error_message: Option<String>,
    pub retry_count: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Input for [`IntegrationsRepository::upsert_activity`].
#[derive(Debug, Clone)]
pub struct UpsertActivity<'a> {
    pub integration_source_id: Uuid,
    pub external_id: &'a str,
    pub user_id: Option<Uuid>,
    pub team_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub activity_type: &'a str,
    pub title: &'a str,
    pub description: Option<&'a str>,
    pub activity_date: NaiveDate,
    pub activity_timestamp: DateTime<Utc>,
    pub source_url: Option<&'a str>,
    pub status: &'a str,
    pub is_late: bool,
    pub source_updated_at: DateTime<Utc>,
    pub metadata: &'a JsonValue,
}

/// Partial update for [`IntegrationsRepository::patch_activity`]; `None`
/// keeps the stored value.
#[derive(Debug, Clone, Default)]
pub struct ActivityPatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: Option<String>,
    pub source_url: Option<String>,
    pub metadata: Option<JsonValue>,
}

/// Active employee targeted by the Sales context panel.
#[derive(Debug, Clone)]
pub struct SalesUserRow {
    pub id: Uuid,
    pub nik: String,
    pub primary_branch_id: Option<Uuid>,
    pub primary_dept_id: Option<Uuid>,
}

/// Local integration activity shown in the Sales context panel.
#[derive(Debug, Clone)]
pub struct LocalActivityRow {
    pub external_id: String,
    pub activity_type: String,
    pub title: String,
    pub description: Option<String>,
    pub activity_date: NaiveDate,
    pub activity_timestamp: DateTime<Utc>,
    pub source_url: Option<String>,
    pub status: String,
    pub metadata: JsonValue,
}

/// Reporting line used to resolve active subordinates.
#[derive(Debug, Clone)]
pub struct ReportingEdgeRow {
    pub employee_id: Uuid,
    pub manager_id: Uuid,
    pub effective_from: DateTime<Utc>,
    pub effective_to: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct IntegrationsRepository {
    pool: PgPool,
}

impl IntegrationsRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    // ---------------------------------------------------------------------
    // Integration sources & employee resolution
    // ---------------------------------------------------------------------

    pub async fn register_source(
        &self,
        slug: &str,
        name: &str,
        auth_type: &str,
        api_key_hash: Option<&str>,
        webhook_secret: Option<&str>,
    ) -> Result<IntegrationSource, sqlx::Error> {
        sqlx::query_as!(
            IntegrationSource,
            r#"
            INSERT INTO integration_sources (slug, name, auth_type, api_key_hash, webhook_secret, status)
            VALUES ($1, $2, $3, $4, $5, 'active')
            RETURNING id, slug, name, auth_type, status,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            "#,
            slug,
            name,
            auth_type,
            api_key_hash,
            webhook_secret,
        )
        .fetch_one(&self.pool)
        .await
    }

    /// Finds an active source by its current or previous API key hash.
    pub async fn find_active_source_by_api_key_hash(
        &self,
        api_key_hash: &str,
    ) -> Result<Option<IntegrationSource>, sqlx::Error> {
        sqlx::query_as!(
            IntegrationSource,
            r#"
            SELECT id, slug, name, auth_type, status,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            FROM integration_sources
            WHERE status = 'active'
              AND (api_key_hash = $1 OR previous_api_key_hash = $1)
            LIMIT 1
            "#,
            api_key_hash,
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// Returns `(source_id, webhook_secret)` of an active source by slug.
    pub async fn active_webhook_source(
        &self,
        slug: &str,
    ) -> Result<Option<(Uuid, Option<String>)>, sqlx::Error> {
        let row = sqlx::query!(
            "SELECT id, webhook_secret FROM integration_sources WHERE slug = $1 AND status = 'active' LIMIT 1",
            slug,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| (r.id, r.webhook_secret)))
    }

    pub async fn upsert_identity_mapping(
        &self,
        source_id: Uuid,
        external_user_id: &str,
        user_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO external_identity_mappings (integration_source_id, external_user_id, user_id)
            VALUES ($1, $2, $3)
            ON CONFLICT (integration_source_id, external_user_id) DO UPDATE SET
                user_id = EXCLUDED.user_id
            "#,
            source_id,
            external_user_id,
            user_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn mapped_active_user_id(
        &self,
        source_id: Uuid,
        external_user_id: &str,
    ) -> Result<Option<Uuid>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT u.id
            FROM external_identity_mappings m
            INNER JOIN users u ON u.id = m.user_id
            WHERE m.integration_source_id = $1
              AND m.external_user_id = $2
              AND u.status = 'active'
            LIMIT 1
            "#,
            source_id,
            external_user_id,
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn active_user_id_by_nik(&self, nik: &str) -> Result<Option<Uuid>, sqlx::Error> {
        sqlx::query_scalar!(
            "SELECT id FROM users WHERE nik = $1 AND status = 'active' LIMIT 1",
            nik,
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn active_user_id_by_email(&self, email: &str) -> Result<Option<Uuid>, sqlx::Error> {
        sqlx::query_scalar!(
            "SELECT id FROM users WHERE LOWER(email) = LOWER($1) AND status = 'active' LIMIT 1",
            email,
        )
        .fetch_optional(&self.pool)
        .await
    }

    // ---------------------------------------------------------------------
    // Activity items
    // ---------------------------------------------------------------------

    pub async fn diary_status_for(
        &self,
        user_id: Uuid,
        entry_date: NaiveDate,
    ) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar!(
            "SELECT status FROM diary_entries WHERE user_id = $1 AND entry_date = $2 LIMIT 1",
            user_id,
            entry_date as _,
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// Idempotent upsert keyed by `(integration_source_id, external_id)`,
    /// guarding against out-of-order older `source_updated_at` values.
    pub async fn upsert_activity(
        &self,
        input: UpsertActivity<'_>,
    ) -> Result<ActivityItem, sqlx::Error> {
        sqlx::query_as!(
            ActivityItem,
            r#"
            INSERT INTO activity_items (
                integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description, activity_date, activity_timestamp,
                received_timestamp, source_url, status, is_late, is_deleted,
                source_updated_at, metadata
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW(), $11, $12, $13, FALSE, $14, $15)
            ON CONFLICT (integration_source_id, external_id) DO UPDATE SET
                user_id = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.user_id ELSE activity_items.user_id END,
                team_id = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.team_id ELSE activity_items.team_id END,
                branch_id = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.branch_id ELSE activity_items.branch_id END,
                activity_type = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.activity_type ELSE activity_items.activity_type END,
                title = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.title ELSE activity_items.title END,
                description = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.description ELSE activity_items.description END,
                source_url = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.source_url ELSE activity_items.source_url END,
                status = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.status ELSE activity_items.status END,
                metadata = CASE WHEN EXCLUDED.source_updated_at >= activity_items.source_updated_at THEN EXCLUDED.metadata ELSE activity_items.metadata END,
                source_updated_at = GREATEST(activity_items.source_updated_at, EXCLUDED.source_updated_at),
                is_late = activity_items.is_late OR EXCLUDED.is_late
            RETURNING
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description,
                activity_date AS "activity_date: NaiveDate",
                activity_timestamp AS "activity_timestamp: DateTime<Utc>",
                received_timestamp AS "received_timestamp: DateTime<Utc>",
                source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted,
                source_updated_at AS "source_updated_at: DateTime<Utc>",
                metadata,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            "#,
            input.integration_source_id,
            input.external_id,
            input.user_id,
            input.team_id,
            input.branch_id,
            input.activity_type,
            input.title,
            input.description,
            input.activity_date as _,
            input.activity_timestamp as _,
            input.source_url,
            input.status,
            input.is_late,
            input.source_updated_at as _,
            input.metadata,
        )
        .fetch_one(&self.pool)
        .await
    }

    /// Applies a partial update when `incoming_ts` is not older than the
    /// stored `source_updated_at`. Returns `None` when the item is unknown.
    pub async fn patch_activity(
        &self,
        source_id: Uuid,
        external_id: &str,
        incoming_ts: DateTime<Utc>,
        patch: ActivityPatch,
    ) -> Result<Option<ActivityItem>, sqlx::Error> {
        sqlx::query_as!(
            ActivityItem,
            r#"
            UPDATE activity_items
            SET
                title = CASE WHEN $3 >= source_updated_at THEN COALESCE($4, title) ELSE title END,
                description = CASE WHEN $3 >= source_updated_at THEN COALESCE($5, description) ELSE description END,
                status = CASE WHEN $3 >= source_updated_at THEN COALESCE($6, status) ELSE status END,
                source_url = CASE WHEN $3 >= source_updated_at THEN COALESCE($7, source_url) ELSE source_url END,
                metadata = CASE WHEN $3 >= source_updated_at THEN COALESCE($8, metadata) ELSE metadata END,
                source_updated_at = GREATEST(source_updated_at, $3)
            WHERE integration_source_id = $1 AND external_id = $2
            RETURNING
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description,
                activity_date AS "activity_date: NaiveDate",
                activity_timestamp AS "activity_timestamp: DateTime<Utc>",
                received_timestamp AS "received_timestamp: DateTime<Utc>",
                source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted,
                source_updated_at AS "source_updated_at: DateTime<Utc>",
                metadata,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            "#,
            source_id,
            external_id,
            incoming_ts as _,
            patch.title,
            patch.description,
            patch.status,
            patch.source_url,
            patch.metadata,
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// Soft-deletes an item when `incoming_ts` is not older than the stored
    /// `source_updated_at`. Returns `None` when the item is unknown.
    pub async fn soft_delete_activity(
        &self,
        source_id: Uuid,
        external_id: &str,
        incoming_ts: DateTime<Utc>,
    ) -> Result<Option<ActivityItem>, sqlx::Error> {
        sqlx::query_as!(
            ActivityItem,
            r#"
            UPDATE activity_items
            SET
                is_deleted = CASE WHEN $3 >= source_updated_at THEN TRUE ELSE is_deleted END,
                status = CASE WHEN $3 >= source_updated_at THEN 'deleted' ELSE status END,
                source_updated_at = GREATEST(source_updated_at, $3)
            WHERE integration_source_id = $1 AND external_id = $2
            RETURNING
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description,
                activity_date AS "activity_date: NaiveDate",
                activity_timestamp AS "activity_timestamp: DateTime<Utc>",
                received_timestamp AS "received_timestamp: DateTime<Utc>",
                source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted,
                source_updated_at AS "source_updated_at: DateTime<Utc>",
                metadata,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            "#,
            source_id,
            external_id,
            incoming_ts as _,
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// Returns `None` when the activity does not exist, `Some(None)` when it
    /// is a team/branch activity without an owner.
    pub async fn activity_owner(
        &self,
        activity_id: Uuid,
    ) -> Result<Option<Option<Uuid>>, sqlx::Error> {
        sqlx::query_scalar!(
            "SELECT user_id FROM activity_items WHERE id = $1",
            activity_id,
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn set_hidden_by_user(
        &self,
        activity_id: Uuid,
        hidden: bool,
    ) -> Result<ActivityItem, sqlx::Error> {
        sqlx::query_as!(
            ActivityItem,
            r#"
            UPDATE activity_items
            SET is_hidden_by_user = $2
            WHERE id = $1
            RETURNING
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description,
                activity_date AS "activity_date: NaiveDate",
                activity_timestamp AS "activity_timestamp: DateTime<Utc>",
                received_timestamp AS "received_timestamp: DateTime<Utc>",
                source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted,
                source_updated_at AS "source_updated_at: DateTime<Utc>",
                metadata,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            "#,
            activity_id,
            hidden,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn activities_for_user_date(
        &self,
        user_id: Uuid,
        activity_date: NaiveDate,
        include_hidden: bool,
    ) -> Result<Vec<ActivityItem>, sqlx::Error> {
        sqlx::query_as!(
            ActivityItem,
            r#"
            SELECT
                id, integration_source_id, external_id, user_id, team_id, branch_id,
                activity_type, title, description,
                activity_date AS "activity_date: NaiveDate",
                activity_timestamp AS "activity_timestamp: DateTime<Utc>",
                received_timestamp AS "received_timestamp: DateTime<Utc>",
                source_url, status, is_hidden_by_user, user_note,
                is_late, is_deleted,
                source_updated_at AS "source_updated_at: DateTime<Utc>",
                metadata,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            FROM activity_items
            WHERE user_id = $1
              AND activity_date = $2
              AND is_deleted = FALSE
              AND ($3 = TRUE OR is_hidden_by_user = FALSE)
            ORDER BY activity_timestamp ASC
            "#,
            user_id,
            activity_date as _,
            include_hidden,
        )
        .fetch_all(&self.pool)
        .await
    }

    // ---------------------------------------------------------------------
    // Integration events
    // ---------------------------------------------------------------------

    pub async fn queue_unmapped_activity_event(
        &self,
        batch_id: &str,
        source_id: Uuid,
        external_id: &str,
        payload: JsonValue,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO integration_events
                (batch_id, integration_source_id, external_id, event_type, payload, payload_status, error_message)
            VALUES ($1, $2, $3, 'activity_upsert', $4, 'queued_for_mapping', 'Employee mapping not found or inactive')
            "#,
            batch_id,
            source_id,
            external_id,
            payload,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn batch_id_for_idempotency_key(
        &self,
        source_id: Uuid,
        idempotency_key: &str,
    ) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT batch_id
            FROM integration_events
            WHERE integration_source_id = $1 AND idempotency_key = $2
            LIMIT 1
            "#,
            source_id,
            idempotency_key,
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn record_batch_event(
        &self,
        batch_id: &str,
        source_id: Uuid,
        idempotency_key: &str,
        payload: JsonValue,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO integration_events
                (batch_id, integration_source_id, idempotency_key, event_type, payload, payload_status)
            VALUES ($1, $2, $3, 'activity_batch', $4, 'processed')
            "#,
            batch_id,
            source_id,
            idempotency_key,
            payload,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn review_queue(
        &self,
        source_id: Uuid,
    ) -> Result<Vec<IntegrationEvent>, sqlx::Error> {
        sqlx::query_as!(
            IntegrationEvent,
            r#"
            SELECT id, batch_id, integration_source_id, idempotency_key, external_id,
                   event_type, payload, payload_status, error_message, retry_count,
                   created_at AS "created_at: DateTime<Utc>",
                   updated_at AS "updated_at: DateTime<Utc>"
            FROM integration_events
            WHERE integration_source_id = $1
              AND payload_status IN ('queued_for_mapping', 'failed')
            ORDER BY created_at ASC
            "#,
            source_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn event_by_id(
        &self,
        event_id: Uuid,
    ) -> Result<Option<IntegrationEvent>, sqlx::Error> {
        sqlx::query_as!(
            IntegrationEvent,
            r#"
            SELECT id, batch_id, integration_source_id, idempotency_key, external_id,
                   event_type, payload, payload_status, error_message, retry_count,
                   created_at AS "created_at: DateTime<Utc>",
                   updated_at AS "updated_at: DateTime<Utc>"
            FROM integration_events
            WHERE id = $1
            "#,
            event_id,
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// Sets the event's `payload_status` and bumps its `retry_count`.
    pub async fn update_event_status(
        &self,
        event_id: Uuid,
        payload_status: &str,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE integration_events
            SET payload_status = $2, retry_count = retry_count + 1
            WHERE id = $1
            "#,
            event_id,
            payload_status,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    // ---------------------------------------------------------------------
    // Sales external context panel
    // ---------------------------------------------------------------------

    pub async fn user_status(&self, user_id: Uuid) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar!("SELECT status FROM users WHERE id = $1", user_id)
            .fetch_optional(&self.pool)
            .await
    }

    pub async fn active_roles(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<(String, String, Option<Uuid>)>, sqlx::Error> {
        let rows = sqlx::query!(
            r#"
            SELECT role_code, scope_type, scope_target_id
            FROM user_roles
            WHERE user_id = $1 AND is_active = TRUE AND revoked_at IS NULL
            "#,
            user_id,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.role_code, r.scope_type, r.scope_target_id))
            .collect())
    }

    pub async fn active_team_ids(&self, user_id: Uuid) -> Result<Vec<Uuid>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#,
            user_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn reporting_edges(&self) -> Result<Vec<ReportingEdgeRow>, sqlx::Error> {
        sqlx::query_as!(
            ReportingEdgeRow,
            r#"
            SELECT employee_id, manager_id,
                effective_from AS "effective_from: DateTime<Utc>",
                effective_to AS "effective_to: DateTime<Utc>"
            FROM reporting_relationships
            "#,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn active_sales_user_by_nik(
        &self,
        nik: &str,
    ) -> Result<Option<SalesUserRow>, sqlx::Error> {
        sqlx::query_as!(
            SalesUserRow,
            r#"
            SELECT id, nik, primary_branch_id, primary_dept_id
            FROM users
            WHERE nik = $1 AND status = 'active'
            LIMIT 1
            "#,
            nik,
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn local_activities_in_window(
        &self,
        user_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<LocalActivityRow>, sqlx::Error> {
        sqlx::query_as!(
            LocalActivityRow,
            r#"
            SELECT
                external_id, activity_type, title, description,
                activity_date AS "activity_date: NaiveDate",
                activity_timestamp AS "activity_timestamp: DateTime<Utc>",
                source_url, status, metadata
            FROM activity_items
            WHERE user_id = $1
              AND is_deleted = FALSE
              AND activity_date >= $2
              AND activity_date <= $3
            ORDER BY activity_timestamp ASC
            "#,
            user_id,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }
}
