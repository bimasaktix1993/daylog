//! Repository queries for the `collaboration` domain.
//!
//! Every static query here is checked against the schema at compile time
//! through the `sqlx::query*!` macros (offline cache in `.sqlx/`).
//!
//! Queries that must run inside a caller-owned transaction are exposed as
//! associated functions taking `&mut PgConnection`.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ReportingEdgeRow {
    pub employee_id: Uuid,
    pub manager_id: Uuid,
    pub effective_from: DateTime<Utc>,
    pub effective_to: Option<DateTime<Utc>>,
}

/// Owner and organisational placement of a diary entry, used for RBAC checks.
#[derive(Debug, Clone)]
pub struct DiaryAccessRow {
    pub user_id: Uuid,
    pub status: String,
    pub primary_branch_id: Option<Uuid>,
    pub primary_dept_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiaryTemplate {
    pub id: Uuid,
    pub org_unit_id: Uuid,
    pub name: String,
    pub schema_json: JsonValue,
    pub is_default: bool,
    pub is_active: bool,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attachment {
    pub id: Uuid,
    pub diary_entry_id: Uuid,
    pub uploaded_by: Uuid,
    pub file_name: String,
    pub file_key: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct NewAttachment<'a> {
    pub id: Uuid,
    pub diary_entry_id: Uuid,
    pub uploaded_by: Uuid,
    pub file_name: &'a str,
    pub file_key: &'a str,
    pub mime_type: &'a str,
    pub size_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiaryTag {
    pub id: Uuid,
    pub diary_entry_id: Uuid,
    pub author_id: Uuid,
    pub tag_name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiaryComment {
    pub id: Uuid,
    pub diary_entry_id: Uuid,
    pub author_id: Uuid,
    pub body: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiaryReaction {
    pub id: Uuid,
    pub diary_entry_id: Uuid,
    pub author_id: Uuid,
    pub emoji: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MentionNotificationEvent {
    pub id: Uuid,
    pub diary_entry_id: Uuid,
    pub comment_id: Option<Uuid>,
    pub actor_id: Uuid,
    pub mentioned_user_id: Uuid,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct CollaborationRepository {
    pool: PgPool,
}

impl CollaborationRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    // ---------------------------------------------------------------------
    // RBAC inputs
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
            WHERE user_id = $1
              AND is_active = TRUE
              AND revoked_at IS NULL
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
            SELECT
                employee_id,
                manager_id,
                effective_from AS "effective_from: DateTime<Utc>",
                effective_to AS "effective_to: DateTime<Utc>"
            FROM reporting_relationships
            "#,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn diary_access(
        &self,
        diary_entry_id: Uuid,
    ) -> Result<Option<DiaryAccessRow>, sqlx::Error> {
        sqlx::query_as!(
            DiaryAccessRow,
            r#"
            SELECT de.user_id, de.status, u.primary_branch_id, u.primary_dept_id
            FROM diary_entries de
            INNER JOIN users u ON u.id = de.user_id
            WHERE de.id = $1
            "#,
            diary_entry_id,
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// Primary department of a user; `None` when the user is missing or has none.
    pub async fn user_primary_dept_id(&self, user_id: Uuid) -> Result<Option<Uuid>, sqlx::Error> {
        Ok(
            sqlx::query_scalar!("SELECT primary_dept_id FROM users WHERE id = $1", user_id)
                .fetch_optional(&self.pool)
                .await?
                .flatten(),
        )
    }

    // ---------------------------------------------------------------------
    // Department templates (FR-DIARY-002)
    // ---------------------------------------------------------------------

    /// Clears the current default template of an org unit (transaction-scoped).
    pub async fn clear_default_templates(
        conn: &mut PgConnection,
        org_unit_id: Uuid,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE diary_templates
            SET is_default = FALSE
            WHERE org_unit_id = $1 AND is_default = TRUE AND is_active = TRUE
            "#,
            org_unit_id,
        )
        .execute(conn)
        .await?;
        Ok(res.rows_affected())
    }

    /// Clears the default flag of every other template of an org unit (transaction-scoped).
    pub async fn clear_other_default_templates(
        conn: &mut PgConnection,
        org_unit_id: Uuid,
        template_id: Uuid,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE diary_templates
            SET is_default = FALSE
            WHERE org_unit_id = $1 AND id <> $2 AND is_default = TRUE AND is_active = TRUE
            "#,
            org_unit_id,
            template_id,
        )
        .execute(conn)
        .await?;
        Ok(res.rows_affected())
    }

    /// Inserts a new template (transaction-scoped).
    pub async fn insert_template(
        conn: &mut PgConnection,
        org_unit_id: Uuid,
        name: &str,
        schema_json: JsonValue,
        is_default: bool,
        created_by: Option<Uuid>,
    ) -> Result<DiaryTemplate, sqlx::Error> {
        sqlx::query_as!(
            DiaryTemplate,
            r#"
            INSERT INTO diary_templates (org_unit_id, name, schema_json, is_default, created_by)
            VALUES ($1, $2, $3, $4, $5)
            RETURNING
                id,
                org_unit_id,
                name,
                schema_json,
                is_default,
                is_active,
                created_by,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            "#,
            org_unit_id,
            name,
            schema_json,
            is_default,
            created_by,
        )
        .fetch_one(conn)
        .await
    }

    pub async fn list_active_templates(
        &self,
        org_unit_id: Uuid,
    ) -> Result<Vec<DiaryTemplate>, sqlx::Error> {
        sqlx::query_as!(
            DiaryTemplate,
            r#"
            SELECT
                id,
                org_unit_id,
                name,
                schema_json,
                is_default,
                is_active,
                created_by,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            FROM diary_templates
            WHERE org_unit_id = $1 AND is_active = TRUE
            ORDER BY is_default DESC, created_at DESC
            "#,
            org_unit_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    /// Looks up an active template by id (transaction-scoped).
    pub async fn find_active_template(
        conn: &mut PgConnection,
        template_id: Uuid,
    ) -> Result<Option<DiaryTemplate>, sqlx::Error> {
        sqlx::query_as!(
            DiaryTemplate,
            r#"
            SELECT
                id,
                org_unit_id,
                name,
                schema_json,
                is_default,
                is_active,
                created_by,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            FROM diary_templates
            WHERE id = $1 AND is_active = TRUE
            "#,
            template_id,
        )
        .fetch_optional(conn)
        .await
    }

    /// Overwrites a template's editable fields (transaction-scoped).
    pub async fn update_template(
        conn: &mut PgConnection,
        template_id: Uuid,
        name: &str,
        schema_json: JsonValue,
        is_default: bool,
    ) -> Result<DiaryTemplate, sqlx::Error> {
        sqlx::query_as!(
            DiaryTemplate,
            r#"
            UPDATE diary_templates
            SET name = $2, schema_json = $3, is_default = $4
            WHERE id = $1
            RETURNING
                id,
                org_unit_id,
                name,
                schema_json,
                is_default,
                is_active,
                created_by,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            "#,
            template_id,
            name,
            schema_json,
            is_default,
        )
        .fetch_one(conn)
        .await
    }

    /// Soft-deletes an active template; returns the number of rows affected.
    pub async fn deactivate_template(&self, template_id: Uuid) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE diary_templates
            SET is_active = FALSE, is_default = FALSE
            WHERE id = $1 AND is_active = TRUE
            "#,
            template_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn default_template_for_org_unit(
        &self,
        org_unit_id: Uuid,
    ) -> Result<Option<DiaryTemplate>, sqlx::Error> {
        sqlx::query_as!(
            DiaryTemplate,
            r#"
            SELECT
                id,
                org_unit_id,
                name,
                schema_json,
                is_default,
                is_active,
                created_by,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            FROM diary_templates
            WHERE org_unit_id = $1 AND is_active = TRUE
            ORDER BY is_default DESC, created_at DESC
            LIMIT 1
            "#,
            org_unit_id,
        )
        .fetch_optional(&self.pool)
        .await
    }

    // ---------------------------------------------------------------------
    // Attachments (PRD Section 15.1)
    // ---------------------------------------------------------------------

    pub async fn attachment_total_bytes(&self, diary_entry_id: Uuid) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT COALESCE(SUM(size_bytes), 0)::BIGINT AS "total!"
            FROM attachments
            WHERE diary_entry_id = $1
            "#,
            diary_entry_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn insert_attachment(
        &self,
        new: NewAttachment<'_>,
    ) -> Result<Attachment, sqlx::Error> {
        sqlx::query_as!(
            Attachment,
            r#"
            INSERT INTO attachments (id, diary_entry_id, uploaded_by, file_name, file_key, mime_type, size_bytes)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING
                id,
                diary_entry_id,
                uploaded_by,
                file_name,
                file_key,
                mime_type,
                size_bytes,
                created_at AS "created_at: DateTime<Utc>"
            "#,
            new.id,
            new.diary_entry_id,
            new.uploaded_by,
            new.file_name,
            new.file_key,
            new.mime_type,
            new.size_bytes,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn attachment_by_id(
        &self,
        attachment_id: Uuid,
    ) -> Result<Option<Attachment>, sqlx::Error> {
        sqlx::query_as!(
            Attachment,
            r#"
            SELECT
                id,
                diary_entry_id,
                uploaded_by,
                file_name,
                file_key,
                mime_type,
                size_bytes,
                created_at AS "created_at: DateTime<Utc>"
            FROM attachments
            WHERE id = $1
            "#,
            attachment_id,
        )
        .fetch_optional(&self.pool)
        .await
    }

    // ---------------------------------------------------------------------
    // Tags (FR-DIARY-001, FR-DIARY-005)
    // ---------------------------------------------------------------------

    pub async fn upsert_tag(
        &self,
        diary_entry_id: Uuid,
        author_id: Uuid,
        tag_name: &str,
    ) -> Result<DiaryTag, sqlx::Error> {
        sqlx::query_as!(
            DiaryTag,
            r#"
            INSERT INTO tags (diary_entry_id, author_id, tag_name)
            VALUES ($1, $2, $3)
            ON CONFLICT (diary_entry_id, tag_name) DO UPDATE SET tag_name = EXCLUDED.tag_name
            RETURNING
                id,
                diary_entry_id,
                author_id,
                tag_name,
                created_at AS "created_at: DateTime<Utc>"
            "#,
            diary_entry_id,
            author_id,
            tag_name,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn delete_tag(
        &self,
        diary_entry_id: Uuid,
        tag_name: &str,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            "DELETE FROM tags WHERE diary_entry_id = $1 AND tag_name = $2",
            diary_entry_id,
            tag_name,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn list_tags(&self, diary_entry_id: Uuid) -> Result<Vec<DiaryTag>, sqlx::Error> {
        sqlx::query_as!(
            DiaryTag,
            r#"
            SELECT
                id,
                diary_entry_id,
                author_id,
                tag_name,
                created_at AS "created_at: DateTime<Utc>"
            FROM tags
            WHERE diary_entry_id = $1
            ORDER BY tag_name ASC
            "#,
            diary_entry_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    // ---------------------------------------------------------------------
    // Comments, mentions & reactions (FR-DIARY-005)
    // ---------------------------------------------------------------------

    pub async fn insert_comment(
        &self,
        diary_entry_id: Uuid,
        author_id: Uuid,
        body: &str,
    ) -> Result<DiaryComment, sqlx::Error> {
        sqlx::query_as!(
            DiaryComment,
            r#"
            INSERT INTO comments (diary_entry_id, author_id, body)
            VALUES ($1, $2, $3)
            RETURNING
                id,
                diary_entry_id,
                author_id,
                body,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            "#,
            diary_entry_id,
            author_id,
            body,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn list_comments(
        &self,
        diary_entry_id: Uuid,
    ) -> Result<Vec<DiaryComment>, sqlx::Error> {
        sqlx::query_as!(
            DiaryComment,
            r#"
            SELECT
                id,
                diary_entry_id,
                author_id,
                body,
                created_at AS "created_at: DateTime<Utc>",
                updated_at AS "updated_at: DateTime<Utc>"
            FROM comments
            WHERE diary_entry_id = $1
            ORDER BY created_at ASC
            "#,
            diary_entry_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    /// Resolves an `@mention` handle (already lower-cased) to an active user by
    /// NIK, full email, or email local part.
    pub async fn find_active_user_by_handle(
        &self,
        handle: &str,
    ) -> Result<Option<Uuid>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT id
            FROM users
            WHERE status = 'active'
              AND (
                  LOWER(nik) = $1
                  OR LOWER(email) = $1
                  OR LOWER(SPLIT_PART(email, '@', 1)) = $1
              )
            LIMIT 1
            "#,
            handle,
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn insert_mention_event(
        &self,
        diary_entry_id: Uuid,
        comment_id: Option<Uuid>,
        actor_id: Uuid,
        mentioned_user_id: Uuid,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            INSERT INTO mention_notification_events
                (diary_entry_id, comment_id, actor_id, mentioned_user_id, status)
            VALUES ($1, $2, $3, $4, 'pending')
            "#,
            diary_entry_id,
            comment_id,
            actor_id,
            mentioned_user_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn list_mention_events(
        &self,
        diary_entry_id: Uuid,
    ) -> Result<Vec<MentionNotificationEvent>, sqlx::Error> {
        sqlx::query_as!(
            MentionNotificationEvent,
            r#"
            SELECT
                id,
                diary_entry_id,
                comment_id,
                actor_id,
                mentioned_user_id,
                status,
                created_at AS "created_at: DateTime<Utc>"
            FROM mention_notification_events
            WHERE diary_entry_id = $1
            ORDER BY created_at ASC
            "#,
            diary_entry_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn upsert_reaction(
        &self,
        diary_entry_id: Uuid,
        author_id: Uuid,
        emoji: &str,
    ) -> Result<DiaryReaction, sqlx::Error> {
        sqlx::query_as!(
            DiaryReaction,
            r#"
            INSERT INTO reactions (diary_entry_id, author_id, emoji)
            VALUES ($1, $2, $3)
            ON CONFLICT (diary_entry_id, author_id, emoji) DO UPDATE SET emoji = EXCLUDED.emoji
            RETURNING
                id,
                diary_entry_id,
                author_id,
                emoji,
                created_at AS "created_at: DateTime<Utc>"
            "#,
            diary_entry_id,
            author_id,
            emoji,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn delete_reaction(
        &self,
        diary_entry_id: Uuid,
        author_id: Uuid,
        emoji: &str,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            "DELETE FROM reactions WHERE diary_entry_id = $1 AND author_id = $2 AND emoji = $3",
            diary_entry_id,
            author_id,
            emoji,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn list_reactions(
        &self,
        diary_entry_id: Uuid,
    ) -> Result<Vec<DiaryReaction>, sqlx::Error> {
        sqlx::query_as!(
            DiaryReaction,
            r#"
            SELECT
                id,
                diary_entry_id,
                author_id,
                emoji,
                created_at AS "created_at: DateTime<Utc>"
            FROM reactions
            WHERE diary_entry_id = $1
            ORDER BY created_at ASC
            "#,
            diary_entry_id,
        )
        .fetch_all(&self.pool)
        .await
    }
}
