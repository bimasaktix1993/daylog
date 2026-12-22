//! Repository definitions for MCP OAuth 2.1 tokens and invocation audit logs.

use chrono::{DateTime, Utc};
use serde_json::Value as JsonValue;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct McpAuditLogRecord {
    pub id: Uuid,
    pub actor_user_id: Option<Uuid>,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub metadata: JsonValue,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct McpRepository {
    pool: PgPool,
}

impl McpRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub async fn insert_audit_log(
        &self,
        actor_user_id: Option<Uuid>,
        action: &str,
        entity_type: &str,
        entity_id: Option<Uuid>,
        metadata: JsonValue,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO audit_logs (actor_user_id, category, action, entity_type, entity_id, metadata)
            VALUES ($1, 'mcp', $2, $3, $4, $5)
            "#,
            actor_user_id,
            action,
            entity_type,
            entity_id,
            metadata,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_audit_logs(&self, limit: i64) -> Result<Vec<McpAuditLogRecord>, sqlx::Error> {
        sqlx::query_as!(
            McpAuditLogRecord,
            r#"
            SELECT id, actor_user_id, action, entity_type, entity_id, metadata, created_at as "created_at: DateTime<Utc>"
            FROM audit_logs
            WHERE category = 'mcp'
            ORDER BY created_at DESC
            LIMIT $1
            "#,
            limit,
        )
        .fetch_all(&self.pool)
        .await
    }
}

pub const SQL_INSERT_MCP_AUDIT_LOG: &str = r#"
INSERT INTO audit_logs (actor_user_id, category, action, entity_type, entity_id, metadata)
VALUES ($1, 'mcp', $2, $3, $4, $5)
"#;

pub const SQL_LIST_MCP_AUDIT_LOGS: &str = r#"
SELECT id, actor_user_id, action, entity_type, entity_id, metadata, created_at
FROM audit_logs
WHERE category = 'mcp'
ORDER BY created_at DESC
LIMIT $1
"#;
