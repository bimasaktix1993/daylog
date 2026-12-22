//! Repository queries and SQL definitions for the `search` domain.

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
pub struct SearchRepository {
    pool: PgPool,
}

impl SearchRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

pub const SQL_SEARCH_01: &str = "SELECT status FROM users WHERE id = $1";

pub const SQL_SEARCH_02: &str = r#"
            SELECT role_code, scope_type, scope_target_id
            FROM user_roles
            WHERE user_id = $1 AND is_active = TRUE AND revoked_at IS NULL
            "#;

pub const SQL_SEARCH_03: &str = r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#;

pub const SQL_SEARCH_04: &str =
    "SELECT employee_id, manager_id, effective_from, effective_to FROM reporting_relationships";

pub const SQL_SEARCH_05: &str = r#"
            SELECT COUNT(DISTINCT de.id)::BIGINT
            FROM diary_entries de
            INNER JOIN users u ON u.id = de.user_id
            WHERE (de.status IN ('published', 'locked') OR de.user_id = $1)
              AND (
                  $2 = TRUE
                  OR de.user_id = $1
                  OR de.user_id = ANY($3)
                  OR u.primary_branch_id = ANY($4)
                  OR u.primary_dept_id = ANY($5)
                  OR EXISTS (
                      SELECT 1 FROM team_memberships tm
                      WHERE tm.user_id = de.user_id AND tm.team_id = ANY($6)
                  )
              )
              AND ($7::UUID IS NULL OR de.user_id = $7)
              AND ($8::DATE IS NULL OR de.entry_date >= $8)
              AND ($9::DATE IS NULL OR de.entry_date <= $9)
              AND ($10::UUID IS NULL OR u.primary_branch_id = $10)
              AND ($11::UUID IS NULL OR u.primary_dept_id = $11)
              AND (
                  $12::UUID IS NULL OR EXISTS (
                      SELECT 1 FROM team_memberships tm
                      WHERE tm.user_id = de.user_id AND tm.team_id = $12
                  )
              )
              AND (
                  $13::TEXT IS NULL OR EXISTS (
                      SELECT 1 FROM tags tg
                      WHERE tg.diary_entry_id = de.id AND tg.tag_name = $13
                  )
              )
              AND (
                  $14::TEXT IS NULL OR EXISTS (
                      SELECT 1 FROM activity_items ai
                      INNER JOIN integration_sources s ON s.id = ai.integration_source_id
                      WHERE ai.user_id = de.user_id
                        AND ai.activity_date = de.entry_date
                        AND ai.is_deleted = FALSE
                        AND s.slug = $14
                  )
              )
              AND (
                  $15::TEXT IS NULL
                  OR to_tsvector('simple', COALESCE(de.content_html, '')) @@ plainto_tsquery('simple', $15)
                  OR EXISTS (
                      SELECT 1 FROM comments c
                      WHERE c.diary_entry_id = de.id
                        AND to_tsvector('simple', COALESCE(c.body, '')) @@ plainto_tsquery('simple', $15)
                  )
                  OR EXISTS (
                      SELECT 1 FROM activity_items ai
                      WHERE ai.user_id = de.user_id
                        AND ai.activity_date = de.entry_date
                        AND ai.is_deleted = FALSE
                        AND to_tsvector('simple', COALESCE(ai.title, '') || ' ' || COALESCE(ai.description, ''))
                            @@ plainto_tsquery('simple', $15)
                  )
              )
            "#;

