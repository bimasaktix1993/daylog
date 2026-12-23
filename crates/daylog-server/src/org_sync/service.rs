use super::*;
use daylog_db::org::{OrgRepository, SyncRunRecord, SyncedUser};

pub struct NusaworkSyncService<'a> {
    pub(super) pool: &'a PgPool,
    session_store: &'a PostgresStore,
}

impl<'a> NusaworkSyncService<'a> {
    pub fn new(pool: &'a PgPool, session_store: &'a PostgresStore) -> Self {
        Self {
            pool,
            session_store,
        }
    }

    fn repo(&self) -> OrgRepository {
        OrgRepository::new(self.pool.clone())
    }

    pub(super) async fn upsert_unit(
        &self,
        unit_type: &str,
        external_id: &str,
        name: &str,
    ) -> Result<Uuid, OrgSyncError> {
        let id = self
            .repo()
            .upsert_unit(unit_type, external_id, name)
            .await?;
        Ok(id)
    }

    pub(super) async fn record_sync_run(
        &self,
        trigger: SyncTriggerKind,
        report: &SyncReport,
    ) -> Result<(), OrgSyncError> {
        let status_str = match report.status {
            SyncStatus::Succeeded => "succeeded",
            SyncStatus::Degraded => "degraded",
            SyncStatus::Failed => "failed",
        };
        self.repo()
            .record_sync_run(&SyncRunRecord {
                trigger_kind: trigger.as_str(),
                status: status_str,
                employees_synced: report.employees_synced,
                employees_deactivated: report.employees_deactivated,
                leaves_synced: report.leaves_synced,
                presences_synced: report.presences_synced,
                error_summary: report.error_summary.as_deref(),
            })
            .await?;
        Ok(())
    }

    pub async fn sync_once<C: NusaworkConnector>(
        &self,
        connector: &C,
        trigger: SyncTriggerKind,
    ) -> Result<SyncReport, OrgSyncError> {
        let snapshot = match connector.fetch_snapshot().await {
            Ok(snap) => snap,
            Err(err) => {
                // Edge Case #15: graceful degradation — keep local cached data intact.
                let report = SyncReport {
                    status: SyncStatus::Degraded,
                    using_cached_data: true,
                    employees_synced: 0,
                    employees_deactivated: 0,
                    leaves_synced: 0,
                    presences_synced: 0,
                    error_summary: Some(err.to_string()),
                };
                self.record_sync_run(trigger, &report).await?;
                return Ok(report);
            }
        };

        let mut ext_to_user_id: HashMap<String, Uuid> = HashMap::new();
        let mut employees_synced = 0i32;
        let mut employees_deactivated = 0i32;

        // Preload existing nusawork external_id mappings so incremental syncs can resolve managers/leaves.
        let repo = self.repo();
        let existing_mappings: Vec<(String, Uuid)> = repo.nusawork_identity_mappings().await?;
        for (ext_id, uid) in existing_mappings {
            ext_to_user_id.insert(ext_id, uid);
        }

        let auth_service = AuthService::new(self.pool, self.session_store, AuthPolicy::default());

        for emp in &snapshot.employees {
            let branch_id = match (&emp.branch_external_id, &emp.branch_name) {
                (Some(ext), Some(name)) => Some(self.upsert_unit("branch", ext, name).await?),
                _ => None,
            };
            let dept_id = match (&emp.department_external_id, &emp.department_name) {
                (Some(ext), Some(name)) => Some(self.upsert_unit("department", ext, name).await?),
                _ => None,
            };

            let normalized_status = if emp.status.eq_ignore_ascii_case("active") {
                "active"
            } else {
                "inactive"
            };
            let tz = emp.timezone.as_deref().unwrap_or("Asia/Jakarta");

            let email = emp.email.to_ascii_lowercase();
            let synced_user = SyncedUser {
                nik: &emp.nik,
                email: &email,
                full_name: &emp.full_name,
                job_title: emp.job_title.as_deref(),
                timezone: tz,
                primary_branch_id: branch_id,
                primary_dept_id: dept_id,
            };

            let user_id = if let Some(&existing_uid) = ext_to_user_id.get(&emp.external_id) {
                repo.update_synced_user(existing_uid, &synced_user).await?;
                existing_uid
            } else {
                let uid = repo
                    .upsert_synced_user(&synced_user, normalized_status)
                    .await?;

                repo.link_nusawork_identity(uid, &emp.external_id).await?;

                ext_to_user_id.insert(emp.external_id.clone(), uid);
                uid
            };

            if normalized_status == "inactive" {
                auth_service.deactivate_user(user_id).await?;
                employees_deactivated += 1;
            } else {
                repo.activate_user(user_id).await?;
            }

            employees_synced += 1;
        }

        // Sync reporting relationships (BR-009: close old manager link, open new one)
        for emp in &snapshot.employees {
            let Some(&employee_id) = ext_to_user_id.get(&emp.external_id) else {
                continue;
            };
            let new_manager_id = emp
                .manager_external_id
                .as_ref()
                .and_then(|mgr_ext| ext_to_user_id.get(mgr_ext).copied())
                .filter(|&mgr_id| mgr_id != employee_id);

            let current_active: Option<(Uuid, Uuid)> =
                repo.current_direct_manager_link(employee_id).await?;

            match (current_active, new_manager_id) {
                (Some((_, cur_mgr)), Some(new_mgr)) if cur_mgr == new_mgr => {}
                (Some((rel_id, _)), Some(new_mgr)) => {
                    repo.close_reporting_relationship(rel_id).await?;
                    repo.open_direct_manager_link(employee_id, new_mgr).await?;
                }
                (Some((rel_id, _)), None) => {
                    repo.close_reporting_relationship(rel_id).await?;
                }
                (None, Some(new_mgr)) => {
                    repo.open_direct_manager_link(employee_id, new_mgr).await?;
                }
                (None, None) => {}
            }
        }

        // Sync leave_records
        let mut leaves_synced = 0i32;
        for leave in &snapshot.leaves {
            if let Some(&user_id) = ext_to_user_id.get(&leave.employee_external_id) {
                repo.upsert_leave_record(
                    user_id,
                    leave.leave_date,
                    &leave.leave_type,
                    &leave.status,
                )
                .await?;
                leaves_synced += 1;
            }
        }

        // Sync presence_records
        let mut presences_synced = 0i32;
        for presence in &snapshot.presences {
            if let Some(&user_id) = ext_to_user_id.get(&presence.employee_external_id) {
                repo.upsert_presence_record(
                    user_id,
                    presence.presence_date,
                    &presence.presence_status,
                    presence.check_in_at,
                    presence.check_out_at,
                )
                .await?;
                presences_synced += 1;
            }
        }

        let report = SyncReport {
            status: SyncStatus::Succeeded,
            using_cached_data: false,
            employees_synced,
            employees_deactivated,
            leaves_synced,
            presences_synced,
            error_summary: None,
        };
        self.record_sync_run(trigger, &report).await?;
        Ok(report)
    }
}

