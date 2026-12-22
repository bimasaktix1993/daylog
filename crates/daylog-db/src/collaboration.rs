//! Repository queries and SQL definitions for the `collaboration` domain.

use sqlx::PgPool;

use sqlx::{
    postgres::PgArguments,
    query::{Query, QueryAs, QueryScalar},
    FromRow, Postgres,
};

#[inline]
pub fn query<'q>(sql: &'q str) -> Query<'q, Postgres, PgArguments> {
    sqlx::query(sql)
}

#[inline]
pub fn query_as<'q, DB, O>(sql: &'q str) -> QueryAs<'q, DB, O, DB::Arguments<'q>>
where
    DB: sqlx::Database,
    O: for<'r> FromRow<'r, DB::Row>,
{
    sqlx::query_as(sql)
}

#[inline]
pub fn query_scalar<'q, DB, O>(sql: &'q str) -> QueryScalar<'q, DB, O, DB::Arguments<'q>>
where
    DB: sqlx::Database,
    (O,): for<'r> FromRow<'r, DB::Row>,
{
    sqlx::query_scalar(sql)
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
}

pub const SQL_COLLABORATION_01: &str = "SELECT status FROM users WHERE id = $1";

pub const SQL_COLLABORATION_02: &str = r#"
            SELECT role_code, scope_type, scope_target_id
            FROM user_roles
            WHERE user_id = $1
              AND is_active = TRUE
              AND revoked_at IS NULL
            "#;

pub const SQL_COLLABORATION_03: &str = r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#;

pub const SQL_COLLABORATION_04: &str = r#"
            SELECT employee_id, manager_id, effective_from, effective_to
            FROM reporting_relationships
            "#;

pub const SQL_COLLABORATION_05: &str = r#"
            SELECT de.user_id, de.status, u.primary_branch_id, u.primary_dept_id
            FROM diary_entries de
            INNER JOIN users u ON u.id = de.user_id
            WHERE de.id = $1
            "#;

pub const SQL_COLLABORATION_06: &str = r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#;

pub const SQL_COLLABORATION_07: &str = r#"
                UPDATE diary_templates
                SET is_default = FALSE
                WHERE org_unit_id = $1 AND is_default = TRUE AND is_active = TRUE
                "#;

pub const SQL_COLLABORATION_08: &str = r#"
            INSERT INTO diary_templates (org_unit_id, name, schema_json, is_default, created_by)
            VALUES ($1, $2, $3, $4, $5)
            RETURNING id, org_unit_id, name, schema_json, is_default, is_active, created_by, created_at, updated_at
            "#;

pub const SQL_COLLABORATION_09: &str = r#"
            SELECT id, org_unit_id, name, schema_json, is_default, is_active, created_by, created_at, updated_at
            FROM diary_templates
            WHERE org_unit_id = $1 AND is_active = TRUE
            ORDER BY is_default DESC, created_at DESC
            "#;

pub const SQL_COLLABORATION_10: &str = r#"
            SELECT id, org_unit_id, name, schema_json, is_default, is_active, created_by, created_at, updated_at
            FROM diary_templates
            WHERE id = $1 AND is_active = TRUE
            "#;

pub const SQL_COLLABORATION_11: &str = r#"
                UPDATE diary_templates
                SET is_default = FALSE
                WHERE org_unit_id = $1 AND id <> $2 AND is_default = TRUE AND is_active = TRUE
                "#;

pub const SQL_COLLABORATION_12: &str = r#"
            UPDATE diary_templates
            SET name = $2, schema_json = $3, is_default = $4
            WHERE id = $1
            RETURNING id, org_unit_id, name, schema_json, is_default, is_active, created_by, created_at, updated_at
            "#;

pub const SQL_COLLABORATION_13: &str = r#"
            UPDATE diary_templates
            SET is_active = FALSE, is_default = FALSE
            WHERE id = $1 AND is_active = TRUE
            "#;

pub const SQL_COLLABORATION_14: &str = "SELECT primary_dept_id FROM users WHERE id = $1";

