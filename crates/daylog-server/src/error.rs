use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// Standard JSON error payload returned by all unified server endpoints.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
    pub request_id: String,
}

/// Standard JSON error envelope `{ "error": { "code", "message", "request_id" } }`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
pub struct ErrorEnvelope {
    pub error: ErrorBody,
}

/// Centralized application error with uniform HTTP status mapping and safe 500 messages.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{message}")]
    BadRequest {
        message: String,
        request_id: Option<String>,
    },
    #[error("{message}")]
    Unauthorized {
        message: String,
        request_id: Option<String>,
    },
    #[error("{message}")]
    Forbidden {
        message: String,
        request_id: Option<String>,
    },
    #[error("{message}")]
    NotFound {
        message: String,
        request_id: Option<String>,
    },
    #[error("{message}")]
    Conflict {
        message: String,
        request_id: Option<String>,
    },
    #[error("{message}")]
    UnprocessableEntity {
        message: String,
        request_id: Option<String>,
    },
    #[error("{message}")]
    Locked {
        message: String,
        request_id: Option<String>,
    },
    #[error("{message}")]
    TooManyRequests {
        message: String,
        request_id: Option<String>,
    },
    #[error("{message}")]
    ServiceUnavailable {
        message: String,
        request_id: Option<String>,
    },
    #[error("internal server error")]
    Internal {
        /// Private diagnostic detail (never serialized to HTTP responses).
        detail: String,
        request_id: Option<String>,
    },
}

