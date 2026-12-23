use std::collections::HashSet;

use daylog_core::rbac::AccessDenied;
use hmac::Hmac;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use sha2::Sha256;
use thiserror::Error;
use uuid::Uuid;

pub use daylog_db::collaboration::{
    Attachment, DiaryComment, DiaryReaction, DiaryTag, DiaryTemplate, MentionNotificationEvent,
};

pub(super) type HmacSha256 = Hmac<Sha256>;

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedAttachmentUrl {
    pub attachment_id: Uuid,
    pub url: String,
    pub expires_at: i64,
    pub signature: String,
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

pub(super) fn sanitize_file_name(file_name: &str) -> String {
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
