use std::collections::HashSet;
use std::sync::Arc;

use bytes::Bytes;
use chrono::{DateTime, Utc};
use daylog_core::rbac::{
    authorize, resolve_active_subordinates, AccessDenied, DataScope, DiaryResource, DiaryStatus,
    Operation, ReportingEdge, ResourceTarget, Role, RoleAssignment, Subject, UserStatus,
};
use hmac::{Hmac, Mac};
use object_store::path::Path as ObjectPath;
use object_store::{ObjectStore, PutPayload};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use sha2::Sha256;
use sqlx::{FromRow, PgPool};
use thiserror::Error;
use uuid::Uuid;

type HmacSha256 = Hmac<Sha256>;

pub const MAX_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_ENTRY_ATTACHMENTS_BYTES: i64 = 25 * 1024 * 1024;
pub const DEFAULT_SIGNED_URL_TTL_SECS: i64 = 300;
pub const MAX_SIGNED_URL_TTL_SECS: i64 = 900;

#[derive(Debug, Error)]
pub enum CollaborationError {
    #[error("access denied: {0}")]
    AccessDenied(#[from] AccessDenied),
    #[error("resource not found")]
    NotFound,
    #[error("attachment cannot be empty")]
    EmptyFile,
    #[error("file type or MIME type is not allowed: {0}")]
    InvalidFileType(String),
    #[error("attachment exceeds maximum file size of 10 MB")]
    FileTooLarge,
    #[error("total attachments for this diary entry exceed maximum quota of 25 MB")]
    EntryAttachmentQuotaExceeded,
    #[error("signed attachment URL is invalid or expired")]
    InvalidOrExpiredSignedUrl,
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("object storage error: {0}")]
    ObjectStore(#[from] object_store::Error),
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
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

#[derive(Debug, Clone)]
pub struct CreateDiaryTemplate {
    pub org_unit_id: Uuid,
    pub name: String,
    pub schema_json: JsonValue,
    pub is_default: bool,
    pub created_by: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct UpdateDiaryTemplate {
    pub name: Option<String>,
    pub schema_json: Option<JsonValue>,
    pub is_default: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedAttachmentUrl {
    pub attachment_id: Uuid,
    pub url: String,
    pub expires_at: i64,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct DiaryTag {
    pub id: Uuid,
    pub diary_entry_id: Uuid,
    pub author_id: Uuid,
    pub tag_name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct DiaryComment {
    pub id: Uuid,
    pub diary_entry_id: Uuid,
    pub author_id: Uuid,
    pub body: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct DiaryReaction {
    pub id: Uuid,
    pub diary_entry_id: Uuid,
    pub author_id: Uuid,
    pub emoji: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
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
pub struct AddCommentResult {
    pub comment: DiaryComment,
    pub notified_user_ids: Vec<Uuid>,
}

/// Validates that the file extension and MIME type both belong to the strict allowlist
/// and match each other (PRD Section 15.1).
pub fn validate_attachment_type(
    file_name: &str,
    mime_type: &str,
) -> Result<(), CollaborationError> {
    let ext = file_name
        .rsplit_once('.')
        .map(|(_, e)| e.trim().to_ascii_lowercase())
        .filter(|e| !e.is_empty())
        .ok_or_else(|| CollaborationError::InvalidFileType("missing file extension".to_string()))?;

    let normalized_mime = mime_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    let allowed = matches!(
        (ext.as_str(), normalized_mime.as_str()),
        ("pdf", "application/pdf")
            | ("png", "image/png")
            | ("jpg" | "jpeg", "image/jpeg")
            | ("webp", "image/webp")
            | ("txt", "text/plain")
            | ("csv", "text/csv")
            | ("doc", "application/msword")
            | (
                "docx",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            )
            | ("xls", "application/vnd.ms-excel")
            | (
                "xlsx",
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
            )
            | ("ppt", "application/vnd.ms-powerpoint")
            | (
                "pptx",
                "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            )
    );

    if !allowed {
        return Err(CollaborationError::InvalidFileType(format!(
            ".{ext} ({normalized_mime})"
        )));
    }
    Ok(())
}

fn sanitize_file_name(file_name: &str) -> String {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or("attachment");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "attachment".to_string()
    } else {
        cleaned
    }
}

/// Extracts unique `@mention` handles from text while ignoring embedded email addresses
/// (e.g., `mail@example.com`).
pub fn extract_mentions(text: &str) -> Vec<String> {
    let mut mentions = Vec::new();
    let mut seen = HashSet::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        if chars[i] == '@' {
            let preceded_by_word = i > 0
                && (chars[i - 1].is_ascii_alphanumeric()
                    || matches!(chars[i - 1], '.' | '_' | '-'));
            if !preceded_by_word {
                let start = i + 1;
                let mut end = start;
                while end < chars.len()
                    && (chars[end].is_ascii_alphanumeric() || matches!(chars[end], '.' | '_' | '-'))
                {
                    end += 1;
                }
                while end > start && matches!(chars[end - 1], '.' | '-') {
                    end -= 1;
                }
                if end > start {
                    let token: String = chars[start..end].iter().collect();
                    let key = token.to_ascii_lowercase();
                    if seen.insert(key) {
                        mentions.push(token);
                    }
                    i = end;
                    continue;
                }
            }
        }
        i += 1;
    }

    mentions
}

pub struct CollaborationService<'a> {
    pool: &'a PgPool,
    store: Arc<dyn ObjectStore>,
    signing_secret: Vec<u8>,
}

impl<'a> CollaborationService<'a> {
    pub fn new(pool: &'a PgPool, store: Arc<dyn ObjectStore>, signing_secret: Vec<u8>) -> Self {
        Self {
            pool,
            store,
            signing_secret,
        }
    }

    // -------------------------------------------------------------------------
    // RBAC Helpers (backed by daylog-core::rbac)
    // -------------------------------------------------------------------------

    async fn load_subject(&self, user_id: Uuid) -> Result<Subject, CollaborationError> {
        let user_status: Option<String> =
            sqlx::query_scalar("SELECT status FROM users WHERE id = $1")
                .bind(user_id)
                .fetch_optional(self.pool)
                .await?;
        let Some(status_str) = user_status else {
            return Err(CollaborationError::NotFound);
        };
        let status = if status_str == "active" {
            UserStatus::Active
        } else {
            UserStatus::Inactive
        };

        let role_rows: Vec<(String, String, Option<Uuid>)> = sqlx::query_as(
            r#"
            SELECT role_code, scope_type, scope_target_id
            FROM user_roles
            WHERE user_id = $1
              AND is_active = TRUE
              AND revoked_at IS NULL
            "#,
        )
        .bind(user_id)
        .fetch_all(self.pool)
        .await?;

        let mut roles = Vec::with_capacity(role_rows.len());
        for (role_code, scope_type, scope_target_id) in role_rows {
            if let (Some(role), Ok(scope)) = (
                Role::from_db_code(&role_code),
                DataScope::from_db_scope(&scope_type, scope_target_id),
            ) {
                roles.push(RoleAssignment::new(role, scope));
            }
        }

        let team_ids: Vec<Uuid> = sqlx::query_scalar(
            r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#,
        )
        .bind(user_id)
        .fetch_all(self.pool)
        .await?;
        let active_team_ids: HashSet<Uuid> = team_ids.into_iter().collect();

        #[derive(FromRow)]
        struct ReportingEdgeRow {
            employee_id: Uuid,
            manager_id: Uuid,
            effective_from: DateTime<Utc>,
            effective_to: Option<DateTime<Utc>>,
        }

        let edge_rows = sqlx::query_as::<_, ReportingEdgeRow>(
            r#"
            SELECT employee_id, manager_id, effective_from, effective_to
            FROM reporting_relationships
            "#,
        )
        .fetch_all(self.pool)
        .await?;
        let edges: Vec<ReportingEdge> = edge_rows
            .into_iter()
            .map(|r| ReportingEdge {
                employee_id: r.employee_id,
                manager_id: r.manager_id,
                effective_from: r.effective_from,
                effective_to: r.effective_to,
            })
            .collect();
        let active_subordinate_ids = resolve_active_subordinates(user_id, &edges, Utc::now());

        Ok(Subject {
            user_id,
            status,
            roles,
            active_team_ids,
            team_peer_read_enabled: true,
            active_subordinate_ids,
        })
    }

    async fn load_diary_resource(
        &self,
        diary_entry_id: Uuid,
    ) -> Result<DiaryResource, CollaborationError> {
        let entry_row: Option<(Uuid, String, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            r#"
            SELECT de.user_id, de.status, u.primary_branch_id, u.primary_dept_id
            FROM diary_entries de
            INNER JOIN users u ON u.id = de.user_id
            WHERE de.id = $1
            "#,
        )
        .bind(diary_entry_id)
        .fetch_optional(self.pool)
        .await?;

        let Some((owner_id, status_str, owner_branch_id, owner_dept_id)) = entry_row else {
            return Err(CollaborationError::NotFound);
        };

        let status = match status_str.as_str() {
            "draft" => DiaryStatus::Draft,
            "published" => DiaryStatus::Published,
            "locked" => DiaryStatus::Locked,
            _ => DiaryStatus::Locked,
        };

        let owner_teams: Vec<Uuid> = sqlx::query_scalar(
            r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#,
        )
        .bind(owner_id)
        .fetch_all(self.pool)
        .await?;

        Ok(DiaryResource {
            owner_id,
            owner_branch_id,
            owner_dept_id,
            owner_team_ids: owner_teams.into_iter().collect(),
            status,
        })
    }

    async fn authorize_diary(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        operation: Operation,
    ) -> Result<DiaryResource, CollaborationError> {
        let subject = self.load_subject(actor_id).await?;
        let diary = self.load_diary_resource(diary_entry_id).await?;
        authorize(&subject, operation, &ResourceTarget::Diary(diary.clone()))?;
        Ok(diary)
    }

    fn sign_attachment_download(
        &self,
        attachment_id: Uuid,
        actor_id: Uuid,
        expires_at: i64,
    ) -> String {
        let mut mac =
            HmacSha256::new_from_slice(&self.signing_secret).expect("HMAC accepts key of any size");
        mac.update(format!("{attachment_id}:{actor_id}:{expires_at}").as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }

    fn verify_attachment_signature(
        &self,
        attachment_id: Uuid,
        actor_id: Uuid,
        expires_at: i64,
        signature: &str,
    ) -> bool {
        let Ok(sig_bytes) = hex::decode(signature) else {
            return false;
        };
        let mut mac =
            HmacSha256::new_from_slice(&self.signing_secret).expect("HMAC accepts key of any size");
        mac.update(format!("{attachment_id}:{actor_id}:{expires_at}").as_bytes());
        mac.verify_slice(&sig_bytes).is_ok()
    }

    // -------------------------------------------------------------------------
    // Department Templates (FR-DIARY-002)
    // -------------------------------------------------------------------------

    pub async fn create_template(
        &self,
        input: CreateDiaryTemplate,
    ) -> Result<DiaryTemplate, CollaborationError> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(CollaborationError::InvalidInput(
                "template name cannot be empty".to_string(),
            ));
        }

        let mut tx = self.pool.begin().await?;
        if input.is_default {
            sqlx::query(
                r#"
                UPDATE diary_templates
                SET is_default = FALSE
                WHERE org_unit_id = $1 AND is_default = TRUE AND is_active = TRUE
                "#,
            )
            .bind(input.org_unit_id)
            .execute(&mut *tx)
            .await?;
        }

        let created = sqlx::query_as::<_, DiaryTemplate>(
            r#"
            INSERT INTO diary_templates (org_unit_id, name, schema_json, is_default, created_by)
            VALUES ($1, $2, $3, $4, $5)
            RETURNING id, org_unit_id, name, schema_json, is_default, is_active, created_by, created_at, updated_at
            "#,
        )
        .bind(input.org_unit_id)
        .bind(name)
        .bind(input.schema_json)
        .bind(input.is_default)
        .bind(input.created_by)
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(created)
    }

    pub async fn list_templates_for_org_unit(
        &self,
        org_unit_id: Uuid,
    ) -> Result<Vec<DiaryTemplate>, CollaborationError> {
        let rows = sqlx::query_as::<_, DiaryTemplate>(
            r#"
            SELECT id, org_unit_id, name, schema_json, is_default, is_active, created_by, created_at, updated_at
            FROM diary_templates
            WHERE org_unit_id = $1 AND is_active = TRUE
            ORDER BY is_default DESC, created_at DESC
            "#,
        )
        .bind(org_unit_id)
        .fetch_all(self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn update_template(
        &self,
        template_id: Uuid,
        input: UpdateDiaryTemplate,
    ) -> Result<DiaryTemplate, CollaborationError> {
        let mut tx = self.pool.begin().await?;
        let existing = sqlx::query_as::<_, DiaryTemplate>(
            r#"
            SELECT id, org_unit_id, name, schema_json, is_default, is_active, created_by, created_at, updated_at
            FROM diary_templates
            WHERE id = $1 AND is_active = TRUE
            "#,
        )
        .bind(template_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CollaborationError::NotFound)?;

        let new_name = match input.name {
            Some(n) => {
                let trimmed = n.trim().to_string();
                if trimmed.is_empty() {
                    return Err(CollaborationError::InvalidInput(
                        "template name cannot be empty".to_string(),
                    ));
                }
                trimmed
            }
            None => existing.name,
        };
        let new_schema = input.schema_json.unwrap_or(existing.schema_json);
        let new_default = input.is_default.unwrap_or(existing.is_default);

        if new_default && !existing.is_default {
            sqlx::query(
                r#"
                UPDATE diary_templates
                SET is_default = FALSE
                WHERE org_unit_id = $1 AND id <> $2 AND is_default = TRUE AND is_active = TRUE
                "#,
            )
            .bind(existing.org_unit_id)
            .bind(template_id)
            .execute(&mut *tx)
            .await?;
        }

        let updated = sqlx::query_as::<_, DiaryTemplate>(
            r#"
            UPDATE diary_templates
            SET name = $2, schema_json = $3, is_default = $4
            WHERE id = $1
            RETURNING id, org_unit_id, name, schema_json, is_default, is_active, created_by, created_at, updated_at
            "#,
        )
        .bind(template_id)
        .bind(new_name)
        .bind(new_schema)
        .bind(new_default)
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(updated)
    }

    pub async fn delete_template(&self, template_id: Uuid) -> Result<(), CollaborationError> {
        let res = sqlx::query(
            r#"
            UPDATE diary_templates
            SET is_active = FALSE, is_default = FALSE
            WHERE id = $1 AND is_active = TRUE
            "#,
        )
        .bind(template_id)
        .execute(self.pool)
        .await?;

        if res.rows_affected() == 0 {
            return Err(CollaborationError::NotFound);
        }
        Ok(())
    }

    /// Automatically suggests the active default template for the user's primary department
    /// when creating a new diary entry (FR-DIARY-002).
    pub async fn suggest_template_for_user(
        &self,
        user_id: Uuid,
    ) -> Result<Option<DiaryTemplate>, CollaborationError> {
        let dept_id: Option<Uuid> =
            sqlx::query_scalar("SELECT primary_dept_id FROM users WHERE id = $1")
                .bind(user_id)
                .fetch_optional(self.pool)
                .await?
                .flatten();

        let Some(org_unit_id) = dept_id else {
            return Ok(None);
        };

        let tpl = sqlx::query_as::<_, DiaryTemplate>(
            r#"
            SELECT id, org_unit_id, name, schema_json, is_default, is_active, created_by, created_at, updated_at
            FROM diary_templates
            WHERE org_unit_id = $1 AND is_active = TRUE
            ORDER BY is_default DESC, created_at DESC
            LIMIT 1
            "#,
        )
        .bind(org_unit_id)
        .fetch_optional(self.pool)
        .await?;

        Ok(tpl)
    }

    // -------------------------------------------------------------------------
    // Attachments via object_store (PRD Section 15.1)
    // -------------------------------------------------------------------------

    pub async fn upload_attachment(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        file_name: &str,
        mime_type: &str,
        content: Bytes,
    ) -> Result<Attachment, CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::UpdateDiary)
            .await?;

        if content.is_empty() {
            return Err(CollaborationError::EmptyFile);
        }
        if content.len() > MAX_ATTACHMENT_BYTES {
            return Err(CollaborationError::FileTooLarge);
        }
        validate_attachment_type(file_name, mime_type)?;

        let existing_total: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(size_bytes), 0)::BIGINT FROM attachments WHERE diary_entry_id = $1",
        )
        .bind(diary_entry_id)
        .fetch_one(self.pool)
        .await?;

        let size_bytes = content.len() as i64;
        if existing_total + size_bytes > MAX_ENTRY_ATTACHMENTS_BYTES {
            return Err(CollaborationError::EntryAttachmentQuotaExceeded);
        }

        let attachment_id = Uuid::new_v4();
        let safe_name = sanitize_file_name(file_name);
        let file_key = format!("diaries/{diary_entry_id}/{attachment_id}/{safe_name}");
        let object_path = ObjectPath::from(file_key.as_str());

        self.store
            .put(&object_path, PutPayload::from_bytes(content))
            .await?;

        let attachment = sqlx::query_as::<_, Attachment>(
            r#"
            INSERT INTO attachments (id, diary_entry_id, uploaded_by, file_name, file_key, mime_type, size_bytes)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id, diary_entry_id, uploaded_by, file_name, file_key, mime_type, size_bytes, created_at
            "#,
        )
        .bind(attachment_id)
        .bind(diary_entry_id)
        .bind(actor_id)
        .bind(safe_name)
        .bind(file_key)
        .bind(mime_type.trim().to_ascii_lowercase())
        .bind(size_bytes)
        .fetch_one(self.pool)
        .await?;

        Ok(attachment)
    }

    pub async fn create_signed_download_url(
        &self,
        actor_id: Uuid,
        attachment_id: Uuid,
        ttl_seconds: Option<i64>,
    ) -> Result<SignedAttachmentUrl, CollaborationError> {
        let attachment = sqlx::query_as::<_, Attachment>(
            r#"
            SELECT id, diary_entry_id, uploaded_by, file_name, file_key, mime_type, size_bytes, created_at
            FROM attachments
            WHERE id = $1
            "#,
        )
        .bind(attachment_id)
        .fetch_optional(self.pool)
        .await?
        .ok_or(CollaborationError::NotFound)?;

        self.authorize_diary(actor_id, attachment.diary_entry_id, Operation::ReadDiary)
            .await?;

        let ttl = ttl_seconds
            .unwrap_or(DEFAULT_SIGNED_URL_TTL_SECS)
            .clamp(1, MAX_SIGNED_URL_TTL_SECS);
        let expires_at = Utc::now().timestamp() + ttl;
        let signature = self.sign_attachment_download(attachment.id, actor_id, expires_at);
        let url = format!(
            "/api/attachments/{}/download?expires={}&sig={}",
            attachment.id, expires_at, signature
        );

        Ok(SignedAttachmentUrl {
            attachment_id: attachment.id,
            url,
            expires_at,
            signature,
        })
    }

    pub async fn download_attachment_with_signed_url(
        &self,
        actor_id: Uuid,
        attachment_id: Uuid,
        expires_at: i64,
        signature: &str,
    ) -> Result<(Attachment, Bytes), CollaborationError> {
        if Utc::now().timestamp() > expires_at {
            return Err(CollaborationError::InvalidOrExpiredSignedUrl);
        }
        if !self.verify_attachment_signature(attachment_id, actor_id, expires_at, signature) {
            return Err(CollaborationError::InvalidOrExpiredSignedUrl);
        }

        let attachment = sqlx::query_as::<_, Attachment>(
            r#"
            SELECT id, diary_entry_id, uploaded_by, file_name, file_key, mime_type, size_bytes, created_at
            FROM attachments
            WHERE id = $1
            "#,
        )
        .bind(attachment_id)
        .fetch_optional(self.pool)
        .await?
        .ok_or(CollaborationError::NotFound)?;

        // Re-verify RBAC at download time in case permissions changed since URL issuance
        self.authorize_diary(actor_id, attachment.diary_entry_id, Operation::ReadDiary)
            .await?;

        let object_path = ObjectPath::from(attachment.file_key.as_str());
        let bytes = self.store.get(&object_path).await?.bytes().await?;
        Ok((attachment, bytes))
    }

    // -------------------------------------------------------------------------
    // Tags (FR-DIARY-001, FR-DIARY-005)
    // -------------------------------------------------------------------------

    pub async fn add_tag(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        tag_name: &str,
    ) -> Result<DiaryTag, CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::UpdateDiary)
            .await?;

        let normalized = tag_name.trim().to_ascii_lowercase();
        if normalized.is_empty() || normalized.len() > 64 {
            return Err(CollaborationError::InvalidInput(
                "tag must be between 1 and 64 characters".to_string(),
            ));
        }

        let tag = sqlx::query_as::<_, DiaryTag>(
            r#"
            INSERT INTO tags (diary_entry_id, author_id, tag_name)
            VALUES ($1, $2, $3)
            ON CONFLICT (diary_entry_id, tag_name) DO UPDATE SET tag_name = EXCLUDED.tag_name
            RETURNING id, diary_entry_id, author_id, tag_name, created_at
            "#,
        )
        .bind(diary_entry_id)
        .bind(actor_id)
        .bind(normalized)
        .fetch_one(self.pool)
        .await?;

        Ok(tag)
    }

    pub async fn remove_tag(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        tag_name: &str,
    ) -> Result<(), CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::UpdateDiary)
            .await?;

