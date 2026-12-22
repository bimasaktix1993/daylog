//! Repository queries and SQL definitions for the `comparator` domain.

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
pub struct ComparatorRepository {
    pool: PgPool,
}

impl ComparatorRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

pub const SQL_COMPARATOR_01: &str = "SELECT status FROM users WHERE id = $1";

pub const SQL_COMPARATOR_02: &str = r#"
            SELECT role_code, scope_type, scope_target_id
            FROM user_roles
            WHERE user_id = $1 AND is_active = TRUE AND revoked_at IS NULL
            "#;

pub const SQL_COMPARATOR_03: &str = r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#;

pub const SQL_COMPARATOR_04: &str =
    "SELECT employee_id, manager_id, effective_from, effective_to FROM reporting_relationships";

pub const SQL_COMPARATOR_05: &str =
    "SELECT calendar_date FROM work_calendars WHERE is_holiday = TRUE";

pub const SQL_COMPARATOR_06: &str = r#"
            SELECT id, nik, full_name, primary_branch_id, primary_dept_id
            FROM users
            WHERE status = 'active'
            ORDER BY full_name ASC, nik ASC
            "#;

pub const SQL_COMPARATOR_07: &str = r#"
            SELECT tm.user_id, tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE t.status = 'active'
            "#;

pub const SQL_COMPARATOR_08: &str = r#"
            SELECT id, user_id, entry_date, status
            FROM diary_entries
            WHERE entry_date >= $1 AND entry_date <= $2
            "#;

pub const SQL_COMPARATOR_09: &str = r#"
            SELECT user_id, leave_date, leave_type
            FROM leave_records
            WHERE leave_date >= $1 AND leave_date <= $2
              AND status = 'approved'
            "#;

pub const SQL_COMPARATOR_10: &str = r#"
            SELECT user_id, activity_date, COUNT(*)::BIGINT AS cnt
            FROM activity_items
            WHERE user_id IS NOT NULL
              AND is_deleted = FALSE
              AND activity_date >= $1 AND activity_date <= $2
            GROUP BY user_id, activity_date
            "#;

pub const SQL_COMPARATOR_11: &str = r#"
            SELECT id, team_id, branch_id, activity_date, activity_type, title, activity_timestamp, source_url
            FROM activity_items
            WHERE user_id IS NULL
              AND is_deleted = FALSE
              AND activity_date >= $1 AND activity_date <= $2
            ORDER BY activity_date ASC, activity_timestamp ASC
            "#;
