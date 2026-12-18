use std::collections::{HashMap, HashSet};

use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc, Weekday};
use daylog_core::rbac::{
    authorize, resolve_active_subordinates, AccessDenied, DataScope, DenyReason, DiaryResource,
    DiaryStatus, Operation, ReportingEdge, ResourceTarget, Role, RoleAssignment, Subject,
    UserStatus,
};
use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use rust_xlsxwriter::{Format, Workbook};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{FromRow, PgPool};
use thiserror::Error;
use uuid::Uuid;

pub const MAX_COMPARATOR_COLUMNS: usize = 8;

#[derive(Debug, Error)]
pub enum ComparatorError {
    #[error("access denied: {0}")]
    AccessDenied(#[from] AccessDenied),
    #[error("unauthorized")]
    Unauthorized,
    #[error("invalid query: {0}")]
    InvalidQuery(String),
    #[error("export error: {0}")]
    Export(String),
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
}

impl IntoResponse for ComparatorError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            Self::AccessDenied(_) => (StatusCode::FORBIDDEN, "FORBIDDEN"),
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "UNAUTHORIZED"),
            Self::InvalidQuery(_) => (StatusCode::BAD_REQUEST, "INVALID_QUERY"),
            Self::Export(_) => (StatusCode::INTERNAL_SERVER_ERROR, "EXPORT_FAILED"),
            Self::Db(_) => (StatusCode::INTERNAL_SERVER_ERROR, "DATABASE_ERROR"),
        };
        let body = json!({
            "error": {
                "code": code,
                "message": self.to_string(),
            }
        });
        (status, Json(body)).into_response()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellStatus {
    Filled,
    Missing,
    DraftPrivate,
    OnLeave,
    Holiday,
    Unscheduled,
    Unknown,
    IntegrationOnly,
}

