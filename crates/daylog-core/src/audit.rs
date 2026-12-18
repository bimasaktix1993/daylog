use std::sync::Mutex;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as JsonValue};
use thiserror::Error;
use uuid::Uuid;

pub const REDACTED_VALUE: &str = "[REDACTED]";

const SENSITIVE_KEY_FRAGMENTS: &[&str] = &[
    "password",
    "passwd",
    "pwd",
    "token",
    "secret",
    "api_key",
    "apikey",
    "authorization",
    "cookie",
    "private_key",
    "otp",
    "totp",
    "mfa_code",
    "credit_card",
    "card_number",
    "cvv",
    "ssn",
    "ktp",
    "npwp",
];

const INLINE_SECRET_MARKERS: &[&str] = &[
    "bearer ",
    "ghp_",
    "gho_",
    "github_pat_",
    "sk-",
    "whsec_",
    "password=",
    "token=",
    "secret=",
    "api_key=",
];

/// Audit log categories aligned 1-to-1 with `audit_logs.category` CHECK constraint in `daylog-db`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditCategory {
    Security,
    Admin,
    Diary,
    Integration,
    Ai,
    Mcp,
}

impl AuditCategory {
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Security => "security",
            Self::Admin => "admin",
            Self::Diary => "diary",
            Self::Integration => "integration",
            Self::Ai => "ai",
            Self::Mcp => "mcp",
        }
    }

    pub fn from_db_str(value: &str) -> Option<Self> {
        match value {
            "security" => Some(Self::Security),
            "admin" => Some(Self::Admin),
            "diary" => Some(Self::Diary),
            "integration" => Some(Self::Integration),
            "ai" => Some(Self::Ai),
            "mcp" => Some(Self::Mcp),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AuditEventInput {
    pub actor_user_id: Option<Uuid>,
    pub category: AuditCategory,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub metadata: JsonValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SanitizedAuditEvent {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub actor_user_id: Option<Uuid>,
    pub category: AuditCategory,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub metadata: JsonValue,
}

#[derive(Debug, Error)]
pub enum AuditError {
    #[error("audit sink failure: {0}")]
    Sink(String),
}

/// Append-only audit log sink (no update or delete operations).
pub trait AuditLogSink: Send + Sync {
    fn append(&self, event: SanitizedAuditEvent) -> Result<(), AuditError>;
}

#[derive(Default)]
pub struct InMemoryAuditSink {
    events: Mutex<Vec<SanitizedAuditEvent>>,
}

impl InMemoryAuditSink {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn events(&self) -> Vec<SanitizedAuditEvent> {
        self.events
            .lock()
            .expect("in-memory audit sink mutex poisoned")
            .clone()
    }
}

impl AuditLogSink for InMemoryAuditSink {
    fn append(&self, event: SanitizedAuditEvent) -> Result<(), AuditError> {
        let mut guard = self
            .events
            .lock()
            .map_err(|_| AuditError::Sink("mutex poisoned".to_string()))?;
        guard.push(event);
        Ok(())
    }
}

pub struct AuditLogWriter<S: AuditLogSink> {
    sink: S,
}

impl<S: AuditLogSink> AuditLogWriter<S> {
    pub fn new(sink: S) -> Self {
        Self { sink }
    }

    pub fn sink(&self) -> &S {
        &self.sink
    }

    pub fn record(&self, input: AuditEventInput) -> Result<SanitizedAuditEvent, AuditError> {
        let sanitized = SanitizedAuditEvent {
            id: Uuid::new_v4(),
            created_at: Utc::now(),
            actor_user_id: input.actor_user_id,
            category: input.category,
            action: input.action,
            entity_type: input.entity_type,
            entity_id: input.entity_id,
            ip_address: input.ip_address,
            user_agent: input.user_agent.map(|ua| sanitize_string(&ua)),
            metadata: sanitize_metadata(&input.metadata),
        };
        self.sink.append(sanitized.clone())?;
        Ok(sanitized)
    }
}

fn is_sensitive_key(key: &str) -> bool {
    let normalized = key.to_ascii_lowercase().replace('-', "_");
    SENSITIVE_KEY_FRAGMENTS
        .iter()
        .any(|fragment| normalized.contains(fragment))
}

fn sanitize_string(value: &str) -> String {
    let lower = value.to_ascii_lowercase();
    if INLINE_SECRET_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
    {
        REDACTED_VALUE.to_string()
    } else {
        value.to_string()
    }
}

pub fn sanitize_metadata(value: &JsonValue) -> JsonValue {
    match value {
        JsonValue::Object(map) => {
            let mut sanitized = Map::with_capacity(map.len());
            for (k, v) in map {
                if is_sensitive_key(k) {
                    sanitized.insert(k.clone(), JsonValue::String(REDACTED_VALUE.to_string()));
                } else {
                    sanitized.insert(k.clone(), sanitize_metadata(v));
                }
            }
            JsonValue::Object(sanitized)
        }
        JsonValue::Array(items) => JsonValue::Array(items.iter().map(sanitize_metadata).collect()),
        JsonValue::String(s) => JsonValue::String(sanitize_string(s)),
        other => other.clone(),
    }
}
