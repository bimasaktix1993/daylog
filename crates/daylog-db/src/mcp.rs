//! Repository definitions for MCP OAuth 2.1 tokens and invocation audit logs.

use sqlx::PgPool;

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
