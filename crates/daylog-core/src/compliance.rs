use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiaryStatus {
    Draft,
    Published,
    Locked,
}

impl DiaryStatus {
    pub fn from_db(status: &str) -> Option<Self> {
        match status {
            "draft" => Some(Self::Draft),
            "published" => Some(Self::Published),
            "locked" => Some(Self::Locked),
            _ => None,
        }
    }

    pub fn is_submitted(self) -> bool {
        matches!(self, Self::Published | Self::Locked)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayComplianceInput {
    pub date: NaiveDate,
    pub is_holiday: bool,
    pub is_unscheduled: bool,
    pub is_on_leave: bool,
    pub is_status_unknown: bool,
    pub diary_status: Option<DiaryStatus>,
    pub has_integration_activity: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DayClassification {
    Compliant,
    Missing,
    Draft,
    IntegrationOnly,
    OnLeave,
    Holiday,
    Unscheduled,
    Unknown,
    FilledWhileExcused,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComplianceSummary {
    pub total_days: usize,
    pub required_workdays: usize,
    pub compliant_days: usize,
    pub missing_days: usize,
    pub draft_days: usize,
    pub integration_only_days: usize,
    pub on_leave_days: usize,
    pub holiday_days: usize,
    pub unscheduled_days: usize,
    pub unknown_status_days: usize,
    pub filled_while_excused_days: usize,
    /// Explicit PRD 9.5 formula: (compliant_days / required_workdays) * 100.0.
    /// `None` when `required_workdays == 0`.
    pub compliance_rate_percent: Option<f64>,
    pub day_classifications: Vec<(NaiveDate, DayClassification)>,
}

/// Calculates fair compliance strictly following PRD Section 9.5, BR-005, and BR-006:
/// - Excludes Leave, Holiday, Unscheduled, and Unknown HRIS status days from the denominator.
/// - Separates Draft and Integration-Only days without counting them as compliant.
/// - Records voluntary diaries submitted on leave/holiday/off days separately (`FilledWhileExcused`)
///   so they neither trigger penalties nor inflate the required denominator.
/// - Intentionally contains NO word-count or activity-count productivity ranking fields.
pub fn calculate_compliance(days: &[DayComplianceInput]) -> ComplianceSummary {
    let mut required_workdays = 0usize;
    let mut compliant_days = 0usize;
    let mut missing_days = 0usize;
    let mut draft_days = 0usize;
    let mut integration_only_days = 0usize;
    let mut on_leave_days = 0usize;
    let mut holiday_days = 0usize;
    let mut unscheduled_days = 0usize;
    let mut unknown_status_days = 0usize;
    let mut filled_while_excused_days = 0usize;
    let mut day_classifications = Vec::with_capacity(days.len());

    for day in days {
        let is_submitted = day.diary_status.is_some_and(DiaryStatus::is_submitted);
        let is_excused = day.is_on_leave || day.is_holiday || day.is_unscheduled;

        let classification = if day.is_status_unknown {
            unknown_status_days += 1;
            DayClassification::Unknown
        } else if is_excused {
            if is_submitted {
                filled_while_excused_days += 1;
                DayClassification::FilledWhileExcused
            } else if day.is_on_leave {
                on_leave_days += 1;
                DayClassification::OnLeave
            } else if day.is_holiday {
                holiday_days += 1;
                DayClassification::Holiday
            } else {
                unscheduled_days += 1;
                DayClassification::Unscheduled
            }
        } else {
            required_workdays += 1;
            if is_submitted {
                compliant_days += 1;
                DayClassification::Compliant
            } else if day.diary_status == Some(DiaryStatus::Draft) {
                draft_days += 1;
                DayClassification::Draft
            } else if day.has_integration_activity {
                integration_only_days += 1;
                DayClassification::IntegrationOnly
            } else {
                missing_days += 1;
                DayClassification::Missing
            }
        };

        day_classifications.push((day.date, classification));
    }

    let compliance_rate_percent = if required_workdays == 0 {
        None
    } else {
        let raw = (compliant_days as f64 / required_workdays as f64) * 100.0;
        Some((raw * 100.0).round() / 100.0)
    };

    ComplianceSummary {
        total_days: days.len(),
        required_workdays,
        compliant_days,
        missing_days,
        draft_days,
        integration_only_days,
        on_leave_days,
        holiday_days,
        unscheduled_days,
        unknown_status_days,
        filled_while_excused_days,
        compliance_rate_percent,
        day_classifications,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderCheckInput {
    pub diary_status: Option<DiaryStatus>,
    pub is_on_leave: bool,
    pub is_holiday: bool,
    pub is_unscheduled: bool,
    pub local_hour: u8,
    pub work_start_hour: u8,
    pub work_end_hour: u8,
    pub user_reminders_enabled: bool,
    pub org_mandatory_reminder: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReminderDecision {
    Send,
    SkipAlreadySubmitted,
    SkipExcusedDay,
    SkipOutsideWorkHours,
    SkipUserPreference,
}

/// Evaluates anti-spam & work-context rules for daily diary reminders (PRD Section 9.6, BR-005).
pub fn should_send_daily_reminder(input: &ReminderCheckInput) -> ReminderDecision {
    if input.diary_status.is_some_and(DiaryStatus::is_submitted) {
        return ReminderDecision::SkipAlreadySubmitted;
    }

    if input.is_on_leave || input.is_holiday || input.is_unscheduled {
        return ReminderDecision::SkipExcusedDay;
    }

    if input.local_hour < input.work_start_hour || input.local_hour >= input.work_end_hour {
        return ReminderDecision::SkipOutsideWorkHours;
    }

    if !input.user_reminders_enabled && !input.org_mandatory_reminder {
        return ReminderDecision::SkipUserPreference;
    }

    ReminderDecision::Send
}
