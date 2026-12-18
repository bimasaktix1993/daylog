-- Diary entries and append-only version snapshots
-- Reference: FR-DIARY-001, FR-DIARY-003, FR-DIARY-004, BR-001..003, US-01, PRD Section 21

CREATE OR REPLACE FUNCTION prevent_diary_entry_versions_mutation()
RETURNS TRIGGER AS $$
BEGIN
    RAISE EXCEPTION 'diary_entry_versions is append-only and cannot be modified or deleted';
END;
$$ LANGUAGE plpgsql;

-- 1. diary_entries (unique per user_id + entry_date, optimistic locking via version)
CREATE TABLE diary_entries (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    entry_date DATE NOT NULL,
    content_html TEXT NOT NULL DEFAULT '',
    content_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'published', 'locked')),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    published_at TIMESTAMPTZ,
    locked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_diary_entries_user_date UNIQUE (user_id, entry_date)
);

CREATE INDEX idx_diary_entries_entry_date ON diary_entries (entry_date DESC);
CREATE INDEX idx_diary_entries_status_date ON diary_entries (status, entry_date);

CREATE TRIGGER trg_diary_entries_updated_at
    BEFORE UPDATE ON diary_entries
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 2. diary_entry_versions (append-only immutable snapshots on publish & post-publish edits)
CREATE TABLE diary_entry_versions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    diary_entry_id UUID NOT NULL REFERENCES diary_entries(id) ON DELETE CASCADE,
    version_number INTEGER NOT NULL CHECK (version_number >= 1),
    content_snapshot TEXT NOT NULL,
    content_json_snapshot JSONB NOT NULL DEFAULT '{}'::jsonb,
    edited_by UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    edit_reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_diary_entry_versions_entry_ver UNIQUE (diary_entry_id, version_number)
);

CREATE INDEX idx_diary_entry_versions_entry_id
    ON diary_entry_versions (diary_entry_id, version_number ASC);

CREATE TRIGGER trg_diary_entry_versions_immutable
    BEFORE UPDATE OR DELETE ON diary_entry_versions
    FOR EACH ROW EXECUTE FUNCTION prevent_diary_entry_versions_mutation();
