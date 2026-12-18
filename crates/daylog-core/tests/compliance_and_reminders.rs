use chrono::NaiveDate;
use daylog_core::compliance::{
    calculate_compliance, should_send_daily_reminder, DayClassification, DayComplianceInput,
    DiaryStatus, ReminderCheckInput, ReminderDecision,
};

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).expect("valid date")
}

#[test]
fn compliance_excludes_leave_holiday_and_unscheduled_and_separates_draft_and_integration_only() {
    let days = vec![
        // 1. Required workday, Published -> Compliant
        DayComplianceInput {
            date: date(2026, 12, 1),
            is_holiday: false,
            is_unscheduled: false,
            is_on_leave: false,
            is_status_unknown: false,
            diary_status: Some(DiaryStatus::Published),
            has_integration_activity: false,
        },
        // 2. Required workday, Locked -> Compliant
        DayComplianceInput {
            date: date(2026, 12, 2),
            is_holiday: false,
            is_unscheduled: false,
            is_on_leave: false,
            is_status_unknown: false,
            diary_status: Some(DiaryStatus::Locked),
            has_integration_activity: true,
        },
        // 3. Required workday, Draft -> NOT compliant (separated)
        DayComplianceInput {
            date: date(2026, 12, 3),
            is_holiday: false,
            is_unscheduled: false,
            is_on_leave: false,
            is_status_unknown: false,
            diary_status: Some(DiaryStatus::Draft),
            has_integration_activity: false,
        },
        // 4. Required workday, Integration activity only -> NOT compliant (BR-006)
        DayComplianceInput {
            date: date(2026, 12, 4),
            is_holiday: false,
            is_unscheduled: false,
            is_on_leave: false,
            is_status_unknown: false,
            diary_status: None,
            has_integration_activity: true,
        },
        // 5. Required workday, Missing -> NOT compliant
        DayComplianceInput {
            date: date(2026, 12, 5),
            is_holiday: false,
            is_unscheduled: false,
            is_on_leave: false,
            is_status_unknown: false,
            diary_status: None,
            has_integration_activity: false,
        },
        // 6. On leave -> excluded from denominator (BR-005)
        DayComplianceInput {
            date: date(2026, 12, 6),
            is_holiday: false,
            is_unscheduled: false,
            is_on_leave: true,
            is_status_unknown: false,
            diary_status: None,
            has_integration_activity: false,
        },
        // 7. Holiday -> excluded from denominator (BR-005)
        DayComplianceInput {
            date: date(2026, 12, 7),
            is_holiday: true,
            is_unscheduled: false,
            is_on_leave: false,
            is_status_unknown: false,
            diary_status: None,
            has_integration_activity: false,
        },
        // 8. Unscheduled (weekend/off) -> excluded from denominator (BR-005)
        DayComplianceInput {
            date: date(2026, 12, 8),
            is_holiday: false,
            is_unscheduled: true,
            is_on_leave: false,
            is_status_unknown: false,
            diary_status: None,
            has_integration_activity: false,
        },
        // 9. Unknown HRIS status -> separated, excluded from required denominator
        DayComplianceInput {
            date: date(2026, 12, 9),
            is_holiday: false,
            is_unscheduled: false,
            is_on_leave: false,
            is_status_unknown: true,
            diary_status: None,
            has_integration_activity: false,
        },
        // 10. On leave but still published diary (Edge Case #7) -> not penalized, not inflating denominator
        DayComplianceInput {
            date: date(2026, 12, 10),
            is_holiday: false,
            is_unscheduled: false,
            is_on_leave: true,
            is_status_unknown: false,
            diary_status: Some(DiaryStatus::Published),
            has_integration_activity: false,
        },
    ];

    let summary = calculate_compliance(&days);
    assert_eq!(summary.total_days, 10);
    assert_eq!(summary.required_workdays, 5); // days 1..=5
    assert_eq!(summary.compliant_days, 2); // days 1, 2
    assert_eq!(summary.draft_days, 1); // day 3
    assert_eq!(summary.integration_only_days, 1); // day 4
    assert_eq!(summary.missing_days, 1); // day 5
    assert_eq!(summary.on_leave_days, 1); // day 6
    assert_eq!(summary.holiday_days, 1); // day 7
    assert_eq!(summary.unscheduled_days, 1); // day 8
    assert_eq!(summary.unknown_status_days, 1); // day 9
    assert_eq!(summary.filled_while_excused_days, 1); // day 10
    assert_eq!(summary.compliance_rate_percent, Some(40.0));

    assert_eq!(
        summary.day_classifications[3].1,
        DayClassification::IntegrationOnly
    );
    assert_eq!(
        summary.day_classifications[9].1,
        DayClassification::FilledWhileExcused
    );
}

