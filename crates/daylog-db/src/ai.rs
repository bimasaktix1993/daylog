//! Repository queries and SQL definitions for the `ai` domain.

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
}

pub const SQL_AI_GATEWAY_01: &str = r#"
            SELECT EXISTS(
                SELECT 1
                FROM user_roles
                WHERE user_id = $1
                  AND role_code = $2
                  AND is_active = TRUE
                  AND revoked_at IS NULL
            )
            "#;

pub const SQL_AI_GATEWAY_02: &str = r#"
            SELECT COUNT(*)
            FROM ai_generations
            WHERE user_id = $1
              AND status = 'succeeded'
              AND created_at >= date_trunc('day', NOW() AT TIME ZONE 'UTC')
            "#;

pub const SQL_AI_GATEWAY_03: &str = r#"
            SELECT COUNT(*)
            FROM ai_generations
            WHERE user_id = $1
              AND status = 'succeeded'
              AND created_at >= date_trunc('month', NOW() AT TIME ZONE 'UTC')
            "#;

pub const SQL_AI_GATEWAY_04: &str = r#"
            INSERT INTO ai_generations (
                user_id, feature, provider, model, ai_label, status, error_message
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#;

pub const SQL_AI_GATEWAY_05: &str = r#"
            INSERT INTO ai_generations (
                user_id, feature, provider, model, prompt_tokens, completion_tokens,
                redaction_count, ai_label, citations, cache_key, output_text, status,
                applied_by_user
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'succeeded', FALSE)
            RETURNING id
            "#;

pub const SQL_AI_GATEWAY_06: &str = r#"
                SELECT id, title, description, activity_date
                FROM activity_items
                WHERE user_id = $1
                  AND activity_date = $2
                  AND is_deleted = FALSE
                  AND is_hidden_by_user = FALSE
                ORDER BY activity_timestamp ASC
                "#;

pub const SQL_AI_GATEWAY_07: &str = r#"
                SELECT id, content_html, entry_date
                FROM diary_entries
                WHERE user_id = $1 AND entry_date = $2
                "#;

pub const SQL_AI_GATEWAY_08: &str = r#"
                    SELECT id, user_id, entry_date, content_html, version
                    FROM diary_entries
                    WHERE user_id = $1
                      AND entry_date BETWEEN $2 AND $3
                    ORDER BY entry_date ASC
                    "#;

pub const SQL_AI_GATEWAY_09: &str = r#"
                    SELECT d.id, d.user_id, d.entry_date, d.content_html, d.version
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
                    "#;

pub const SQL_AI_GATEWAY_10: &str = r#"
                SELECT id, output_text, model, redaction_count, citations
                FROM ai_generations
                WHERE cache_key = $1
                  AND status = 'succeeded'
                  AND created_at >= $2
                ORDER BY created_at DESC
                LIMIT 1
                "#;

pub const SQL_AI_PHASE2_01: &str = r#"
        SELECT role_code, scope_type, scope_target_id
        FROM user_roles
        WHERE user_id = $1
        "#;

pub const SQL_AI_PHASE2_02: &str = r#"
        SELECT de.id, de.user_id, u.full_name, de.entry_date, de.content_html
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
        "#;
