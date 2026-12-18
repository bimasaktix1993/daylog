use std::collections::{HashMap, HashSet, VecDeque};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    Member,
    Manager,
    Viewer,
    Administrator,
}

impl Role {
    /// Maps domain `Role` to `user_roles.role_code` in `daylog-db`.
    pub const fn as_db_code(self) -> &'static str {
        match self {
            Self::Member => "member",
            Self::Manager => "manager",
            Self::Viewer => "viewer",
            Self::Administrator => "admin",
        }
    }

    /// Parses `user_roles.role_code` from `daylog-db`.
    pub fn from_db_code(code: &str) -> Option<Self> {
        match code {
            "member" => Some(Self::Member),
            "manager" => Some(Self::Manager),
            "viewer" => Some(Self::Viewer),
            "admin" => Some(Self::Administrator),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataScope {
    Own,
    DirectTeam,
    AssignedTeams(HashSet<Uuid>),
    OrgHierarchy,
    Department(Uuid),
    Branch(Uuid),
    OrgWide,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScopeMappingError {
    #[error("unknown database scope_type: `{0}`")]
    UnknownScopeType(String),
    #[error("database scope_type `{0}` requires a non-null scope_target_id")]
    MissingTargetId(&'static str),
}

impl DataScope {
    /// Returns the corresponding `user_roles.scope_type` value in `daylog-db`.
    pub const fn db_scope_type(&self) -> &'static str {
        match self {
            Self::Own => "self",
            Self::DirectTeam | Self::AssignedTeams(_) => "team",
            Self::OrgHierarchy => "division",
            Self::Department(_) => "department",
            Self::Branch(_) => "branch",
            Self::OrgWide => "global",
        }
    }

    /// Converts a `(scope_type, scope_target_id)` pair stored in `daylog-db` `user_roles`
    /// into a domain `DataScope`.
    pub fn from_db_scope(
        scope_type: &str,
        scope_target_id: Option<Uuid>,
    ) -> Result<Self, ScopeMappingError> {
        match scope_type {
            "self" => Ok(Self::Own),
            "global" => Ok(Self::OrgWide),
            "branch" => scope_target_id
                .map(Self::Branch)
                .ok_or(ScopeMappingError::MissingTargetId("branch")),
            "department" => scope_target_id
                .map(Self::Department)
                .ok_or(ScopeMappingError::MissingTargetId("department")),
            "team" => match scope_target_id {
                Some(team_id) => {
                    let mut set = HashSet::with_capacity(1);
                    set.insert(team_id);
                    Ok(Self::AssignedTeams(set))
                }
                None => Ok(Self::DirectTeam),
            },
            "division" => Ok(Self::OrgHierarchy),
            other => Err(ScopeMappingError::UnknownScopeType(other.to_string())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleAssignment {
    pub role: Role,
    pub scope: DataScope,
    pub allow_comments: bool,
    pub allow_export: bool,
    pub allow_audit_log: bool,
}

impl RoleAssignment {
    pub fn new(role: Role, scope: DataScope) -> Self {
        Self {
            role,
            scope,
            allow_comments: false,
            allow_export: false,
            allow_audit_log: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UserStatus {
    Active,
    Inactive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiaryStatus {
    Draft,
    Published,
    Locked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Operation {
    ReadDiary,
    CreateDiary,
    UpdateDiary,
    DeleteDraftDiary,
    UnlockDiary,
    ArchiveDiaryRetention,
    CommentOrReactDiary,
    ExportDiary,
    ExportComplianceAggregate,
    UseAiWritingAssistant,
    UseAiSummaryAndQa,
    UseMcpRead,
    UseMcpWrite,
    ManageAiConfig,
    ManageMcpConfig,
    ManageIntegrations,
    ManageUsersAndTeams,
    ManageOwnTeam,
    ViewOwnDiaryVersions,
    ViewScopedDiaryVersions,
    ViewSystemAuditLogs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportingEdge {
    pub employee_id: Uuid,
    pub manager_id: Uuid,
    pub effective_from: DateTime<Utc>,
    pub effective_to: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct Subject {
    pub user_id: Uuid,
    pub status: UserStatus,
    pub roles: Vec<RoleAssignment>,
    pub active_team_ids: HashSet<Uuid>,
    pub team_peer_read_enabled: bool,
    pub active_subordinate_ids: HashSet<Uuid>,
}

#[derive(Debug, Clone)]
pub struct DiaryResource {
    pub owner_id: Uuid,
    pub owner_branch_id: Option<Uuid>,
    pub owner_dept_id: Option<Uuid>,
    pub owner_team_ids: HashSet<Uuid>,
    pub status: DiaryStatus,
}

#[derive(Debug, Clone)]
pub enum ResourceTarget {
    Diary(DiaryResource),
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DenyReason {
    ActorInactive,
    DraftIsPrivate,
    EntryLocked,
    EntryNotDraft,
    AdminCannotReadDiaryContent,
    OutOfScope,
    ForbiddenOperation,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("access denied (HTTP {status_code}): {reason:?}")]
pub struct AccessDenied {
    pub status_code: u16,
    pub reason: DenyReason,
}

impl AccessDenied {
    pub fn forbidden(reason: DenyReason) -> Self {
        Self {
            status_code: 403,
            reason,
        }
    }
}

/// Resolves all active direct and indirect subordinates for `manager_id` at timestamp `at`.
/// Enforces BR-009: new active edges grant access immediately; ended edges (`effective_to <= at`)
/// are excluded immediately.
pub fn resolve_active_subordinates(
    manager_id: Uuid,
    edges: &[ReportingEdge],
    at: DateTime<Utc>,
) -> HashSet<Uuid> {
    let mut adjacency: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for edge in edges {
        let is_active = edge.effective_from <= at
            && match edge.effective_to {
                None => true,
                Some(end) => end > at,
            };
        if is_active && edge.employee_id != edge.manager_id {
            adjacency
                .entry(edge.manager_id)
                .or_default()
                .push(edge.employee_id);
        }
    }

    let mut subordinates = HashSet::new();
    let mut queue = VecDeque::new();
    queue.push_back(manager_id);

    while let Some(current) = queue.pop_front() {
        if let Some(reports) = adjacency.get(&current) {
            for &emp_id in reports {
                if emp_id != manager_id && subordinates.insert(emp_id) {
                    queue.push_back(emp_id);
                }
            }
        }
    }

    subordinates
}

fn scope_matches_diary(subject: &Subject, scope: &DataScope, diary: &DiaryResource) -> bool {
    match scope {
        DataScope::Own => diary.owner_id == subject.user_id,
        DataScope::DirectTeam => {
            diary.owner_id == subject.user_id
                || subject.active_subordinate_ids.contains(&diary.owner_id)
                || !subject.active_team_ids.is_disjoint(&diary.owner_team_ids)
        }
        DataScope::AssignedTeams(assigned_teams) => {
            !assigned_teams.is_disjoint(&diary.owner_team_ids)
        }
        DataScope::OrgHierarchy => {
            diary.owner_id == subject.user_id
                || subject.active_subordinate_ids.contains(&diary.owner_id)
        }
        DataScope::Department(dept_id) => diary.owner_dept_id == Some(*dept_id),
        DataScope::Branch(branch_id) => diary.owner_branch_id == Some(*branch_id),
        DataScope::OrgWide => true,
    }
}

fn role_allows_operation(
    subject: &Subject,
    assignment: &RoleAssignment,
    operation: Operation,
    target: &ResourceTarget,
) -> bool {
    match (assignment.role, target) {
        (Role::Member, ResourceTarget::Diary(diary)) => {
            let is_own = diary.owner_id == subject.user_id;
            match operation {
                Operation::CreateDiary
                | Operation::UpdateDiary
                | Operation::DeleteDraftDiary
                | Operation::ExportDiary
                | Operation::UseAiWritingAssistant
                | Operation::UseAiSummaryAndQa
                | Operation::UseMcpRead
                | Operation::UseMcpWrite
                | Operation::ViewOwnDiaryVersions => is_own,
                Operation::ReadDiary | Operation::CommentOrReactDiary => {
                    if is_own {
                        true
                    } else if subject.team_peer_read_enabled {
                        match &assignment.scope {
                            DataScope::AssignedTeams(_) => {
                                scope_matches_diary(subject, &assignment.scope, diary)
                            }
                            _ => !subject.active_team_ids.is_disjoint(&diary.owner_team_ids),
                        }
                    } else {
                        false
                    }
                }
                _ => false,
            }
        }
        (Role::Manager, ResourceTarget::Diary(diary)) => {
            let is_own = diary.owner_id == subject.user_id;
            let in_manager_scope = scope_matches_diary(subject, &assignment.scope, diary);

            match operation {
                Operation::CreateDiary
                | Operation::UpdateDiary
                | Operation::DeleteDraftDiary
                | Operation::UseAiWritingAssistant
                | Operation::UseMcpWrite
                | Operation::ViewOwnDiaryVersions => is_own,
                Operation::ReadDiary
                | Operation::CommentOrReactDiary
                | Operation::ExportDiary
                | Operation::UseAiSummaryAndQa
                | Operation::UseMcpRead
                | Operation::ViewScopedDiaryVersions => in_manager_scope,
                _ => false,
            }
        }
        (Role::Manager, ResourceTarget::System) => matches!(operation, Operation::ManageOwnTeam),
        (Role::Viewer, ResourceTarget::Diary(diary)) => {
            let in_scope = scope_matches_diary(subject, &assignment.scope, diary);
            if !in_scope {
                return false;
            }
            match operation {
                Operation::ReadDiary | Operation::UseAiSummaryAndQa | Operation::UseMcpRead => true,
                Operation::CommentOrReactDiary => assignment.allow_comments,
                Operation::ExportDiary => assignment.allow_export,
                _ => false,
            }
        }
        (Role::Viewer, ResourceTarget::System) => {
            matches!(operation, Operation::ViewSystemAuditLogs) && assignment.allow_audit_log
        }
        (Role::Administrator, ResourceTarget::Diary(diary)) => {
            // Administrator NEVER gets automatic read/edit/comment/export/MCP-read access to diary content.
            // Only explicit operational metadata actions (unlock locked diary, retention archive).
            match operation {
                Operation::UnlockDiary => diary.status == DiaryStatus::Locked,
                Operation::ArchiveDiaryRetention => true,
                _ => false,
            }
        }
        (Role::Administrator, ResourceTarget::System) => matches!(
            operation,
            Operation::ArchiveDiaryRetention
                | Operation::ExportComplianceAggregate
                | Operation::ManageAiConfig
                | Operation::ManageMcpConfig
                | Operation::ManageIntegrations
                | Operation::ManageUsersAndTeams
                | Operation::ViewSystemAuditLogs
        ),
        _ => false,
    }
}

/// Evaluates RBAC + Data Access Scope with deny-by-default and least-privilege semantics.
pub fn authorize(
    subject: &Subject,
    operation: Operation,
    target: &ResourceTarget,
) -> Result<(), AccessDenied> {
    if subject.status != UserStatus::Active {
        return Err(AccessDenied::forbidden(DenyReason::ActorInactive));
    }

    if subject.roles.is_empty() {
        return Err(AccessDenied::forbidden(DenyReason::ForbiddenOperation));
    }

    if let ResourceTarget::Diary(diary) = target {
        if diary.status == DiaryStatus::Draft && diary.owner_id != subject.user_id {
            return Err(AccessDenied::forbidden(DenyReason::DraftIsPrivate));
        }
        if operation == Operation::UpdateDiary && diary.status == DiaryStatus::Locked {
            return Err(AccessDenied::forbidden(DenyReason::EntryLocked));
        }
        if operation == Operation::DeleteDraftDiary && diary.status != DiaryStatus::Draft {
            return Err(AccessDenied::forbidden(DenyReason::EntryNotDraft));
        }
    }

    for assignment in &subject.roles {
        if role_allows_operation(subject, assignment, operation, target) {
            return Ok(());
        }
    }

    if let ResourceTarget::Diary(_) = target {
        let has_admin = subject.roles.iter().any(|r| r.role == Role::Administrator);
        let is_diary_content_op = matches!(
            operation,
            Operation::ReadDiary
                | Operation::CommentOrReactDiary
                | Operation::ExportDiary
                | Operation::UseAiSummaryAndQa
                | Operation::UseMcpRead
        );
        if has_admin && is_diary_content_op {
            return Err(AccessDenied::forbidden(
                DenyReason::AdminCannotReadDiaryContent,
            ));
        }
        return Err(AccessDenied::forbidden(DenyReason::OutOfScope));
    }

    Err(AccessDenied::forbidden(DenyReason::ForbiddenOperation))
}