pub struct OrgManagementService<'a> {
    pub(super) pool: &'a PgPool,
}

impl<'a> OrgManagementService<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    fn repo(&self) -> OrgRepository {
        OrgRepository::new(self.pool.clone())
    }

    pub async fn create_team(
        &self,
        name: &str,
        slug: &str,
        description: Option<&str>,
    ) -> Result<Team, OrgSyncError> {
        let team = self.repo().create_team(name, slug, description).await?;
        Ok(team)
    }

    pub async fn update_team(
        &self,
        team_id: Uuid,
        name: &str,
        description: Option<&str>,
    ) -> Result<Team, OrgSyncError> {
        let team = self.repo().update_team(team_id, name, description).await?;
        Ok(team)
    }

    pub async fn archive_team(&self, team_id: Uuid) -> Result<Team, OrgSyncError> {
        let team = self.repo().archive_team(team_id).await?;
        Ok(team)
    }

    pub async fn add_team_member(
        &self,
        team_id: Uuid,
        user_id: Uuid,
        team_role: &str,
    ) -> Result<TeamMembership, OrgSyncError> {
        let membership = self
            .repo()
            .add_team_member(team_id, user_id, team_role)
            .await?;
        Ok(membership)
    }

    pub async fn remove_team_member(
        &self,
        team_id: Uuid,
        user_id: Uuid,
    ) -> Result<(), OrgSyncError> {
        self.repo().remove_team_member(team_id, user_id).await?;
        Ok(())
    }

    pub async fn list_user_teams(&self, user_id: Uuid) -> Result<Vec<Team>, OrgSyncError> {
        let teams = self.repo().list_user_active_teams(user_id).await?;
        Ok(teams)
    }

    pub async fn create_delegation(
        &self,
        employee_id: Uuid,
        delegate_manager_id: Uuid,
        effective_from: DateTime<Utc>,
        effective_to: DateTime<Utc>,
    ) -> Result<ReportingRelationship, OrgSyncError> {
        if effective_to <= effective_from || employee_id == delegate_manager_id {
            return Err(OrgSyncError::InvalidDateRange);
        }

        let rel = self
            .repo()
            .create_delegation(
                employee_id,
                delegate_manager_id,
                effective_from,
                effective_to,
            )
            .await?;
        Ok(rel)
    }

    pub async fn list_active_subordinates_at(
        &self,
        manager_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, OrgSyncError> {
        let ids = self
            .repo()
            .active_subordinate_ids_at(manager_id, at)
            .await?;
        Ok(ids)
    }

    pub async fn upsert_work_calendar_day(
        &self,
        calendar_date: NaiveDate,
        is_holiday: bool,
        is_workday: bool,
        label: Option<&str>,
    ) -> Result<WorkCalendarDay, OrgSyncError> {
        let day = self
            .repo()
            .upsert_work_calendar_day(calendar_date, is_holiday, is_workday, label)
            .await?;
        Ok(day)
    }

    pub async fn list_work_calendar_range(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<WorkCalendarDay>, OrgSyncError> {
        let days = self.repo().work_calendar_range(from, to).await?;
        Ok(days)
    }
}
