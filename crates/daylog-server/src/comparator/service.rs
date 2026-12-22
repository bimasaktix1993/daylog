use super::*;

pub struct ComparatorService<'a> {
    pub(super) pool: &'a PgPool,
}

impl<'a> ComparatorService<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub(super) async fn load_subject(&self, user_id: Uuid) -> Result<Subject, ComparatorError> {
        let status_str: Option<String> =
            daylog_db::comparator::query_scalar(daylog_db::comparator::SQL_COMPARATOR_01)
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

        let role_rows: Vec<(String, String, Option<Uuid>)> =
            daylog_db::comparator::query_as(daylog_db::comparator::SQL_COMPARATOR_02)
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

        let team_ids: Vec<Uuid> =
            daylog_db::comparator::query_scalar(daylog_db::comparator::SQL_COMPARATOR_03)
                .bind(user_id)
                .fetch_all(self.pool)
                .await?;

        let edge_rows = daylog_db::comparator::query_as::<_, ReportingEdgeRow>(
            daylog_db::comparator::SQL_COMPARATOR_04,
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
            daylog_db::comparator::query_scalar(daylog_db::comparator::SQL_COMPARATOR_05)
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

        let all_active_users = daylog_db::comparator::query_as::<_, EmployeeRow>(
            daylog_db::comparator::SQL_COMPARATOR_06,
        )
        .fetch_all(self.pool)
        .await?;

        let membership_rows: Vec<(Uuid, Uuid)> =
            daylog_db::comparator::query_as(daylog_db::comparator::SQL_COMPARATOR_07)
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

        let diary_rows = daylog_db::comparator::query_as::<_, DiaryCellRow>(
            daylog_db::comparator::SQL_COMPARATOR_08,
        )
        .bind(min_date)
        .bind(max_date)
        .fetch_all(self.pool)
        .await?;
        let mut diary_map: HashMap<(Uuid, NaiveDate), DiaryCellRow> = HashMap::new();
        for d in diary_rows {
            diary_map.insert((d.user_id, d.entry_date), d);
        }

        let leave_rows = daylog_db::comparator::query_as::<_, LeaveCellRow>(
            daylog_db::comparator::SQL_COMPARATOR_09,
        )
        .bind(min_date)
        .bind(max_date)
        .fetch_all(self.pool)
        .await?;
        let mut leave_map: HashMap<(Uuid, NaiveDate), String> = HashMap::new();
        for l in leave_rows {
            leave_map.insert((l.user_id, l.leave_date), l.leave_type);
        }

        let act_counts = daylog_db::comparator::query_as::<_, ActivityCountRow>(
            daylog_db::comparator::SQL_COMPARATOR_10,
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
        let tb_rows = daylog_db::comparator::query_as::<_, TeamBranchRowDb>(
            daylog_db::comparator::SQL_COMPARATOR_11,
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
}
