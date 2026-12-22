use super::*;

pub struct SearchService<'a> {
    pub(super) pool: &'a PgPool,
}

impl<'a> SearchService<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub(super) async fn load_subject(&self, user_id: Uuid) -> Result<Subject, SearchError> {
        let status_str: Option<String> =
            daylog_db::search::query_scalar(daylog_db::search::SQL_SEARCH_01)
                .bind(user_id)
                .fetch_optional(self.pool)
                .await?;
        let Some(status_str) = status_str else {
            return Err(SearchError::Unauthorized);
        };
        let status = if status_str == "active" {
            UserStatus::Active
        } else {
            UserStatus::Inactive
        };

        let role_rows: Vec<(String, String, Option<Uuid>)> =
            daylog_db::search::query_as(daylog_db::search::SQL_SEARCH_02)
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

        let team_ids: Vec<Uuid> = daylog_db::search::query_scalar(daylog_db::search::SQL_SEARCH_03)
            .bind(user_id)
            .fetch_all(self.pool)
            .await?;

        let edge_rows =
            daylog_db::search::query_as::<_, ReportingEdgeRow>(daylog_db::search::SQL_SEARCH_04)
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

    /// Executes full-text search across diary entries (with comment & activity filters).
    /// RBAC filtering and draft privacy are enforced in SQL **before** `COUNT(*)`, pagination,
    /// and `ts_headline` snippet generation to guarantee zero leakage (FR-SRCH-001).
    pub async fn search(
        &self,
        actor_id: Uuid,
        query: SearchQuery,
    ) -> Result<SearchResponse, SearchError> {
        let subject = self.load_subject(actor_id).await?;
        if subject.status != UserStatus::Active {
            return Err(SearchError::AccessDenied(AccessDenied::forbidden(
                DenyReason::ActorInactive,
            )));
        }

        if !subject.roles.iter().any(|r| r.role != Role::Administrator) {
            return Err(SearchError::AccessDenied(AccessDenied::forbidden(
                DenyReason::AdminCannotReadDiaryContent,
            )));
        }

        let scope = compile_sql_rbac_scope(&subject);
        let page = query.page.max(1);
        let per_page = if query.per_page <= 0 {
            DEFAULT_PER_PAGE
        } else {
            query.per_page.clamp(1, MAX_PER_PAGE)
        };
        let offset = (page - 1) * per_page;

        let kw = query
            .keyword
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let tag_filter = query
            .tag
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        let source_filter = query
            .source_slug
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let total_count: i64 = daylog_db::search::query_scalar(daylog_db::search::SQL_SEARCH_05)
            .bind(scope.self_user_id)
            .bind(scope.allow_global)
            .bind(&scope.subordinate_ids)
            .bind(&scope.branch_ids)
            .bind(&scope.dept_ids)
            .bind(&scope.team_ids)
            .bind(query.employee_id)
            .bind(query.date_from)
            .bind(query.date_to)
            .bind(query.branch_id)
            .bind(query.dept_id)
            .bind(query.team_id)
            .bind(tag_filter.as_deref())
            .bind(source_filter)
            .bind(kw)
            .fetch_one(self.pool)
            .await?;

        let rows = daylog_db::search::query_as::<_, SearchHitRow>(daylog_db::search::SQL_SEARCH_06)
            .bind(scope.self_user_id)
            .bind(scope.allow_global)
            .bind(&scope.subordinate_ids)
            .bind(&scope.branch_ids)
            .bind(&scope.dept_ids)
            .bind(&scope.team_ids)
            .bind(query.employee_id)
            .bind(query.date_from)
            .bind(query.date_to)
            .bind(query.branch_id)
            .bind(query.dept_id)
            .bind(query.team_id)
            .bind(tag_filter.as_deref())
            .bind(source_filter)
            .bind(kw)
            .bind(per_page)
            .bind(offset)
            .fetch_all(self.pool)
            .await?;

        let hits = rows
            .into_iter()
            .map(|r| SearchHit {
                kind: "diary_entry".to_string(),
                id: r.id,
                user_id: r.user_id,
                entry_date: r.entry_date,
                snippet: r.snippet,
            })
            .collect();

        Ok(SearchResponse {
            total_count,
            page,
            per_page,
            hits,
        })
    }

    /// Returns daily/weekly history for `target_user_id` (default 7 days ending at `end_date`),
    /// always including empty dates with leave/holiday/weekend statuses (FR-SRCH-001).
    pub async fn get_history(
        &self,
        actor_id: Uuid,
        target_user_id: Uuid,
        end_date: NaiveDate,
        days: Option<i64>,
    ) -> Result<UserHistoryResponse, SearchError> {
        let target_meta: Option<(Option<Uuid>, Option<Uuid>)> =
            daylog_db::search::query_as(daylog_db::search::SQL_SEARCH_07)
                .bind(target_user_id)
                .fetch_optional(self.pool)
                .await?;
        let Some((branch_id, dept_id)) = target_meta else {
            return Err(SearchError::NotFound);
        };

        let target_teams: Vec<Uuid> =
            daylog_db::search::query_scalar(daylog_db::search::SQL_SEARCH_08)
                .bind(target_user_id)
                .fetch_all(self.pool)
                .await?;

        let subject = self.load_subject(actor_id).await?;
        let probe = DiaryResource {
            owner_id: target_user_id,
            owner_branch_id: branch_id,
            owner_dept_id: dept_id,
            owner_team_ids: target_teams.into_iter().collect(),
            status: DiaryStatus::Published,
        };
        authorize(
            &subject,
            Operation::ReadDiary,
            &ResourceTarget::Diary(probe),
        )?;

        let window = build_history_date_window(end_date, days.unwrap_or(DEFAULT_HISTORY_DAYS));
        let start_date = window[0];
        let last_date = window[window.len() - 1];

        let diary_rows =
            daylog_db::search::query_as::<_, DiaryDayRow>(daylog_db::search::SQL_SEARCH_09)
                .bind(target_user_id)
                .bind(start_date)
                .bind(last_date)
                .fetch_all(self.pool)
                .await?;
        let mut diary_map: HashMap<NaiveDate, DiaryDayRow> = HashMap::new();
        for d in diary_rows {
            diary_map.insert(d.entry_date, d);
        }

        let leave_rows =
            daylog_db::search::query_as::<_, LeaveDayRow>(daylog_db::search::SQL_SEARCH_10)
                .bind(target_user_id)
                .bind(start_date)
                .bind(last_date)
                .fetch_all(self.pool)
                .await?;
        let mut leave_map: HashMap<NaiveDate, String> = HashMap::new();
        for l in leave_rows {
            leave_map.insert(l.leave_date, l.leave_type);
        }

        let holidays: HashSet<NaiveDate> =
            daylog_db::search::query_scalar(daylog_db::search::SQL_SEARCH_11)
                .bind(start_date)
                .bind(last_date)
                .fetch_all(self.pool)
                .await?
                .into_iter()
                .collect();

        let act_rows =
            daylog_db::search::query_as::<_, ActivityDayCountRow>(daylog_db::search::SQL_SEARCH_12)
                .bind(target_user_id)
                .bind(start_date)
                .bind(last_date)
                .fetch_all(self.pool)
                .await?;
        let mut act_map: HashMap<NaiveDate, i64> = HashMap::new();
        for a in act_rows {
            act_map.insert(a.activity_date, a.cnt);
        }

        let mut items = Vec::with_capacity(window.len());
        for date in window {
            let activity_count = act_map.get(&date).copied().unwrap_or(0);
            let leave_type = leave_map.get(&date).cloned();
            let (status, diary_entry_id) = if let Some(d) = diary_map.get(&date) {
                match d.status.as_str() {
                    "published" | "locked" => ("filled".to_string(), Some(d.id)),
                    "draft" => {
                        let visible = if actor_id == target_user_id {
                            Some(d.id)
                        } else {
                            None
                        };
                        ("draft_private".to_string(), visible)
                    }
                    _ => ("missing".to_string(), None),
                }
            } else if leave_type.is_some() {
                ("on_leave".to_string(), None)
            } else if holidays.contains(&date) {
                ("holiday".to_string(), None)
            } else if matches!(date.weekday(), Weekday::Sat | Weekday::Sun) {
                ("unscheduled".to_string(), None)
            } else if activity_count > 0 {
                ("integration_only".to_string(), None)
            } else {
                ("missing".to_string(), None)
            };

            items.push(HistoryDayItem {
                date,
                status,
                diary_entry_id,
                activity_count,
                leave_type,
            });
        }

        Ok(UserHistoryResponse {
            user_id: target_user_id,
            days: items,
        })
    }
}