impl CellStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Filled => "Sudah Mengisi",
            Self::Missing => "Belum Mengisi",
            Self::DraftPrivate => "Masih Draft (Privat)",
            Self::OnLeave => "Cuti",
            Self::Holiday => "Hari Libur",
            Self::Unscheduled => "Tidak Dijadwalkan",
            Self::Unknown => "Belum Diketahui",
            Self::IntegrationOnly => "Hanya Aktivitas Integrasi",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortMode {
    RandomSeed,
    Alphabetical,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComparatorCell {
    pub date: NaiveDate,
    pub status: CellStatus,
    pub diary_entry_id: Option<Uuid>,
    pub activity_count: i64,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComparatorMemberRow {
    pub user_id: Uuid,
    pub nik: String,
    pub full_name: String,
    pub branch_id: Option<Uuid>,
    pub dept_id: Option<Uuid>,
    pub cells: Vec<ComparatorCell>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamBranchActivityRow {
    pub id: Uuid,
    pub team_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub activity_date: NaiveDate,
    pub activity_type: String,
    pub title: String,
    pub activity_timestamp: DateTime<Utc>,
    pub source_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComparatorMatrixResponse {
    pub dates: Vec<NaiveDate>,
    pub sort_mode: SortMode,
    pub seed: Option<u64>,
    pub rows: Vec<ComparatorMemberRow>,
    pub team_branch_activities: Vec<TeamBranchActivityRow>,
}

#[derive(Debug, Clone, Default)]
pub struct ComparatorQuery {
    pub reference_date: Option<NaiveDate>,
    pub dates: Vec<NaiveDate>,
    pub include_holidays: bool,
    pub team_id: Option<Uuid>,
    pub dept_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub user_ids: Vec<Uuid>,
    pub sort_mode: Option<SortMode>,
    pub seed: Option<u64>,
    pub manual_order: Vec<Uuid>,
    pub unknown_data_before: Option<NaiveDate>,
}

/// Deterministic Fisher-Yates shuffle backed by `ChaCha8Rng::seed_from_u64` (BR-012).
pub fn shuffle_with_seed<T>(items: &mut [T], seed: u64) {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    if items.len() <= 1 {
        return;
    }
    for i in (1..items.len()).rev() {
        let j = rng.gen_range(0..=i);
        items.swap(i, j);
    }
}

fn is_weekend(date: NaiveDate) -> bool {
    matches!(date.weekday(), Weekday::Sat | Weekday::Sun)
}

/// Resolves the default Comparator columns: previous workday + `reference_date`.
/// On Mondays, automatically walks back past Saturday, Sunday, and configured holidays.
pub fn resolve_default_dates(
    reference_date: NaiveDate,
    holidays: &[NaiveDate],
    include_holidays: bool,
) -> Vec<NaiveDate> {
    let holiday_set: HashSet<NaiveDate> = holidays.iter().copied().collect();
    let mut prev = reference_date - Duration::days(1);
    for _ in 0..14 {
        let skip = is_weekend(prev) || (!include_holidays && holiday_set.contains(&prev));
        if !skip {
            break;
        }
        prev -= Duration::days(1);
    }
    vec![prev, reference_date]
}

#[derive(FromRow)]
struct EmployeeRow {
    id: Uuid,
    nik: String,
    full_name: String,
    primary_branch_id: Option<Uuid>,
    primary_dept_id: Option<Uuid>,
}

#[derive(FromRow)]
struct ReportingEdgeRow {
    employee_id: Uuid,
    manager_id: Uuid,
    effective_from: DateTime<Utc>,
    effective_to: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct DiaryCellRow {
    id: Uuid,
    user_id: Uuid,
    entry_date: NaiveDate,
    status: String,
}

#[derive(FromRow)]
struct LeaveCellRow {
    user_id: Uuid,
    leave_date: NaiveDate,
    leave_type: String,
}

#[derive(FromRow)]
struct ActivityCountRow {
    user_id: Uuid,
    activity_date: NaiveDate,
    cnt: i64,
}

#[derive(FromRow)]
struct TeamBranchRowDb {
    id: Uuid,
    team_id: Option<Uuid>,
    branch_id: Option<Uuid>,
    activity_date: NaiveDate,
    activity_type: String,
    title: String,
    activity_timestamp: DateTime<Utc>,
    source_url: Option<String>,
}

pub struct ComparatorService<'a> {
    pool: &'a PgPool,
}

impl<'a> ComparatorService<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    async fn load_subject(&self, user_id: Uuid) -> Result<Subject, ComparatorError> {
        let status_str: Option<String> =
            sqlx::query_scalar("SELECT status FROM users WHERE id = $1")
                .bind(user_id)
                .fetch_optional(self.pool)
                .await?;
        let Some(status_str) = status_str else {
            return Err(ComparatorError::Unauthorized);
        };
        let status = if status_str == "active" {
            UserStatus::Active
        } else {
            UserStatus::Inactive
        };

        let role_rows: Vec<(String, String, Option<Uuid>)> = sqlx::query_as(
            r#"
            SELECT role_code, scope_type, scope_target_id
            FROM user_roles
            WHERE user_id = $1 AND is_active = TRUE AND revoked_at IS NULL
            "#,
        )
        .bind(user_id)
        .fetch_all(self.pool)
        .await?;

        let mut roles = Vec::with_capacity(role_rows.len());
        for (role_code, scope_type, scope_target_id) in role_rows {
            if let (Some(role), Ok(scope)) = (
                Role::from_db_code(&role_code),
                DataScope::from_db_scope(&scope_type, scope_target_id),
            ) {
                roles.push(RoleAssignment::new(role, scope));
            }
        }

        let team_ids: Vec<Uuid> = sqlx::query_scalar(
            r#"
            SELECT tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE tm.user_id = $1 AND t.status = 'active'
            "#,
        )
        .bind(user_id)
        .fetch_all(self.pool)
        .await?;

        let edge_rows = sqlx::query_as::<_, ReportingEdgeRow>(
            "SELECT employee_id, manager_id, effective_from, effective_to FROM reporting_relationships",
        )
        .fetch_all(self.pool)
        .await?;
        let edges: Vec<ReportingEdge> = edge_rows
            .into_iter()
            .map(|r| ReportingEdge {
                employee_id: r.employee_id,
                manager_id: r.manager_id,
                effective_from: r.effective_from,
                effective_to: r.effective_to,
            })
            .collect();
        let active_subordinate_ids = resolve_active_subordinates(user_id, &edges, Utc::now());

        Ok(Subject {
            user_id,
            status,
            roles,
            active_team_ids: team_ids.into_iter().collect(),
            team_peer_read_enabled: true,
            active_subordinate_ids,
        })
    }

    pub async fn build_matrix(
        &self,
        actor_id: Uuid,
        query: ComparatorQuery,
    ) -> Result<ComparatorMatrixResponse, ComparatorError> {
        let subject = self.load_subject(actor_id).await?;
        if subject.status != UserStatus::Active {
            return Err(ComparatorError::AccessDenied(AccessDenied::forbidden(
                DenyReason::ActorInactive,
            )));
        }

        // Strict RBAC: pure Administrator without Viewer/Manager/Member scope cannot inspect diaries
        let has_non_admin_diary_role = subject.roles.iter().any(|r| r.role != Role::Administrator);
        if !has_non_admin_diary_role {
            return Err(ComparatorError::AccessDenied(AccessDenied::forbidden(
                DenyReason::AdminCannotReadDiaryContent,
            )));
        }

        let holidays_db: Vec<NaiveDate> =
            sqlx::query_scalar("SELECT calendar_date FROM work_calendars WHERE is_holiday = TRUE")
                .fetch_all(self.pool)
                .await?;
        let holiday_set: HashSet<NaiveDate> = holidays_db.iter().copied().collect();

        let mut dates = if query.dates.is_empty() {
            let ref_date = query
                .reference_date
                .unwrap_or_else(|| Utc::now().date_naive());
            resolve_default_dates(ref_date, &holidays_db, query.include_holidays)
        } else {
            query.dates.clone()
        };
        if !query.include_holidays {
            dates.retain(|d| !holiday_set.contains(d));
        }
        dates.sort();
        dates.dedup();
        if dates.len() > MAX_COMPARATOR_COLUMNS {
            let start = dates.len() - MAX_COMPARATOR_COLUMNS;
            dates = dates[start..].to_vec();
        }
        if dates.is_empty() {
            return Err(ComparatorError::InvalidQuery(
                "at least one valid date column is required".to_string(),
            ));
        }

        let min_date = dates[0];
        let max_date = dates[dates.len() - 1];

        let all_active_users = sqlx::query_as::<_, EmployeeRow>(
            r#"
            SELECT id, nik, full_name, primary_branch_id, primary_dept_id
            FROM users
            WHERE status = 'active'
            ORDER BY full_name ASC, nik ASC
            "#,
        )
        .fetch_all(self.pool)
        .await?;

        let membership_rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            r#"
            SELECT tm.user_id, tm.team_id
            FROM team_memberships tm
            INNER JOIN teams t ON t.id = tm.team_id
            WHERE t.status = 'active'
            "#,
        )
        .fetch_all(self.pool)
        .await?;
        let mut user_teams: HashMap<Uuid, HashSet<Uuid>> = HashMap::new();
        for (uid, tid) in membership_rows {
            user_teams.entry(uid).or_default().insert(tid);
        }

        let user_filter: Option<HashSet<Uuid>> = if query.user_ids.is_empty() {
            None
        } else {
            Some(query.user_ids.iter().copied().collect())
        };

        // Filter candidates by query parameters AND strict RBAC scope (Edge Case #19)
        let mut authorized_users = Vec::new();
        for emp in all_active_users {
            if let Some(ref filter) = user_filter {
                if !filter.contains(&emp.id) {
                    continue;
                }
            }
            if let Some(bid) = query.branch_id {
                if emp.primary_branch_id != Some(bid) {
                    continue;
                }
            }
            if let Some(did) = query.dept_id {
                if emp.primary_dept_id != Some(did) {
                    continue;
                }
            }
            let teams = user_teams.get(&emp.id).cloned().unwrap_or_default();
            if let Some(tid) = query.team_id {
                if !teams.contains(&tid) {
                    continue;
                }
            }

            let probe = DiaryResource {
                owner_id: emp.id,
                owner_branch_id: emp.primary_branch_id,
                owner_dept_id: emp.primary_dept_id,
                owner_team_ids: teams,
                status: DiaryStatus::Published,
            };
            if authorize(
                &subject,
                Operation::ReadDiary,
                &ResourceTarget::Diary(probe),
            )
            .is_ok()
            {
                authorized_users.push(emp);
            }
        }

        // Apply sorting: Fisher-Yates seed (default when seed provided), Alphabetical, or Manual
        let sort_mode = query.sort_mode.unwrap_or(if query.seed.is_some() {
            SortMode::RandomSeed
        } else {
            SortMode::Alphabetical
        });
        match sort_mode {
            SortMode::RandomSeed => {
                let seed = query.seed.unwrap_or(0);
                shuffle_with_seed(&mut authorized_users, seed);
            }
            SortMode::Alphabetical => {
                authorized_users.sort_by(|a, b| a.full_name.cmp(&b.full_name));
            }
            SortMode::Manual => {
                let order_map: HashMap<Uuid, usize> = query
                    .manual_order
                    .iter()
                    .enumerate()
                    .map(|(idx, id)| (*id, idx))
                    .collect();
                authorized_users
                    .sort_by_key(|u| order_map.get(&u.id).copied().unwrap_or(usize::MAX));
            }
        }

        let diary_rows = sqlx::query_as::<_, DiaryCellRow>(
            r#"
            SELECT id, user_id, entry_date, status
            FROM diary_entries
            WHERE entry_date >= $1 AND entry_date <= $2
            "#,
        )
        .bind(min_date)
        .bind(max_date)
        .fetch_all(self.pool)
        .await?;
        let mut diary_map: HashMap<(Uuid, NaiveDate), DiaryCellRow> = HashMap::new();
        for d in diary_rows {
            diary_map.insert((d.user_id, d.entry_date), d);
        }

        let leave_rows = sqlx::query_as::<_, LeaveCellRow>(
            r#"
            SELECT user_id, leave_date, leave_type
            FROM leave_records
            WHERE leave_date >= $1 AND leave_date <= $2
              AND status = 'approved'
            "#,
        )
        .bind(min_date)
        .bind(max_date)
        .fetch_all(self.pool)
        .await?;
        let mut leave_map: HashMap<(Uuid, NaiveDate), String> = HashMap::new();
        for l in leave_rows {
            leave_map.insert((l.user_id, l.leave_date), l.leave_type);
        }

        let act_counts = sqlx::query_as::<_, ActivityCountRow>(
            r#"
            SELECT user_id, activity_date, COUNT(*)::BIGINT AS cnt
            FROM activity_items
            WHERE user_id IS NOT NULL
              AND is_deleted = FALSE
              AND activity_date >= $1 AND activity_date <= $2
            GROUP BY user_id, activity_date
            "#,
        )
        .bind(min_date)
        .bind(max_date)
        .fetch_all(self.pool)
        .await?;
        let mut act_map: HashMap<(Uuid, NaiveDate), i64> = HashMap::new();
        for a in act_counts {
            act_map.insert((a.user_id, a.activity_date), a.cnt);
        }

        let mut rows = Vec::with_capacity(authorized_users.len());
        for emp in authorized_users {
            let mut cells = Vec::with_capacity(dates.len());
            for &date in &dates {
                let activity_count = act_map.get(&(emp.id, date)).copied().unwrap_or(0);
                let diary = diary_map.get(&(emp.id, date));
                let leave = leave_map.get(&(emp.id, date));

                let (status, diary_entry_id, note) = if let Some(d) = diary {
                    match d.status.as_str() {
                        "published" | "locked" => (CellStatus::Filled, Some(d.id), None),
                        "draft" => {
                            let visible_id = if emp.id == actor_id { Some(d.id) } else { None };
                            (CellStatus::DraftPrivate, visible_id, None)
                        }
                        _ => (CellStatus::Unknown, None, None),
                    }
                } else if let Some(leave_type) = leave {
                    (CellStatus::OnLeave, None, Some(leave_type.clone()))
                } else if holiday_set.contains(&date) {
                    (CellStatus::Holiday, None, None)
                } else if is_weekend(date) {
                    (CellStatus::Unscheduled, None, None)
                } else if query
                    .unknown_data_before
                    .map(|cutoff| date < cutoff)
                    .unwrap_or(false)
                {
                    (CellStatus::Unknown, None, None)
                } else if activity_count > 0 {
                    (CellStatus::IntegrationOnly, None, None)
                } else {
                    (CellStatus::Missing, None, None)
                };

                cells.push(ComparatorCell {
                    date,
                    status,
                    diary_entry_id,
                    activity_count,
                    note,
                });
            }

            rows.push(ComparatorMemberRow {
                user_id: emp.id,
                nik: emp.nik,
                full_name: emp.full_name,
                branch_id: emp.primary_branch_id,
                dept_id: emp.primary_dept_id,
                cells,
            });
        }

        // Separate Team/Branch Activity rows (BR-008: no fake user accounts)
        let tb_rows = sqlx::query_as::<_, TeamBranchRowDb>(
            r#"
            SELECT id, team_id, branch_id, activity_date, activity_type, title, activity_timestamp, source_url
            FROM activity_items
            WHERE user_id IS NULL
              AND is_deleted = FALSE
              AND activity_date >= $1 AND activity_date <= $2
            ORDER BY activity_date ASC, activity_timestamp ASC
            "#,
        )
        .bind(min_date)
        .bind(max_date)
        .fetch_all(self.pool)
        .await?;

        let team_branch_activities = tb_rows
            .into_iter()
            .filter(|r| {
                if let Some(tid) = query.team_id {
                    if r.team_id != Some(tid) {
                        return false;
                    }
                }
                if let Some(bid) = query.branch_id {
                    if r.branch_id != Some(bid) {
                        return false;
                    }
                }
                true
            })
            .map(|r| TeamBranchActivityRow {
                id: r.id,
                team_id: r.team_id,
                branch_id: r.branch_id,
                activity_date: r.activity_date,
                activity_type: r.activity_type,
                title: r.title,
                activity_timestamp: r.activity_timestamp,
                source_url: r.source_url,
            })
            .collect();

        Ok(ComparatorMatrixResponse {
            dates,
            sort_mode,
            seed: query.seed,
            rows,
            team_branch_activities,
        })
    }

    /// Exports the RBAC-filtered Comparator matrix to an `.xlsx` workbook via `rust_xlsxwriter`.
    pub fn export_xlsx(matrix: &ComparatorMatrixResponse) -> Result<Vec<u8>, ComparatorError> {
        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        let header_fmt = Format::new().set_bold();

        sheet
            .write_string_with_format(0, 0, "NIK", &header_fmt)
            .map_err(|e| ComparatorError::Export(e.to_string()))?;
        sheet
            .write_string_with_format(0, 1, "Nama", &header_fmt)
            .map_err(|e| ComparatorError::Export(e.to_string()))?;
        for (i, date) in matrix.dates.iter().enumerate() {
            sheet
                .write_string_with_format(0, (i + 2) as u16, date.to_string(), &header_fmt)
                .map_err(|e| ComparatorError::Export(e.to_string()))?;
        }

        for (row_idx, member) in matrix.rows.iter().enumerate() {
            let r = (row_idx + 1) as u32;
            sheet
                .write_string(r, 0, &member.nik)
                .map_err(|e| ComparatorError::Export(e.to_string()))?;
            sheet
                .write_string(r, 1, &member.full_name)
                .map_err(|e| ComparatorError::Export(e.to_string()))?;
            for (c_idx, cell) in member.cells.iter().enumerate() {
                sheet
                    .write_string(r, (c_idx + 2) as u16, cell.status.label())
                    .map_err(|e| ComparatorError::Export(e.to_string()))?;
            }
        }

        let buffer = workbook
            .save_to_buffer()
            .map_err(|e| ComparatorError::Export(e.to_string()))?;
        Ok(buffer)
    }

    /// Exports the RBAC-filtered Comparator matrix to a valid PDF 1.4 document.
    pub fn export_pdf(matrix: &ComparatorMatrixResponse) -> Result<Vec<u8>, ComparatorError> {
        fn escape_pdf_text(s: &str) -> String {
            s.replace('\\', "\\\\")
                .replace('(', "\\(")
                .replace(')', "\\)")
        }

        let mut lines = Vec::new();
        lines.push("Daylog Comparator Matrix Report".to_string());
        let date_header = matrix
            .dates
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" | ");
        lines.push(format!("Tanggal: {date_header}"));
        lines.push(String::new());
        for member in &matrix.rows {
            let statuses = member
                .cells
                .iter()
                .map(|c| c.status.label())
                .collect::<Vec<_>>()
                .join(" | ");
            lines.push(format!(
                "{} - {} : {}",
                member.nik, member.full_name, statuses
            ));
        }

        let mut content = String::from("BT\n/F1 10 Tf\n40 760 Td\n14 TL\n");
        for line in lines {
            content.push_str(&format!("({}) Tj\nT*\n", escape_pdf_text(&line)));
        }
        content.push_str("ET\n");

        let obj1 = "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_string();
        let obj2 = "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_string();
        let obj3 = "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n".to_string();
        let obj4 = format!(
            "4 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
            content.len(),
            content
        );
        let obj5 =
            "5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_string();

        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n");
        let mut offsets = Vec::new();
        for obj in [&obj1, &obj2, &obj3, &obj4, &obj5] {
            offsets.push(pdf.len());
            pdf.extend_from_slice(obj.as_bytes());
        }
        let xref_offset = pdf.len();
        pdf.extend_from_slice(format!("xref\n0 {}\n", offsets.len() + 1).as_bytes());
        pdf.extend_from_slice(b"0000000000 65535 f \n");
        for off in offsets {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
                5 + 1,
                xref_offset
            )
            .as_bytes(),
        );

        Ok(pdf)
    }
}

