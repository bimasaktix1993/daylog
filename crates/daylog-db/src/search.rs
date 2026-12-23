//! Repository queries for the `search` domain.
//!
//! Every static query here is checked against the schema at compile time
//! through the `sqlx::query*!` macros (offline cache in `.sqlx/`).
//!
//! The full-text search keeps its optional filters in SQL (`$n IS NULL OR ...`),
//! so it stays a single static statement checked at compile time.

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ReportingEdgeRow {
    pub employee_id: Uuid,
    pub manager_id: Uuid,
    pub effective_from: DateTime<Utc>,
    pub effective_to: Option<DateTime<Utc>>,
}

/// RBAC scope plus optional user filters for full-text diary search (FR-SRCH-001).
///
/// The RBAC part (`self_user_id` .. `team_ids`) is applied in SQL before
/// counting, pagination and snippet generation.
#[derive(Debug, Clone)]
pub struct SearchFilter<'a> {
    pub self_user_id: Uuid,
    pub allow_global: bool,
    pub subordinate_ids: &'a [Uuid],
    pub branch_ids: &'a [Uuid],
    pub dept_ids: &'a [Uuid],
    pub team_ids: &'a [Uuid],
    pub employee_id: Option<Uuid>,
    pub date_from: Option<NaiveDate>,
    pub date_to: Option<NaiveDate>,
    pub branch_id: Option<Uuid>,
    pub dept_id: Option<Uuid>,
    pub team_id: Option<Uuid>,
    pub tag: Option<&'a str>,
    pub source_slug: Option<&'a str>,
    pub keyword: Option<&'a str>,
}

#[derive(Debug, Clone)]
pub struct SearchHitRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub entry_date: NaiveDate,
    pub snippet: String,
}

#[derive(Debug, Clone)]
pub struct DiaryDayRow {
    pub id: Uuid,
    pub entry_date: NaiveDate,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct LeaveDayRow {
    pub leave_date: NaiveDate,
    pub leave_type: String,
}

#[derive(Debug, Clone)]
pub struct ActivityDayCountRow {
    pub activity_date: NaiveDate,
    pub cnt: i64,
}

#[derive(Debug, Clone)]
pub struct NewEmbeddingChunk<'a> {
    pub id: Uuid,
    pub diary_entry_id: Uuid,
    pub owner_id: Uuid,
    pub entry_date: NaiveDate,
    pub chunk_text: &'a str,
    pub model_name: &'a str,
    pub embedding: &'a [f64],
}

#[derive(Debug, Clone)]
pub struct EmbeddingChunkRow {
    pub diary_entry_id: Uuid,
    pub owner_id: Uuid,
    pub entry_date: NaiveDate,
    pub chunk_text: String,
    pub embedding_vector: Vec<f64>,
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

    // ---------------------------------------------------------------------
    // RBAC inputs
    // ---------------------------------------------------------------------

