use std::collections::HashSet;

use ammonia::Builder as AmmoniaBuilder;
use apalis::prelude::Storage;
use apalis_sql::postgres::PostgresStorage;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{patch, post};
use axum::{Json, Router};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use daylog_db::{
    diary::{DiaryEntryRecord, DiaryEntryVersionRecord, DiaryRepository},
    AuditLogRepository, CreateAuditLog,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as JsonValue};
use sqlx::PgPool;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow, Serialize, Deserialize)]
pub struct DiaryEntry {
    pub id: Uuid,
    pub user_id: Uuid,
    pub entry_date: NaiveDate,
    pub content_html: String,
    pub content_json: JsonValue,
    pub status: String,
    pub version: i32,
    pub published_at: Option<DateTime<Utc>>,
    pub locked_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize, Deserialize)]
pub struct DiaryEntryVersion {
    pub id: Uuid,
    pub diary_entry_id: Uuid,
    pub version_number: i32,
    pub content_snapshot: String,
    pub content_json_snapshot: JsonValue,
    pub edited_by: Uuid,
    pub edit_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
impl From<DiaryEntryRecord> for DiaryEntry {
    fn from(r: DiaryEntryRecord) -> Self {
        Self {
            id: r.id,
            user_id: r.user_id,
            entry_date: r.entry_date,
            content_html: r.content_html,
            content_json: r.content_json,
            status: r.status,
            version: r.version,
            published_at: r.published_at,
            locked_at: r.locked_at,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }
}

impl From<DiaryEntryVersionRecord> for DiaryEntryVersion {
    fn from(r: DiaryEntryVersionRecord) -> Self {
        Self {
            id: r.id,
            diary_entry_id: r.diary_entry_id,
            version_number: r.version_number,
            content_snapshot: r.content_snapshot,
            content_json_snapshot: r.content_json_snapshot,
            edited_by: r.edited_by,
            edit_reason: r.edit_reason,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoLockDiaryJob {
    pub run_at: DateTime<Utc>,
    pub organization_timezone: String,
}

#[derive(Debug, Error)]
pub enum DiaryError {
    #[error("diary entry already exists for this user and date")]
    AlreadyExists,
    #[error("diary entry not found")]
    NotFound,
    #[error("draft diary entries are strictly private to the owner")]
    DraftIsPrivate,
    #[error("diary entry is locked and cannot be edited")]
    EntryLocked,
    #[error(
        "optimistic concurrency conflict: expected stale version, current version is {current_version}"
    )]
    VersionConflict { current_version: i32 },
    #[error("only draft diary entries can be deleted by the owner")]
    CannotDeleteNonDraft,
    #[error("admin unlock requires a non-empty reason")]
    UnlockReasonRequired,
    #[error("invalid organization timezone: {0}")]
    InvalidTimezone(String),
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    #[error("apalis error: {0}")]
    Apalis(String),
}

impl DiaryError {
    pub fn status_code(&self) -> StatusCode {
        match self {
            Self::AlreadyExists | Self::VersionConflict { .. } => StatusCode::CONFLICT,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::DraftIsPrivate | Self::EntryLocked | Self::CannotDeleteNonDraft => {
                StatusCode::FORBIDDEN
            }
            Self::UnlockReasonRequired | Self::InvalidTimezone(_) => StatusCode::BAD_REQUEST,
            Self::Db(_) | Self::Apalis(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

/// Sanitizes rich-text diary HTML with a strict allowlist (anti-XSS).
pub fn sanitize_diary_html(raw_html: &str) -> String {
    let tags: HashSet<&str> = [
        "p",
        "br",
        "strong",
        "b",
        "em",
        "i",
        "u",
        "s",
        "ul",
        "ol",
        "li",
        "blockquote",
        "code",
        "pre",
        "a",
        "h1",
        "h2",
        "h3",
        "hr",
        "span",
    ]
    .into_iter()
    .collect();

    let url_schemes: HashSet<&str> = ["http", "https", "mailto"].into_iter().collect();

    AmmoniaBuilder::empty()
        .tags(tags)
        .add_tag_attributes("a", &["href", "title"])
        .url_schemes(url_schemes)
        .link_rel(Some("noopener noreferrer"))
        .clean(raw_html)
        .to_string()
}

pub async fn init_apalis_autolock_storage(
    pool: &PgPool,
) -> Result<PostgresStorage<AutoLockDiaryJob>, DiaryError> {
    let mut migrator = PostgresStorage::migrations();
    migrator.set_ignore_missing(true);
    migrator
        .run(pool)
        .await
        .map_err(|e| DiaryError::Apalis(e.to_string()))?;
    Ok(PostgresStorage::new(pool.clone()))
}

pub async fn enqueue_auto_lock_job(
    storage: &mut PostgresStorage<AutoLockDiaryJob>,
    job: AutoLockDiaryJob,
) -> Result<(), DiaryError> {
    storage
        .push(job)
        .await
        .map(|_| ())
        .map_err(|e| DiaryError::Apalis(e.to_string()))
}

#[derive(Debug, Deserialize)]
struct CreateDiaryRequest {
    entry_date: NaiveDate,
    content_html: String,
    #[serde(default)]
    content_json: JsonValue,
}

#[derive(Debug, Deserialize)]
struct UpdateDiaryRequest {
    expected_version: i32,
    content_html: String,
    #[serde(default)]
    content_json: JsonValue,
    edit_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PublishDiaryRequest {
    expected_version: i32,
}

#[derive(Debug, Deserialize)]
struct AdminUnlockRequest {
    reason: String,
}

fn extract_actor_id(headers: &HeaderMap) -> Result<Uuid, StatusCode> {
    headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(StatusCode::UNAUTHORIZED)
}

async fn http_create_draft(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Json(req): Json<CreateDiaryRequest>,
) -> Result<(StatusCode, Json<DiaryEntry>), StatusCode> {
    let actor_id = extract_actor_id(&headers)?;
    let svc = DiaryService::new(&pool);
    let entry = svc
        .create_draft(
            actor_id,
            req.entry_date,
            &req.content_html,
            req.content_json,
        )
        .await
        .map_err(|e| {
            crate::observability::record_diary_save_error();
            e.status_code()
        })?;
    Ok((StatusCode::CREATED, Json(entry)))
}

async fn http_update_entry(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(entry_id): Path<Uuid>,
    Json(req): Json<UpdateDiaryRequest>,
) -> Result<(StatusCode, Json<DiaryEntry>), StatusCode> {
    let actor_id = extract_actor_id(&headers)?;
    let svc = DiaryService::new(&pool);
    let entry = svc
        .update_entry(
            actor_id,
            entry_id,
            req.expected_version,
            &req.content_html,
            req.content_json,
            req.edit_reason.as_deref(),
        )
        .await
        .map_err(|e| {
            crate::observability::record_diary_save_error();
            e.status_code()
        })?;
    Ok((StatusCode::OK, Json(entry)))
}

async fn http_publish_entry(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(entry_id): Path<Uuid>,
    Json(req): Json<PublishDiaryRequest>,
) -> Result<(StatusCode, Json<DiaryEntry>), StatusCode> {
    let actor_id = extract_actor_id(&headers)?;
    let svc = DiaryService::new(&pool);
    let entry = svc
        .publish(actor_id, entry_id, req.expected_version)
        .await
        .map_err(|e| {
            crate::observability::record_diary_save_error();
            e.status_code()
        })?;
    Ok((StatusCode::OK, Json(entry)))
}

async fn http_admin_unlock(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(entry_id): Path<Uuid>,
    Json(req): Json<AdminUnlockRequest>,
) -> Result<(StatusCode, Json<DiaryEntry>), StatusCode> {
    let admin_id = extract_actor_id(&headers)?;
    let svc = DiaryService::new(&pool);
    let entry = svc
        .admin_unlock(admin_id, entry_id, &req.reason)
        .await
        .map_err(|e| {
            crate::observability::record_diary_save_error();
            e.status_code()
        })?;
    Ok((StatusCode::OK, Json(entry)))
}

pub fn diary_router(pool: PgPool) -> Router {
    Router::new()
        .route("/api/diaries", post(http_create_draft))
        .route("/api/diaries/:id", patch(http_update_entry))
        .route("/api/diaries/:id/publish", post(http_publish_entry))
        .route("/api/admin/diaries/:id/unlock", post(http_admin_unlock))
        .with_state(pool)
}

pub struct DiaryService<'a> {
    pool: &'a PgPool,
}

impl<'a> DiaryService<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    async fn fetch_by_id(&self, entry_id: Uuid) -> Result<Option<DiaryEntry>, DiaryError> {
        let row = DiaryRepository::new(self.pool.clone())
            .get_by_id(entry_id)
            .await?;
        Ok(row.map(DiaryEntry::from))
    }

    async fn record_version_snapshot(
        &self,
        entry: &DiaryEntry,
        edited_by: Uuid,
        edit_reason: Option<&str>,
    ) -> Result<(), DiaryError> {
        DiaryRepository::new(self.pool.clone())
            .insert_version(
                entry.id,
                entry.version,
                &entry.content_html,
                &entry.content_json,
                edited_by,
                edit_reason,
            )
            .await?;
        Ok(())
    }

    pub async fn create_draft(
        &self,
        user_id: Uuid,
        entry_date: NaiveDate,
        raw_html: &str,
        content_json: JsonValue,
    ) -> Result<DiaryEntry, DiaryError> {
        let sanitized_html = sanitize_diary_html(raw_html);
        let res = DiaryRepository::new(self.pool.clone())
            .create_draft(user_id, entry_date, &sanitized_html, content_json)
            .await;

        match res {
            Ok(entry) => Ok(entry.into()),
            Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23505") => {
                Err(DiaryError::AlreadyExists)
            }
            Err(err) => Err(DiaryError::Db(err)),
        }
    }

    pub async fn update_entry(
        &self,
        actor_id: Uuid,
        entry_id: Uuid,
        expected_version: i32,
        raw_html: &str,
        content_json: JsonValue,
        edit_reason: Option<&str>,
    ) -> Result<DiaryEntry, DiaryError> {
        let existing = self
            .fetch_by_id(entry_id)
            .await?
            .ok_or(DiaryError::NotFound)?;

        if existing.user_id != actor_id {
            return Err(DiaryError::DraftIsPrivate);
        }
        if existing.status == "locked" {
            return Err(DiaryError::EntryLocked);
        }

        let sanitized_html = sanitize_diary_html(raw_html);
        let updated = DiaryRepository::new(self.pool.clone())
            .update_entry_content(
                &sanitized_html,
                content_json,
                entry_id,
                actor_id,
                expected_version,
            )
            .await?
            .map(DiaryEntry::from);

        let Some(updated) = updated else {
            let current = self
                .fetch_by_id(entry_id)
                .await?
                .ok_or(DiaryError::NotFound)?;
            if current.status == "locked" {
                return Err(DiaryError::EntryLocked);
            }
            return Err(DiaryError::VersionConflict {
                current_version: current.version,
            });
        };

        // FR-DIARY-004: every post-publish edit creates an immutable snapshot in diary_entry_versions.
        if updated.status == "published" {
            self.record_version_snapshot(&updated, actor_id, edit_reason)
                .await?;
        }

        Ok(updated)
    }

    pub async fn publish(
        &self,
        actor_id: Uuid,
        entry_id: Uuid,
        expected_version: i32,
    ) -> Result<DiaryEntry, DiaryError> {
        let existing = self
            .fetch_by_id(entry_id)
            .await?
            .ok_or(DiaryError::NotFound)?;

        if existing.user_id != actor_id {
            return Err(DiaryError::DraftIsPrivate);
        }
        if existing.status == "locked" {
            return Err(DiaryError::EntryLocked);
        }

        let published = DiaryRepository::new(self.pool.clone())
            .publish_entry(entry_id, actor_id, expected_version)
            .await?
            .map(DiaryEntry::from);

        let Some(published) = published else {
            let current = self
                .fetch_by_id(entry_id)
                .await?
                .ok_or(DiaryError::NotFound)?;
            return Err(DiaryError::VersionConflict {
                current_version: current.version,
            });
        };

        self.record_version_snapshot(&published, actor_id, Some("publish"))
            .await?;

        Ok(published)
    }

    pub async fn get_for_viewer(
        &self,
        viewer_id: Uuid,
        entry_id: Uuid,
    ) -> Result<DiaryEntry, DiaryError> {
        let entry = self
            .fetch_by_id(entry_id)
            .await?
            .ok_or(DiaryError::NotFound)?;

        // BR-002: Draft entries are strictly private to the owner.
        if entry.status == "draft" && entry.user_id != viewer_id {
            return Err(DiaryError::DraftIsPrivate);
        }

        Ok(entry)
    }

    pub async fn delete_draft(&self, actor_id: Uuid, entry_id: Uuid) -> Result<(), DiaryError> {
        let existing = self
            .fetch_by_id(entry_id)
            .await?
            .ok_or(DiaryError::NotFound)?;

        if existing.user_id != actor_id || existing.status != "draft" {
            return Err(DiaryError::CannotDeleteNonDraft);
        }

        DiaryRepository::new(self.pool.clone())
            .delete_draft(entry_id, actor_id)
            .await?;
        Ok(())
    }

    pub async fn list_versions(
        &self,
        entry_id: Uuid,
    ) -> Result<Vec<DiaryEntryVersion>, DiaryError> {
        let rows = DiaryRepository::new(self.pool.clone())
            .list_versions(entry_id)
            .await?;
        Ok(rows.into_iter().map(DiaryEntryVersion::from).collect())
    }

    /// Locks all published entries whose H+1 23:59:59 edit window has elapsed in the organization's timezone.
    pub async fn auto_lock_expired_entries(
        &self,
        now: DateTime<Utc>,
        org_timezone: &str,
    ) -> Result<u64, DiaryError> {
        let tz: Tz = org_timezone
            .parse()
            .map_err(|_| DiaryError::InvalidTimezone(org_timezone.to_string()))?;
        let local_today = now.with_timezone(&tz).date_naive();
        // Entries for `entry_date` remain editable through H+1 (i.e. `entry_date + 1 day`).
        // Once `local_today` is at least `entry_date + 2 days`, `entry_date <= local_today - 2 days` locks.
        let lock_cutoff_date = local_today - Duration::days(2);

        let rows_affected = DiaryRepository::new(self.pool.clone())
            .lock_published_entries_before(now, lock_cutoff_date)
            .await?;

        Ok(rows_affected)
    }

    pub async fn admin_unlock(
        &self,
        admin_user_id: Uuid,
        entry_id: Uuid,
        reason: &str,
    ) -> Result<DiaryEntry, DiaryError> {
        let trimmed = reason.trim();
        if trimmed.is_empty() {
            return Err(DiaryError::UnlockReasonRequired);
        }

        let unlocked = DiaryRepository::new(self.pool.clone())
            .unlock_entry(entry_id)
            .await?
            .map(DiaryEntry::from)
            .ok_or(DiaryError::NotFound)?;

        let audit = AuditLogRepository::new(self.pool);
        audit
            .append(CreateAuditLog {
                actor_user_id: Some(admin_user_id),
                category: "admin".to_string(),
                action: "diary.unlocked".to_string(),
                entity_type: "diary_entries".to_string(),
                entity_id: Some(entry_id),
                ip_address: None,
                user_agent: None,
                metadata: json!({
                    "reason": trimmed,
                    "entry_date": unlocked.entry_date.to_string(),
                    "version": unlocked.version
                }),
            })
            .await
            .map_err(|e| match e {
                daylog_db::DbError::Sqlx(se) => DiaryError::Db(se),
            })?;

        Ok(unlocked)
    }
}