#[derive(Debug, Deserialize)]
struct ComparatorHttpQuery {
    date: Option<NaiveDate>,
    include_holidays: Option<bool>,
    team_id: Option<Uuid>,
    dept_id: Option<Uuid>,
    branch_id: Option<Uuid>,
    seed: Option<u64>,
    sort: Option<SortMode>,
    format: Option<String>,
}

async fn api_get_comparator(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Query(q): Query<ComparatorHttpQuery>,
) -> Result<Response, ComparatorError> {
    let actor_id = headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s.trim()).ok())
        .ok_or(ComparatorError::Unauthorized)?;

    let svc = ComparatorService::new(&pool);
    let matrix = svc
        .build_matrix(
            actor_id,
            ComparatorQuery {
                reference_date: q.date,
                include_holidays: q.include_holidays.unwrap_or(false),
                team_id: q.team_id,
                dept_id: q.dept_id,
                branch_id: q.branch_id,
                sort_mode: q.sort,
                seed: q.seed,
                ..Default::default()
            },
        )
        .await?;

    match q.format.as_deref() {
        Some("xlsx") => {
            let bytes = ComparatorService::export_xlsx(&matrix)?;
            Ok((
                StatusCode::OK,
                [(
                    header::CONTENT_TYPE,
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                )],
                bytes,
            )
                .into_response())
        }
        Some("pdf") => {
            let bytes = ComparatorService::export_pdf(&matrix)?;
            Ok((
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/pdf")],
                bytes,
            )
                .into_response())
        }
        _ => Ok(Json(matrix).into_response()),
    }
}

pub fn build_comparator_router(pool: PgPool) -> Router {
    Router::new()
        .route("/api/v1/comparator", get(api_get_comparator))
        .with_state(pool)
}