#[test]
fn compliance_returns_none_when_no_required_workdays() {
    let days = vec![
        DayComplianceInput {
            date: date(2026, 12, 25),
            is_holiday: true,
            is_unscheduled: false,
            is_on_leave: false,
            is_status_unknown: false,
            diary_status: None,
            has_integration_activity: false,
        },
        DayComplianceInput {
            date: date(2026, 12, 26),
            is_holiday: false,
            is_unscheduled: true,
            is_on_leave: false,
            is_status_unknown: false,
            diary_status: None,
            has_integration_activity: false,
        },
    ];

    let summary = calculate_compliance(&days);
    assert_eq!(summary.required_workdays, 0);
    assert_eq!(summary.compliance_rate_percent, None);
}

#[test]
fn daily_reminder_anti_spam_rules() {
    let base = ReminderCheckInput {
        diary_status: None,
        is_on_leave: false,
        is_holiday: false,
        is_unscheduled: false,
        local_hour: 16,
        work_start_hour: 8,
        work_end_hour: 17,
        user_reminders_enabled: true,
        org_mandatory_reminder: false,
    };

    assert_eq!(should_send_daily_reminder(&base), ReminderDecision::Send);

    // Draft still gets reminder during work hours
    assert_eq!(
        should_send_daily_reminder(&ReminderCheckInput {
            diary_status: Some(DiaryStatus::Draft),
            ..base.clone()
        }),
        ReminderDecision::Send
    );

    // Published or Locked skipped
    assert_eq!(
        should_send_daily_reminder(&ReminderCheckInput {
            diary_status: Some(DiaryStatus::Published),
            ..base.clone()
        }),
        ReminderDecision::SkipAlreadySubmitted
    );
    assert_eq!(
        should_send_daily_reminder(&ReminderCheckInput {
            diary_status: Some(DiaryStatus::Locked),
            ..base.clone()
        }),
        ReminderDecision::SkipAlreadySubmitted
    );

    // Leave, holiday, unscheduled skipped even when org mandatory is true
    assert_eq!(
        should_send_daily_reminder(&ReminderCheckInput {
            is_on_leave: true,
            org_mandatory_reminder: true,
            ..base.clone()
        }),
        ReminderDecision::SkipExcusedDay
    );
    assert_eq!(
        should_send_daily_reminder(&ReminderCheckInput {
            is_holiday: true,
            ..base.clone()
        }),
        ReminderDecision::SkipExcusedDay
    );
    assert_eq!(
        should_send_daily_reminder(&ReminderCheckInput {
            is_unscheduled: true,
            ..base.clone()
        }),
        ReminderDecision::SkipExcusedDay
    );

    // Outside working hours skipped
    assert_eq!(
        should_send_daily_reminder(&ReminderCheckInput {
            local_hour: 21,
            ..base.clone()
        }),
        ReminderDecision::SkipOutsideWorkHours
    );

    // Disabled by user preference unless org mandatory
    assert_eq!(
        should_send_daily_reminder(&ReminderCheckInput {
            user_reminders_enabled: false,
            org_mandatory_reminder: false,
            ..base.clone()
        }),
        ReminderDecision::SkipUserPreference
    );
    assert_eq!(
        should_send_daily_reminder(&ReminderCheckInput {
            user_reminders_enabled: false,
            org_mandatory_reminder: true,
            ..base
        }),
        ReminderDecision::Send
    );
}
