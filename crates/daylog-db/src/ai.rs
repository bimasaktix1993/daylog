//! Repository queries for the `ai` domain.
//!
//! Every static query here is checked against the schema at compile time
//! through the `sqlx::query*!` macros (offline cache in `.sqlx/`).

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value as JsonValue;
use sqlx::PgPool;
use uuid::Uuid;

/// Failed/unavailable/quota-exceeded attempt recorded in `ai_generations`.
#[derive(Debug, Clone)]
pub struct FailedGeneration<'a> {
    pub user_id: Uuid,
    pub feature: &'a str,
    pub provider: &'a str,
    pub model: &'a str,
    pub ai_label: &'a str,
    pub status: &'a str,
    pub error_message: &'a str,
}

/// Successful generation persisted in `ai_generations` (never auto-applied).
#[derive(Debug, Clone)]
pub struct SucceededGeneration<'a> {
    pub user_id: Uuid,
    pub feature: &'a str,
    pub provider: &'a str,
    pub model: &'a str,
    pub prompt_tokens: i32,
    pub completion_tokens: i32,
    pub redaction_count: i32,
    pub ai_label: &'a str,
    pub citations: JsonValue,
    pub cache_key: Option<&'a str>,
    pub output_text: &'a str,
}

#[derive(Debug, Clone)]
pub struct ActivitySourceRow {
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub activity_date: NaiveDate,
}

#[derive(Debug, Clone)]
pub struct DiarySourceRow {
    pub id: Uuid,
    pub content_html: String,
    pub entry_date: NaiveDate,
}

#[derive(Debug, Clone)]
pub struct SummaryDiaryRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub entry_date: NaiveDate,
    pub content_html: String,
    pub version: i32,
}

#[derive(Debug, Clone)]
pub struct CachedGenerationRow {
    pub id: Uuid,
    pub output_text: Option<String>,
    pub model: String,
    pub redaction_count: i32,
    pub citations: JsonValue,
}

#[derive(Debug, Clone)]
pub struct AuthorizedDiaryRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub full_name: String,
    pub entry_date: NaiveDate,
    pub content_html: String,
}

/// Pre-retrieval RBAC filter for phase-2 AI Q&A / comparator context.
#[derive(Debug, Clone)]
pub struct AuthorizedEntriesQuery<'a> {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub actor_id: Uuid,
    pub has_global_read: bool,
    pub branch_ids: &'a [Uuid],
    pub department_ids: &'a [Uuid],
    pub team_ids: &'a [Uuid],
    pub is_manager: bool,
    pub limit: i64,
}

#[derive(Debug, Clone)]
pub struct AiRepository {
    pool: PgPool,
}

