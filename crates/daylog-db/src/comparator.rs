//! Repository queries for the `comparator` domain.
//!
//! Every static query here is checked against the schema at compile time
//! through the `sqlx::query*!` macros (offline cache in `.sqlx/`).

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct EmployeeRow {
    pub id: Uuid,
    pub nik: String,
    pub full_name: String,
    pub primary_branch_id: Option<Uuid>,
    pub primary_dept_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct ReportingEdgeRow {
    pub employee_id: Uuid,
    pub manager_id: Uuid,
    pub effective_from: DateTime<Utc>,
    pub effective_to: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct DiaryCellRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub entry_date: NaiveDate,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct LeaveCellRow {
    pub user_id: Uuid,
    pub leave_date: NaiveDate,
    pub leave_type: String,
}

#[derive(Debug, Clone)]
pub struct ActivityCountRow {
    pub user_id: Uuid,
    pub activity_date: NaiveDate,
    pub cnt: i64,
}

#[derive(Debug, Clone)]
pub struct TeamBranchRowDb {
    pub id: Uuid,
    pub team_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub activity_date: NaiveDate,
    pub activity_type: String,
    pub title: String,
    pub activity_timestamp: DateTime<Utc>,
    pub source_url: Option<String>,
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
            r#"SELECT employee_id, manager_id, effective_from AS "effective_from: DateTime<Utc>", effective_to AS "effective_to: DateTime<Utc>" FROM reporting_relationships"#,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn holidays(&self) -> Result<Vec<NaiveDate>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"SELECT calendar_date AS "calendar_date: NaiveDate" FROM work_calendars WHERE is_holiday = TRUE"#
        )
            .fetch_all(&self.pool)
            .await
    }

    pub async fn active_employees(&self) -> Result<Vec<EmployeeRow>, sqlx::Error> {
        sqlx::query_as!(
            EmployeeRow,
            r#"
            SELECT id, nik, full_name, primary_branch_id, primary_dept_id
            FROM users
            WHERE status = 'active'
            ORDER BY full_name ASC, nik ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn active_team_memberships(&self) -> Result<Vec<(Uuid, Uuid)>, sqlx::Error> {
        let rows = sqlx::query!(
            r#"
            SELECT tm.user_id, tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE t.status = 'active'
            "#,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.user_id, r.team_id)).collect())
    }

    pub async fn diary_cells(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<DiaryCellRow>, sqlx::Error> {
        sqlx::query_as!(
            DiaryCellRow,
            r#"
            SELECT id, user_id, entry_date AS "entry_date: NaiveDate", status
            FROM diary_entries
            WHERE entry_date >= $1 AND entry_date <= $2
            "#,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn approved_leaves(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<LeaveCellRow>, sqlx::Error> {
        sqlx::query_as!(
            LeaveCellRow,
            r#"
            SELECT user_id, leave_date AS "leave_date: NaiveDate", leave_type
            FROM leave_records
            WHERE leave_date >= $1 AND leave_date <= $2
              AND status = 'approved'
            "#,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn activity_counts(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<ActivityCountRow>, sqlx::Error> {
        sqlx::query_as!(
            ActivityCountRow,
            r#"
            SELECT user_id AS "user_id!", activity_date AS "activity_date: NaiveDate", COUNT(*)::BIGINT AS "cnt!"
            FROM activity_items
            WHERE user_id IS NOT NULL
              AND is_deleted = FALSE
              AND activity_date >= $1 AND activity_date <= $2
            GROUP BY user_id, activity_date
            "#,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn team_branch_activities(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<TeamBranchRowDb>, sqlx::Error> {
        sqlx::query_as!(
            TeamBranchRowDb,
            r#"
            SELECT id, team_id, branch_id, activity_date AS "activity_date: NaiveDate", activity_type, title,
                   activity_timestamp AS "activity_timestamp: DateTime<Utc>", source_url
            FROM activity_items
            WHERE user_id IS NULL
              AND is_deleted = FALSE
              AND activity_date >= $1 AND activity_date <= $2
            ORDER BY activity_date ASC, activity_timestamp ASC
            "#,
            from as _,
            to as _,
        )
        .fetch_all(&self.pool)
        .await
    }
}
