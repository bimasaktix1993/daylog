-- In-App notifications, SMTP email delivery tracking, and per-user preferences
-- Reference: FR-NOTIF-001, BR-005, PRD Section 9.6

CREATE TABLE notifications (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    notification_type TEXT NOT NULL CHECK (
        notification_type IN (
            'daily_reminder',
            'draft_reminder',
            'lock_deadline_h1',
            'comment',
            'mention',
            'integration_failure'
        )
    ),
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    reference_type TEXT,
    reference_id UUID,
    channel TEXT NOT NULL DEFAULT 'in_app' CHECK (channel IN ('in_app', 'email')),
    email_status TEXT NOT NULL DEFAULT 'not_applicable' CHECK (
        email_status IN ('not_applicable', 'pending', 'sent', 'failed', 'skipped')
    ),
    is_read BOOLEAN NOT NULL DEFAULT FALSE,
    read_at TIMESTAMPTZ,
    sent_at TIMESTAMPTZ,
    dedupe_key TEXT,
    error_message TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX uq_notifications_dedupe_key
    ON notifications (dedupe_key)
    WHERE dedupe_key IS NOT NULL;

CREATE INDEX idx_notifications_user_unread
    ON notifications (user_id, is_read, created_at DESC);

CREATE INDEX idx_notifications_email_pending
    ON notifications (email_status, created_at ASC)
    WHERE email_status = 'pending';

CREATE TRIGGER trg_notifications_updated_at
    BEFORE UPDATE ON notifications
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE notification_preferences (
    user_id UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    daily_reminder_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    draft_reminder_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    comment_mention_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    email_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    work_start_hour SMALLINT NOT NULL DEFAULT 8 CHECK (work_start_hour BETWEEN 0 AND 23),
    work_end_hour SMALLINT NOT NULL DEFAULT 17 CHECK (work_end_hour BETWEEN 1 AND 24),
    timezone TEXT NOT NULL DEFAULT 'Asia/Jakarta',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT chk_notification_work_hours CHECK (work_start_hour < work_end_hour)
);

CREATE TRIGGER trg_notification_preferences_updated_at
    BEFORE UPDATE ON notification_preferences
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