impl AiRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub async fn has_active_role(
        &self,
        user_id: Uuid,
        role_code: &str,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT EXISTS(
                SELECT 1
                FROM user_roles
                WHERE user_id = $1
                  AND role_code = $2
                  AND is_active = TRUE
                  AND revoked_at IS NULL
            ) AS "exists!"
            "#,
            user_id,
            role_code,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn daily_succeeded_count(&self, user_id: Uuid) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!"
            FROM ai_generations
            WHERE user_id = $1
              AND status = 'succeeded'
              AND created_at >= date_trunc('day', NOW() AT TIME ZONE 'UTC')
            "#,
            user_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn monthly_succeeded_count(&self, user_id: Uuid) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!"
            FROM ai_generations
            WHERE user_id = $1
              AND status = 'succeeded'
              AND created_at >= date_trunc('month', NOW() AT TIME ZONE 'UTC')
            "#,
            user_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn insert_failed_generation(
        &self,
        generation: &FailedGeneration<'_>,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            INSERT INTO ai_generations (
                user_id, feature, provider, model, ai_label, status, error_message
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#,
            generation.user_id,
            generation.feature,
            generation.provider,
            generation.model,
            generation.ai_label,
            generation.status,
            generation.error_message,
        )
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    pub async fn insert_succeeded_generation(
        &self,
        generation: &SucceededGeneration<'_>,
    ) -> Result<Uuid, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            INSERT INTO ai_generations (
                user_id, feature, provider, model, prompt_tokens, completion_tokens,
                redaction_count, ai_label, citations, cache_key, output_text, status,
                applied_by_user
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'succeeded', FALSE)
            RETURNING id
            "#,
            generation.user_id,
            generation.feature,
            generation.provider,
            generation.model,
            generation.prompt_tokens,
            generation.completion_tokens,
            generation.redaction_count,
            generation.ai_label,
            generation.citations,
            generation.cache_key,
            generation.output_text,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn activities_for_date(
        &self,
        user_id: Uuid,
        activity_date: NaiveDate,
    ) -> Result<Vec<ActivitySourceRow>, sqlx::Error> {
        sqlx::query_as!(
            ActivitySourceRow,
            r#"
            SELECT id, title, description, activity_date AS "activity_date: NaiveDate"
            FROM activity_items
            WHERE user_id = $1
              AND activity_date = $2
              AND is_deleted = FALSE
              AND is_hidden_by_user = FALSE
            ORDER BY activity_timestamp ASC
            "#,
            user_id,
            activity_date as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn diary_entry_for_date(
        &self,
        user_id: Uuid,
        entry_date: NaiveDate,
    ) -> Result<Option<DiarySourceRow>, sqlx::Error> {
        sqlx::query_as!(
            DiarySourceRow,
            r#"
            SELECT id, content_html, entry_date AS "entry_date: NaiveDate"
            FROM diary_entries
            WHERE user_id = $1 AND entry_date = $2
            "#,
            user_id,
            entry_date as _,
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn personal_diary_entries(
        &self,
        user_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<SummaryDiaryRow>, sqlx::Error> {
        sqlx::query_as!(
            SummaryDiaryRow,
            r#"
            SELECT id, user_id, entry_date AS "entry_date: NaiveDate", content_html, version
            FROM diary_entries
            WHERE user_id = $1
              AND entry_date BETWEEN $2 AND $3
            ORDER BY entry_date ASC
            "#,
            user_id,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    /// Team / comparator summary scope. Strictly excludes drafts
    /// (`status IN ('published', 'locked')`) and scopes to the actor, active
    /// reports, or members of active teams the actor leads/views.
    pub async fn team_diary_entries(
        &self,
        actor_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<SummaryDiaryRow>, sqlx::Error> {
        sqlx::query_as!(
            SummaryDiaryRow,
            r#"
            SELECT d.id, d.user_id, d.entry_date AS "entry_date: NaiveDate", d.content_html, d.version
            FROM diary_entries d
            JOIN users u ON u.id = d.user_id AND u.status = 'active'
            WHERE d.entry_date BETWEEN $2 AND $3
              AND d.status IN ('published', 'locked')
              AND (
                d.user_id = $1
                OR d.user_id IN (
                    SELECT employee_id
                    FROM reporting_relationships
                    WHERE manager_id = $1
                      AND effective_to IS NULL
                )
                OR d.user_id IN (
                    SELECT tm2.user_id
                    FROM team_memberships tm1
                    JOIN team_memberships tm2 ON tm1.team_id = tm2.team_id
                    JOIN teams t ON t.id = tm1.team_id
                    WHERE tm1.user_id = $1
                      AND tm1.team_role IN ('lead', 'viewer')
                      AND t.status = 'active'
                )
              )
            ORDER BY d.entry_date ASC, d.user_id ASC
            "#,
            actor_id,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn cached_summary(
        &self,
        cache_key: &str,
        created_after: DateTime<Utc>,
    ) -> Result<Option<CachedGenerationRow>, sqlx::Error> {
        sqlx::query_as!(
            CachedGenerationRow,
            r#"
            SELECT id, output_text, model, redaction_count, citations
            FROM ai_generations
            WHERE cache_key = $1
              AND status = 'succeeded'
              AND created_at >= $2
            ORDER BY created_at DESC
            LIMIT 1
            "#,
            cache_key,
            created_after as _,
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// All role assignments of a user (role_code, scope_type, scope_target_id).
    pub async fn role_assignments(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<(String, String, Option<Uuid>)>, sqlx::Error> {
        let rows = sqlx::query!(
            r#"
            SELECT role_code, scope_type, scope_target_id
            FROM user_roles
            WHERE user_id = $1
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

    /// Pre-retrieval RBAC query (FR-AI-002, BR-011): only the actor's own
    /// entries, or published/locked entries inside the actor's read scope.
    pub async fn authorized_diary_entries(
        &self,
        filter: &AuthorizedEntriesQuery<'_>,
    ) -> Result<Vec<AuthorizedDiaryRow>, sqlx::Error> {
        sqlx::query_as!(
            AuthorizedDiaryRow,
            r#"
            SELECT de.id, de.user_id, u.full_name, de.entry_date AS "entry_date: NaiveDate", de.content_html
            FROM diary_entries de
            JOIN users u ON u.id = de.user_id
            WHERE de.entry_date >= $1
              AND de.entry_date <= $2
              AND (
                  de.user_id = $3
                  OR (
                      de.status IN ('published', 'locked')
                      AND (
                          $4
                          OR u.primary_branch_id = ANY($5)
                          OR u.primary_dept_id = ANY($6)
                          OR EXISTS (
                              SELECT 1 FROM team_memberships tm
                              WHERE tm.user_id = u.id
                                AND tm.team_id = ANY($7)
                          )
                          OR (
                              $8 AND EXISTS (
                                  SELECT 1 FROM reporting_relationships rl
                                  WHERE rl.employee_id = u.id
                                    AND rl.manager_id = $3
                                    AND (rl.effective_to IS NULL OR rl.effective_to > NOW())
                              )
                          )
                      )
                  )
              )
            ORDER BY de.entry_date ASC, de.id ASC
            LIMIT $9
            "#,
            filter.from as _,
            filter.to as _,
            filter.actor_id,
            filter.has_global_read,
            filter.branch_ids,
            filter.department_ids,
            filter.team_ids,
            filter.is_manager,
            filter.limit,
        )
        .fetch_all(&self.pool)
        .await
    }
}
