-- Work calendars, leave records, presence records, and Nusawork sync run logs
-- Reference: FR-ORG-001, FR-ORG-002, BR-005, BR-009, BR-010, PRD Section 20.1 & 21

-- 1. work_calendars (holidays & workdays)
CREATE TABLE work_calendars (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    calendar_date DATE NOT NULL,
    is_holiday BOOLEAN NOT NULL DEFAULT FALSE,
    is_workday BOOLEAN NOT NULL DEFAULT TRUE,
    label TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_work_calendars_date UNIQUE (calendar_date)
);

CREATE TRIGGER trg_work_calendars_updated_at
    BEFORE UPDATE ON work_calendars
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 2. leave_records (synced from Nusawork / admin)
CREATE TABLE leave_records (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    leave_date DATE NOT NULL,
    leave_type TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'approved',
    source TEXT NOT NULL DEFAULT 'nusawork',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_leave_records_user_date_type UNIQUE (user_id, leave_date, leave_type)
);

CREATE INDEX idx_leave_records_user_date ON leave_records (user_id, leave_date);

CREATE TRIGGER trg_leave_records_updated_at
    BEFORE UPDATE ON leave_records
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 3. presence_records (synced from Nusawork attendance)
CREATE TABLE presence_records (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    presence_date DATE NOT NULL,
    presence_status TEXT NOT NULL,
    check_in_at TIMESTAMPTZ,
    check_out_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_presence_records_user_date UNIQUE (user_id, presence_date)
);

CREATE INDEX idx_presence_records_user_date ON presence_records (user_id, presence_date);

CREATE TRIGGER trg_presence_records_updated_at
    BEFORE UPDATE ON presence_records
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 4. nusawork_sync_runs (audit & degraded-mode visibility for Edge Case #15)
CREATE TABLE nusawork_sync_runs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    trigger_kind TEXT NOT NULL CHECK (trigger_kind IN ('scheduled', 'manual')),
    status TEXT NOT NULL CHECK (status IN ('succeeded', 'degraded', 'failed')),
    employees_synced INTEGER NOT NULL DEFAULT 0,
    employees_deactivated INTEGER NOT NULL DEFAULT 0,
    leaves_synced INTEGER NOT NULL DEFAULT 0,
    presences_synced INTEGER NOT NULL DEFAULT 0,
    error_summary TEXT,
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    finished_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_nusawork_sync_runs_started_at ON nusawork_sync_runs (started_at DESC);

CREATE TRIGGER trg_nusawork_sync_runs_updated_at
    BEFORE UPDATE ON nusawork_sync_runs
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