        let normalized = tag_name.trim().to_ascii_lowercase();
        sqlx::query("DELETE FROM tags WHERE diary_entry_id = $1 AND tag_name = $2")
            .bind(diary_entry_id)
            .bind(normalized)
            .execute(self.pool)
            .await?;
        Ok(())
    }

    pub async fn list_tags(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
    ) -> Result<Vec<DiaryTag>, CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::ReadDiary)
            .await?;

        let rows = sqlx::query_as::<_, DiaryTag>(
            r#"
            SELECT id, diary_entry_id, author_id, tag_name, created_at
            FROM tags
            WHERE diary_entry_id = $1
            ORDER BY tag_name ASC
            "#,
        )
        .bind(diary_entry_id)
        .fetch_all(self.pool)
        .await?;
        Ok(rows)
    }

    // -------------------------------------------------------------------------
    // Comments, Reactions, & RBAC-filtered @mentions (FR-DIARY-005)
    // -------------------------------------------------------------------------

    pub async fn add_comment(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        body: &str,
    ) -> Result<AddCommentResult, CollaborationError> {
        let diary = self
            .authorize_diary(actor_id, diary_entry_id, Operation::CommentOrReactDiary)
            .await?;

        let trimmed = body.trim();
        if trimmed.is_empty() {
            return Err(CollaborationError::InvalidInput(
                "comment body cannot be empty".to_string(),
            ));
        }

        let comment = sqlx::query_as::<_, DiaryComment>(
            r#"
            INSERT INTO comments (diary_entry_id, author_id, body)
            VALUES ($1, $2, $3)
            RETURNING id, diary_entry_id, author_id, body, created_at, updated_at
            "#,
        )
        .bind(diary_entry_id)
        .bind(actor_id)
        .bind(trimmed)
        .fetch_one(self.pool)
        .await?;

        let notified_user_ids = self
            .dispatch_rbac_filtered_mentions(
                actor_id,
                diary_entry_id,
                Some(comment.id),
                &diary,
                trimmed,
            )
            .await?;

        Ok(AddCommentResult {
            comment,
            notified_user_ids,
        })
    }

    async fn dispatch_rbac_filtered_mentions(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        comment_id: Option<Uuid>,
        diary: &DiaryResource,
        text: &str,
    ) -> Result<Vec<Uuid>, CollaborationError> {
        let tokens = extract_mentions(text);
        if tokens.is_empty() {
            return Ok(Vec::new());
        }

        let mut notified = Vec::new();
        let mut seen_users = HashSet::new();

        for token in tokens {
            let lowered = token.to_ascii_lowercase();
            let candidate_id: Option<Uuid> = sqlx::query_scalar(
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
            )
            .bind(&lowered)
            .fetch_optional(self.pool)
            .await?;

            let Some(target_user_id) = candidate_id else {
                continue;
            };
            if target_user_id == actor_id || !seen_users.insert(target_user_id) {
                continue;
            }

            // FR-DIARY-005: only emit mention notification event if mentioned user can read the entry
            let target_subject = self.load_subject(target_user_id).await?;
            if authorize(
                &target_subject,
                Operation::ReadDiary,
                &ResourceTarget::Diary(diary.clone()),
            )
            .is_ok()
            {
                sqlx::query(
                    r#"
                    INSERT INTO mention_notification_events
                        (diary_entry_id, comment_id, actor_id, mentioned_user_id, status)
                    VALUES ($1, $2, $3, $4, 'pending')
                    "#,
                )
                .bind(diary_entry_id)
                .bind(comment_id)
                .bind(actor_id)
                .bind(target_user_id)
                .execute(self.pool)
                .await?;
                notified.push(target_user_id);
            }
        }

        Ok(notified)
    }

    pub async fn list_comments(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
    ) -> Result<Vec<DiaryComment>, CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::ReadDiary)
            .await?;

        let rows = sqlx::query_as::<_, DiaryComment>(
            r#"
            SELECT id, diary_entry_id, author_id, body, created_at, updated_at
            FROM comments
            WHERE diary_entry_id = $1
            ORDER BY created_at ASC
            "#,
        )
        .bind(diary_entry_id)
        .fetch_all(self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn add_reaction(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        emoji: &str,
    ) -> Result<DiaryReaction, CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::CommentOrReactDiary)
            .await?;

        let trimmed = emoji.trim();
        if trimmed.is_empty() || trimmed.len() > 32 {
            return Err(CollaborationError::InvalidInput(
                "reaction emoji must be between 1 and 32 bytes".to_string(),
            ));
        }

        let reaction = sqlx::query_as::<_, DiaryReaction>(
            r#"
            INSERT INTO reactions (diary_entry_id, author_id, emoji)
            VALUES ($1, $2, $3)
            ON CONFLICT (diary_entry_id, author_id, emoji) DO UPDATE SET emoji = EXCLUDED.emoji
            RETURNING id, diary_entry_id, author_id, emoji, created_at
            "#,
        )
        .bind(diary_entry_id)
        .bind(actor_id)
        .bind(trimmed)
        .fetch_one(self.pool)
        .await?;

        Ok(reaction)
    }

    pub async fn remove_reaction(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        emoji: &str,
    ) -> Result<(), CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::CommentOrReactDiary)
            .await?;

        sqlx::query(
            "DELETE FROM reactions WHERE diary_entry_id = $1 AND author_id = $2 AND emoji = $3",
        )
        .bind(diary_entry_id)
        .bind(actor_id)
        .bind(emoji.trim())
        .execute(self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_reactions(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
    ) -> Result<Vec<DiaryReaction>, CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::ReadDiary)
            .await?;

        let rows = sqlx::query_as::<_, DiaryReaction>(
            r#"
            SELECT id, diary_entry_id, author_id, emoji, created_at
            FROM reactions
            WHERE diary_entry_id = $1
            ORDER BY created_at ASC
            "#,
        )
        .bind(diary_entry_id)
        .fetch_all(self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn list_mention_events_for_entry(
        &self,
        diary_entry_id: Uuid,
    ) -> Result<Vec<MentionNotificationEvent>, CollaborationError> {
        let rows = sqlx::query_as::<_, MentionNotificationEvent>(
            r#"
            SELECT id, diary_entry_id, comment_id, actor_id, mentioned_user_id, status, created_at
            FROM mention_notification_events
            WHERE diary_entry_id = $1
            ORDER BY created_at ASC
            "#,
        )
        .bind(diary_entry_id)
        .fetch_all(self.pool)
        .await?;
        Ok(rows)
    }
}