    pub async fn user_status(&self, user_id: Uuid) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar!("SELECT status FROM users WHERE id = $1", user_id)
            .fetch_optional(&self.pool)
            .await
    }

    pub async fn active_roles(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<(String, String, Option<Uuid>)>, sqlx::Error> {
        let rows = sqlx::query!(
            r#"
            SELECT role_code, scope_type, scope_target_id
            FROM user_roles
            WHERE user_id = $1 AND is_active = TRUE AND revoked_at IS NULL
            "#,
            user_id,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.role_code, r.scope_type, r.scope_target_id))
            .collect())
    }

    pub async fn active_team_ids(&self, user_id: Uuid) -> Result<Vec<Uuid>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#,
            user_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn reporting_edges(&self) -> Result<Vec<ReportingEdgeRow>, sqlx::Error> {
        sqlx::query_as!(
            ReportingEdgeRow,
            r#"
            SELECT
                employee_id,
                manager_id,
                effective_from AS "effective_from: DateTime<Utc>",
                effective_to AS "effective_to: DateTime<Utc>"
            FROM reporting_relationships
            "#,
        )
        .fetch_all(&self.pool)
        .await
    }

    /// `(primary_branch_id, primary_dept_id)` of a user, `None` when the user is missing.
    pub async fn user_org_units(
        &self,
        user_id: Uuid,
    ) -> Result<Option<(Option<Uuid>, Option<Uuid>)>, sqlx::Error> {
        let row = sqlx::query!(
            "SELECT primary_branch_id, primary_dept_id FROM users WHERE id = $1",
            user_id,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| (r.primary_branch_id, r.primary_dept_id)))
    }

    // ---------------------------------------------------------------------
    // Full-text search (FR-SRCH-001)
    // ---------------------------------------------------------------------

    /// Number of diary entries visible to the RBAC scope that match the filters.
    pub async fn count_entries(&self, filter: &SearchFilter<'_>) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT COUNT(DISTINCT de.id)::BIGINT AS "count!"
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
            "#,
            filter.self_user_id,
            filter.allow_global,
            filter.subordinate_ids,
            filter.branch_ids,
            filter.dept_ids,
            filter.team_ids,
            filter.employee_id,
            filter.date_from as _,
            filter.date_to as _,
            filter.branch_id,
            filter.dept_id,
            filter.team_id,
            filter.tag,
            filter.source_slug,
            filter.keyword,
        )
        .fetch_one(&self.pool)
        .await
    }

    /// One page of matching diary entries, newest first, with a snippet
    /// (`ts_headline` when a keyword is given).
    pub async fn search_entries(
        &self,
        filter: &SearchFilter<'_>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<SearchHitRow>, sqlx::Error> {
        sqlx::query_as!(
            SearchHitRow,
            r#"
            SELECT
                de.id,
                de.user_id,
                de.entry_date AS "entry_date: NaiveDate",
                CASE
                    WHEN $15::TEXT IS NOT NULL THEN
                        ts_headline('simple', COALESCE(de.content_html, ''), plainto_tsquery('simple', $15))
                    ELSE LEFT(COALESCE(de.content_html, ''), 180)
                END AS "snippet!"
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
            "#,
            filter.self_user_id,
            filter.allow_global,
            filter.subordinate_ids,
            filter.branch_ids,
            filter.dept_ids,
            filter.team_ids,
            filter.employee_id,
            filter.date_from as _,
            filter.date_to as _,
            filter.branch_id,
            filter.dept_id,
            filter.team_id,
            filter.tag,
            filter.source_slug,
            filter.keyword,
            limit,
            offset,
        )
        .fetch_all(&self.pool)
        .await
    }

    // ---------------------------------------------------------------------
    // History (FR-SRCH-001)
    // ---------------------------------------------------------------------

    pub async fn diary_days(
        &self,
        user_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<DiaryDayRow>, sqlx::Error> {
        sqlx::query_as!(
            DiaryDayRow,
            r#"
            SELECT id, entry_date AS "entry_date: NaiveDate", status
            FROM diary_entries
            WHERE user_id = $1 AND entry_date >= $2 AND entry_date <= $3
            "#,
            user_id,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn approved_leave_days(
        &self,
        user_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<LeaveDayRow>, sqlx::Error> {
        sqlx::query_as!(
            LeaveDayRow,
            r#"
            SELECT leave_date AS "leave_date: NaiveDate", leave_type
            FROM leave_records
            WHERE user_id = $1 AND leave_date >= $2 AND leave_date <= $3 AND status = 'approved'
            "#,
            user_id,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn holidays(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<NaiveDate>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT calendar_date AS "calendar_date: NaiveDate"
            FROM work_calendars
            WHERE is_holiday = TRUE AND calendar_date >= $1 AND calendar_date <= $2
            "#,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn activity_day_counts(
        &self,
        user_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<ActivityDayCountRow>, sqlx::Error> {
        sqlx::query_as!(
            ActivityDayCountRow,
            r#"
            SELECT activity_date AS "activity_date: NaiveDate", COUNT(*)::BIGINT AS "cnt!"
            FROM activity_items
            WHERE user_id = $1
              AND is_deleted = FALSE
              AND activity_date >= $2 AND activity_date <= $3
            GROUP BY activity_date
            "#,
            user_id,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    // ---------------------------------------------------------------------
    // Semantic search embeddings
    // ---------------------------------------------------------------------

    pub async fn insert_embedding_chunk(
        &self,
        chunk: NewEmbeddingChunk<'_>,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            INSERT INTO diary_embedding_chunks (
                id, diary_entry_id, owner_id, entry_date, chunk_text, model_name, embedding_vector
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#,
            chunk.id,
            chunk.diary_entry_id,
            chunk.owner_id,
            chunk.entry_date as _,
            chunk.chunk_text,
            chunk.model_name,
            chunk.embedding,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    /// Latest 500 embedded chunks owned by `owner_ids` (SQL pre-retrieval RBAC filter).
    pub async fn embedding_candidates(
        &self,
        owner_ids: &[Uuid],
    ) -> Result<Vec<EmbeddingChunkRow>, sqlx::Error> {
        sqlx::query_as!(
            EmbeddingChunkRow,
            r#"
            SELECT
                diary_entry_id,
                owner_id,
                entry_date AS "entry_date: NaiveDate",
                chunk_text,
                embedding_vector AS "embedding_vector!"
            FROM diary_embedding_chunks
            WHERE owner_id = ANY($1)
              AND embedding_vector IS NOT NULL
            ORDER BY entry_date DESC
            LIMIT 500
            "#,
            owner_ids,
        )
        .fetch_all(&self.pool)
        .await
    }
}
