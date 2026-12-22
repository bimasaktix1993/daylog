//! Repository queries and SQL definitions for the `diary` domain.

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
pub struct DiaryRepository {
    pool: PgPool,
}

impl DiaryRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

pub const SQL_DIARY_01: &str = r#"
            SELECT
                id,
                user_id,
                entry_date,
                content_html,
                content_json,
                status,
                version,
                published_at,
                locked_at,
                created_at,
                updated_at
            FROM diary_entries
            WHERE id = $1
            "#;

pub const SQL_DIARY_02: &str = r#"
            INSERT INTO diary_entry_versions (
                diary_entry_id,
                version_number,
                content_snapshot,
                content_json_snapshot,
                edited_by,
                edit_reason
            )
            VALUES ($1, $2, $3, $4, $5, $6)
            "#;

pub const SQL_DIARY_03: &str = r#"
            INSERT INTO diary_entries (
                user_id,
                entry_date,
                content_html,
                content_json,
                status,
                version
            )
            VALUES ($1, $2, $3, $4, 'draft', 1)
            RETURNING
                id,
                user_id,
                entry_date,
                content_html,
                content_json,
                status,
                version,
                published_at,
                locked_at,
                created_at,
                updated_at
            "#;

pub const SQL_DIARY_04: &str = r#"
            UPDATE diary_entries
            SET content_html = $1,
                content_json = $2,
                version = version + 1
            WHERE id = $3
              AND user_id = $4
              AND version = $5
              AND status <> 'locked'
            RETURNING
                id,
                user_id,
                entry_date,
                content_html,
                content_json,
                status,
                version,
                published_at,
                locked_at,
                created_at,
                updated_at
            "#;

pub const SQL_DIARY_05: &str = r#"
            UPDATE diary_entries
            SET status = 'published',
                published_at = COALESCE(published_at, NOW()),
                version = version + 1
            WHERE id = $1
              AND user_id = $2
              AND version = $3
              AND status <> 'locked'
            RETURNING
                id,
                user_id,
                entry_date,
                content_html,
                content_json,
                status,
                version,
                published_at,
                locked_at,
                created_at,
                updated_at
            "#;

pub const SQL_DIARY_06: &str =
    "DELETE FROM diary_entries WHERE id = $1 AND user_id = $2 AND status = 'draft'";

pub const SQL_DIARY_07: &str = r#"
            SELECT
                id,
                diary_entry_id,
                version_number,
                content_snapshot,
                content_json_snapshot,
                edited_by,
                edit_reason,
                created_at,
                updated_at
            FROM diary_entry_versions
            WHERE diary_entry_id = $1
            ORDER BY version_number ASC
            "#;

pub const SQL_DIARY_08: &str = r#"
            UPDATE diary_entries
            SET status = 'locked',
                locked_at = $1,
                version = version + 1
            WHERE status = 'published'
              AND entry_date <= $2
            "#;

pub const SQL_DIARY_09: &str = r#"
            UPDATE diary_entries
            SET status = 'published',
                locked_at = NULL,
                version = version + 1
            WHERE id = $1 AND status = 'locked'
            RETURNING
                id,
                user_id,
                entry_date,
                content_html,
                content_json,
                status,
                version,
                published_at,
                locked_at,
                created_at,
                updated_at
            "#;