impl AppError {
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::BadRequest {
            message: message.into(),
            request_id: None,
        }
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::Unauthorized {
            message: message.into(),
            request_id: None,
        }
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::Forbidden {
            message: message.into(),
            request_id: None,
        }
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound {
            message: message.into(),
            request_id: None,
        }
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::Conflict {
            message: message.into(),
            request_id: None,
        }
    }

    pub fn unprocessable_entity(message: impl Into<String>) -> Self {
        Self::UnprocessableEntity {
            message: message.into(),
            request_id: None,
        }
    }

    pub fn locked(message: impl Into<String>) -> Self {
        Self::Locked {
            message: message.into(),
            request_id: None,
        }
    }

    pub fn too_many_requests(message: impl Into<String>) -> Self {
        Self::TooManyRequests {
            message: message.into(),
            request_id: None,
        }
    }

    pub fn service_unavailable(message: impl Into<String>) -> Self {
        Self::ServiceUnavailable {
            message: message.into(),
            request_id: None,
        }
    }

    pub fn internal(detail: impl Into<String>) -> Self {
        Self::Internal {
            detail: detail.into(),
            request_id: None,
        }
    }

    pub fn with_request_id(mut self, req_id: impl Into<String>) -> Self {
        let id = Some(req_id.into());
        match &mut self {
            Self::BadRequest { request_id, .. }
            | Self::Unauthorized { request_id, .. }
            | Self::Forbidden { request_id, .. }
            | Self::NotFound { request_id, .. }
            | Self::Conflict { request_id, .. }
            | Self::UnprocessableEntity { request_id, .. }
            | Self::Locked { request_id, .. }
            | Self::TooManyRequests { request_id, .. }
            | Self::ServiceUnavailable { request_id, .. }
            | Self::Internal { request_id, .. } => {
                *request_id = id;
            }
        }
        self
    }

    pub fn status_code(&self) -> StatusCode {
        match self {
            Self::BadRequest { .. } => StatusCode::BAD_REQUEST,
            Self::Unauthorized { .. } => StatusCode::UNAUTHORIZED,
            Self::Forbidden { .. } => StatusCode::FORBIDDEN,
            Self::NotFound { .. } => StatusCode::NOT_FOUND,
            Self::Conflict { .. } => StatusCode::CONFLICT,
            Self::UnprocessableEntity { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Locked { .. } => StatusCode::LOCKED,
            Self::TooManyRequests { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::ServiceUnavailable { .. } => StatusCode::SERVICE_UNAVAILABLE,
            Self::Internal { .. } => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::BadRequest { .. } => "bad_request",
            Self::Unauthorized { .. } => "unauthorized",
            Self::Forbidden { .. } => "forbidden",
            Self::NotFound { .. } => "not_found",
            Self::Conflict { .. } => "conflict",
            Self::UnprocessableEntity { .. } => "unprocessable_entity",
            Self::Locked { .. } => "locked",
            Self::TooManyRequests { .. } => "too_many_requests",
            Self::ServiceUnavailable { .. } => "service_unavailable",
            Self::Internal { .. } => "internal_error",
        }
    }

    /// Converts this error to the public JSON envelope without leaking internal SQL/stack details.
    pub fn to_envelope(&self) -> ErrorEnvelope {
        let (message, request_id) = match self {
            Self::BadRequest {
                message,
                request_id,
            }
            | Self::Unauthorized {
                message,
                request_id,
            }
            | Self::Forbidden {
                message,
                request_id,
            }
            | Self::NotFound {
                message,
                request_id,
            }
            | Self::Conflict {
                message,
                request_id,
            }
            | Self::UnprocessableEntity {
                message,
                request_id,
            }
            | Self::Locked {
                message,
                request_id,
            }
            | Self::TooManyRequests {
                message,
                request_id,
            }
            | Self::ServiceUnavailable {
                message,
                request_id,
            } => (message.clone(), request_id.clone()),
            Self::Internal { request_id, .. } => {
                ("Internal server error".to_string(), request_id.clone())
            }
        };

        ErrorEnvelope {
            error: ErrorBody {
                code: self.code().to_string(),
                message,
                request_id: request_id.unwrap_or_else(|| Uuid::new_v4().to_string()),
            },
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status_code();
        let envelope = self.to_envelope();
        (status, Json(envelope)).into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        match err {
            sqlx::Error::RowNotFound => Self::not_found("resource not found"),
            other => Self::internal(format!("database error: {other}")),
        }
    }
}

impl From<crate::admin::AdminError> for AppError {
    fn from(err: crate::admin::AdminError) -> Self {
        match err {
            crate::admin::AdminError::Unauthorized => Self::unauthorized("unauthorized"),
            crate::admin::AdminError::Forbidden(m) => Self::forbidden(m),
            crate::admin::AdminError::InvalidInput(m) => Self::bad_request(m),
            crate::admin::AdminError::NotFound(m) => Self::not_found(m),
            crate::admin::AdminError::Database(e) => Self::from(e),
        }
    }
}

impl From<crate::auth::AuthError> for AppError {
    fn from(err: crate::auth::AuthError) -> Self {
        let msg = err.to_string();
        match err {
            crate::auth::AuthError::Db(e) => Self::from(e),
            crate::auth::AuthError::AccountInactive | crate::auth::AuthError::IdentityRevoked => {
                Self::forbidden(msg)
            }
            crate::auth::AuthError::LockedOut => Self::too_many_requests(msg),
            crate::auth::AuthError::Session(_) | crate::auth::AuthError::PasswordHash(_) => {
                Self::internal(msg)
            }
            _ => Self::unauthorized(msg),
        }
    }
}

impl From<crate::diary::DiaryError> for AppError {
    fn from(err: crate::diary::DiaryError) -> Self {
        let msg = err.to_string();
        match err {
            crate::diary::DiaryError::Db(e) => Self::from(e),
            crate::diary::DiaryError::Apalis(_) => Self::internal(msg),
            crate::diary::DiaryError::NotFound => Self::not_found(msg),
            crate::diary::DiaryError::DraftIsPrivate
            | crate::diary::DiaryError::CannotDeleteNonDraft => Self::forbidden(msg),
            crate::diary::DiaryError::AlreadyExists
            | crate::diary::DiaryError::VersionConflict { .. } => Self::conflict(msg),
            crate::diary::DiaryError::EntryLocked => Self::locked(msg),
            crate::diary::DiaryError::UnlockReasonRequired
            | crate::diary::DiaryError::InvalidTimezone(_) => Self::bad_request(msg),
        }
    }
}

impl From<crate::voice::VoiceApiError> for AppError {
    fn from(err: crate::voice::VoiceApiError) -> Self {
        let msg = err.to_string();
        match err {
            crate::voice::VoiceApiError::Unauthorized => Self::unauthorized(msg),
            crate::voice::VoiceApiError::InvalidRequest(_) => Self::bad_request(msg),
            crate::voice::VoiceApiError::QuotaExceeded(_) => Self::too_many_requests(msg),
            crate::voice::VoiceApiError::ProviderUnavailable => Self::service_unavailable(msg),
            crate::voice::VoiceApiError::Io(_) => Self::internal(msg),
        }
    }
}

impl From<crate::mcp_server::McpError> for AppError {
    fn from(err: crate::mcp_server::McpError) -> Self {
        let msg = err.to_string();
        match err {
            crate::mcp_server::McpError::Unauthorized => Self::unauthorized(msg),
            crate::mcp_server::McpError::Forbidden(_) => Self::forbidden(msg),
            crate::mcp_server::McpError::VersionConflict { .. } => Self::conflict(msg),
            crate::mcp_server::McpError::RateLimited => Self::too_many_requests(msg),
            crate::mcp_server::McpError::ConfirmationRequired
            | crate::mcp_server::McpError::InvalidInput(_) => Self::bad_request(msg),
        }
    }
}
