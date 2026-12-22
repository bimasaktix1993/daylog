//! Repository queries and SQL definitions for the `diary` domain.

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value as JsonValue;
use sqlx::PgPool;
use uuid::Uuid;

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
pub struct DiaryEntryRecord {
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

#[derive(Debug, Clone)]
pub struct DiaryEntryVersionRecord {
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

    pub async fn get_by_id(&self, entry_id: Uuid) -> Result<Option<DiaryEntryRecord>, sqlx::Error> {
        sqlx::query_as!(
            DiaryEntryRecord,
            r#"
            SELECT
                id,
                user_id,
                entry_date as "entry_date: NaiveDate",
                content_html,
                content_json,
                status,
                version,
                published_at as "published_at?: DateTime<Utc>",
                locked_at as "locked_at?: DateTime<Utc>",
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            FROM diary_entries
            WHERE id = $1
            "#,
            entry_id,
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn insert_version(
        &self,
        diary_entry_id: Uuid,
        version_number: i32,
        content_snapshot: &str,
        content_json_snapshot: &JsonValue,
        edited_by: Uuid,
        edit_reason: Option<&str>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO diary_entry_versions (
                diary_entry_id,
                version_number,
                content_snapshot,
                content_json_snapshot,
                edited_by,
                edit_reason
            )
            VALUES ($1, $2, $3, $4, $5, $6)
            "#,
            diary_entry_id,
            version_number,
            content_snapshot,
            content_json_snapshot,
            edited_by,
            edit_reason,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn create_draft(
        &self,
        user_id: Uuid,
        entry_date: NaiveDate,
        content_html: &str,
        content_json: JsonValue,
    ) -> Result<DiaryEntryRecord, sqlx::Error> {
        sqlx::query_as!(
            DiaryEntryRecord,
            r#"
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
                entry_date as "entry_date: NaiveDate",
                content_html,
                content_json,
                status,
                version,
                published_at as "published_at?: DateTime<Utc>",
                locked_at as "locked_at?: DateTime<Utc>",
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            "#,
            user_id,
            entry_date as _,
            content_html,
            content_json,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn update_entry_content(
        &self,
        content_html: &str,
        content_json: JsonValue,
        entry_id: Uuid,
        user_id: Uuid,
        expected_version: i32,
    ) -> Result<Option<DiaryEntryRecord>, sqlx::Error> {
        sqlx::query_as!(
            DiaryEntryRecord,
            r#"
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
                entry_date as "entry_date: NaiveDate",
                content_html,
                content_json,
                status,
                version,
                published_at as "published_at?: DateTime<Utc>",
                locked_at as "locked_at?: DateTime<Utc>",
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            "#,
            content_html,
            content_json,
            entry_id,
            user_id,
            expected_version,
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn publish_entry(
        &self,
        entry_id: Uuid,
        user_id: Uuid,
        expected_version: i32,
    ) -> Result<Option<DiaryEntryRecord>, sqlx::Error> {
        sqlx::query_as!(
            DiaryEntryRecord,
            r#"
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
                entry_date as "entry_date: NaiveDate",
                content_html,
                content_json,
                status,
                version,
                published_at as "published_at?: DateTime<Utc>",
                locked_at as "locked_at?: DateTime<Utc>",
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            "#,
            entry_id,
            user_id,
            expected_version,
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn delete_draft(&self, entry_id: Uuid, user_id: Uuid) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            "DELETE FROM diary_entries WHERE id = $1 AND user_id = $2 AND status = 'draft'",
            entry_id,
            user_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn list_versions(
        &self,
        entry_id: Uuid,
    ) -> Result<Vec<DiaryEntryVersionRecord>, sqlx::Error> {
        sqlx::query_as!(
            DiaryEntryVersionRecord,
            r#"
            SELECT
                id,
                diary_entry_id,
                version_number,
                content_snapshot,
                content_json_snapshot,
                edited_by,
                edit_reason,
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            FROM diary_entry_versions
            WHERE diary_entry_id = $1
            ORDER BY version_number ASC
            "#,
            entry_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn lock_published_entries_before(
        &self,
        locked_at: DateTime<Utc>,
        cutoff_date: NaiveDate,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE diary_entries
            SET status = 'locked',
                locked_at = $1,
                version = version + 1
            WHERE status = 'published'
              AND entry_date <= $2
            "#,
            locked_at as _,
            cutoff_date as _,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn unlock_entry(
        &self,
        entry_id: Uuid,
    ) -> Result<Option<DiaryEntryRecord>, sqlx::Error> {
        sqlx::query_as!(
            DiaryEntryRecord,
            r#"
            UPDATE diary_entries
            SET status = 'published',
                locked_at = NULL,
                version = version + 1
            WHERE id = $1 AND status = 'locked'
            RETURNING
                id,
                user_id,
                entry_date as "entry_date: NaiveDate",
                content_html,
                content_json,
                status,
                version,
                published_at as "published_at?: DateTime<Utc>",
                locked_at as "locked_at?: DateTime<Utc>",
                created_at as "created_at: DateTime<Utc>",
                updated_at as "updated_at: DateTime<Utc>"
            "#,
            entry_id,
        )
        .fetch_optional(&self.pool)
        .await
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