pub const SQL_SEARCH_06: &str = r#"
            SELECT
                de.id,
                de.user_id,
                de.entry_date,
                CASE
                    WHEN $15::TEXT IS NOT NULL THEN
                        ts_headline('simple', COALESCE(de.content_html, ''), plainto_tsquery('simple', $15))
                    ELSE LEFT(COALESCE(de.content_html, ''), 180)
                END AS snippet
            FROM diary_entries de
            INNER JOIN users u ON u.id = de.user_id
            WHERE (de.status IN ('published', 'locked') OR de.user_id = $1)
              AND (
                  $2 = TRUE
                  OR de.user_id = $1
                  OR de.user_id = ANY($3)
                  OR u.primary_branch_id = ANY($4)
                  OR u.primary_dept_id = ANY($5)
                  OR EXISTS (
                      SELECT 1 FROM team_memberships tm
                      WHERE tm.user_id = de.user_id AND tm.team_id = ANY($6)
                  )
              )
              AND ($7::UUID IS NULL OR de.user_id = $7)
              AND ($8::DATE IS NULL OR de.entry_date >= $8)
              AND ($9::DATE IS NULL OR de.entry_date <= $9)
              AND ($10::UUID IS NULL OR u.primary_branch_id = $10)
              AND ($11::UUID IS NULL OR u.primary_dept_id = $11)
              AND (
                  $12::UUID IS NULL OR EXISTS (
                      SELECT 1 FROM team_memberships tm
                      WHERE tm.user_id = de.user_id AND tm.team_id = $12
                  )
              )
              AND (
                  $13::TEXT IS NULL OR EXISTS (
                      SELECT 1 FROM tags tg
                      WHERE tg.diary_entry_id = de.id AND tg.tag_name = $13
                  )
              )
              AND (
                  $14::TEXT IS NULL OR EXISTS (
                      SELECT 1 FROM activity_items ai
                      INNER JOIN integration_sources s ON s.id = ai.integration_source_id
                      WHERE ai.user_id = de.user_id
                        AND ai.activity_date = de.entry_date
                        AND ai.is_deleted = FALSE
                        AND s.slug = $14
                  )
              )
              AND (
                  $15::TEXT IS NULL
                  OR to_tsvector('simple', COALESCE(de.content_html, '')) @@ plainto_tsquery('simple', $15)
                  OR EXISTS (
                      SELECT 1 FROM comments c
                      WHERE c.diary_entry_id = de.id
                        AND to_tsvector('simple', COALESCE(c.body, '')) @@ plainto_tsquery('simple', $15)
                  )
                  OR EXISTS (
                      SELECT 1 FROM activity_items ai
                      WHERE ai.user_id = de.user_id
                        AND ai.activity_date = de.entry_date
                        AND ai.is_deleted = FALSE
                        AND to_tsvector('simple', COALESCE(ai.title, '') || ' ' || COALESCE(ai.description, ''))
                            @@ plainto_tsquery('simple', $15)
                  )
              )
            ORDER BY de.entry_date DESC, de.updated_at DESC
            LIMIT $16 OFFSET $17
            "#;

pub const SQL_SEARCH_07: &str =
    "SELECT primary_branch_id, primary_dept_id FROM users WHERE id = $1";

pub const SQL_SEARCH_08: &str = r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#;

pub const SQL_SEARCH_09: &str = r#"
            SELECT id, entry_date, status
            FROM diary_entries
            WHERE user_id = $1 AND entry_date >= $2 AND entry_date <= $3
            "#;

pub const SQL_SEARCH_10: &str = r#"
            SELECT leave_date, leave_type
            FROM leave_records
            WHERE user_id = $1 AND leave_date >= $2 AND leave_date <= $3 AND status = 'approved'
            "#;

pub const SQL_SEARCH_11: &str = r#"
            SELECT calendar_date
            FROM work_calendars
            WHERE is_holiday = TRUE AND calendar_date >= $1 AND calendar_date <= $2
            "#;

pub const SQL_SEARCH_12: &str = r#"
            SELECT activity_date, COUNT(*)::BIGINT AS cnt
            FROM activity_items
            WHERE user_id = $1
              AND is_deleted = FALSE
              AND activity_date >= $2 AND activity_date <= $3
            GROUP BY activity_date
            "#;

pub const SQL_SEMANTIC_SEARCH_01: &str = r#"
            INSERT INTO diary_embedding_chunks (
                id, diary_entry_id, owner_id, entry_date, chunk_text, model_name, embedding_vector
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#;

pub const SQL_SEMANTIC_SEARCH_02: &str = r#"
            SELECT diary_entry_id, owner_id, entry_date, chunk_text, embedding_vector
            FROM diary_embedding_chunks
            WHERE owner_id = ANY($1)
              AND embedding_vector IS NOT NULL
            ORDER BY entry_date DESC
            LIMIT 500
            "#;