pub const SQL_COLLABORATION_15: &str = r#"
            SELECT id, org_unit_id, name, schema_json, is_default, is_active, created_by, created_at, updated_at
            FROM diary_templates
            WHERE org_unit_id = $1 AND is_active = TRUE
            ORDER BY is_default DESC, created_at DESC
            LIMIT 1
            "#;

pub const SQL_COLLABORATION_16: &str =
    "SELECT COALESCE(SUM(size_bytes), 0)::BIGINT FROM attachments WHERE diary_entry_id = $1";

pub const SQL_COLLABORATION_17: &str = r#"
            INSERT INTO attachments (id, diary_entry_id, uploaded_by, file_name, file_key, mime_type, size_bytes)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id, diary_entry_id, uploaded_by, file_name, file_key, mime_type, size_bytes, created_at
            "#;

pub const SQL_COLLABORATION_18: &str = r#"
            SELECT id, diary_entry_id, uploaded_by, file_name, file_key, mime_type, size_bytes, created_at
            FROM attachments
            WHERE id = $1
            "#;

pub const SQL_COLLABORATION_19: &str = r#"
            SELECT id, diary_entry_id, uploaded_by, file_name, file_key, mime_type, size_bytes, created_at
            FROM attachments
            WHERE id = $1
            "#;

pub const SQL_COLLABORATION_20: &str = r#"
            INSERT INTO tags (diary_entry_id, author_id, tag_name)
            VALUES ($1, $2, $3)
            ON CONFLICT (diary_entry_id, tag_name) DO UPDATE SET tag_name = EXCLUDED.tag_name
            RETURNING id, diary_entry_id, author_id, tag_name, created_at
            "#;

pub const SQL_COLLABORATION_21: &str =
    "DELETE FROM tags WHERE diary_entry_id = $1 AND tag_name = $2";

pub const SQL_COLLABORATION_22: &str = r#"
            SELECT id, diary_entry_id, author_id, tag_name, created_at
            FROM tags
            WHERE diary_entry_id = $1
            ORDER BY tag_name ASC
            "#;

pub const SQL_COLLABORATION_23: &str = r#"
            INSERT INTO comments (diary_entry_id, author_id, body)
            VALUES ($1, $2, $3)
            RETURNING id, diary_entry_id, author_id, body, created_at, updated_at
            "#;

pub const SQL_COLLABORATION_24: &str = r#"
                SELECT id
                FROM users
                WHERE status = 'active'
                  AND (
                      LOWER(nik) = $1
                      OR LOWER(email) = $1
                      OR LOWER(SPLIT_PART(email, '@', 1)) = $1
                  )
                LIMIT 1
                "#;

pub const SQL_COLLABORATION_25: &str = r#"
                    INSERT INTO mention_notification_events
                        (diary_entry_id, comment_id, actor_id, mentioned_user_id, status)
                    VALUES ($1, $2, $3, $4, 'pending')
                    "#;

pub const SQL_COLLABORATION_26: &str = r#"
            SELECT id, diary_entry_id, author_id, body, created_at, updated_at
            FROM comments
            WHERE diary_entry_id = $1
            ORDER BY created_at ASC
            "#;

pub const SQL_COLLABORATION_27: &str = r#"
            INSERT INTO reactions (diary_entry_id, author_id, emoji)
            VALUES ($1, $2, $3)
            ON CONFLICT (diary_entry_id, author_id, emoji) DO UPDATE SET emoji = EXCLUDED.emoji
            RETURNING id, diary_entry_id, author_id, emoji, created_at
            "#;

pub const SQL_COLLABORATION_28: &str =
    "DELETE FROM reactions WHERE diary_entry_id = $1 AND author_id = $2 AND emoji = $3";

pub const SQL_COLLABORATION_29: &str = r#"
            SELECT id, diary_entry_id, author_id, emoji, created_at
            FROM reactions
            WHERE diary_entry_id = $1
            ORDER BY created_at ASC
            "#;

pub const SQL_COLLABORATION_30: &str = r#"
            SELECT id, diary_entry_id, comment_id, actor_id, mentioned_user_id, status, created_at
            FROM mention_notification_events
            WHERE diary_entry_id = $1
            ORDER BY created_at ASC
            "#;
