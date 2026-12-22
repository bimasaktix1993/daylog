//! Repository definitions for immutable `audit_logs` records.

use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct AuditRepository {
    pool: PgPool,
}

impl AuditRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub async fn append(
        &self,
        actor_user_id: Option<Uuid>,
        category: &str,
        action: &str,
        entity_type: &str,
        entity_id: Option<Uuid>,
        metadata: serde_json::Value,
    ) -> Result<Uuid, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            INSERT INTO audit_logs (actor_user_id, category, action, entity_type, entity_id, metadata)
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING id
            "#,
            actor_user_id,
            category,
            action,
            entity_type,
            entity_id,
            metadata,
        )
        .fetch_one(&self.pool)
        .await
    }
}

pub const SQL_INSERT_AUDIT_LOG: &str = r#"
INSERT INTO audit_logs (actor_user_id, category, action, entity_type, entity_id, metadata)
VALUES ($1, $2, $3, $4, $5, $6)
RETURNING id
"#;
