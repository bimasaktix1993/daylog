-- Diary collaboration: department templates, attachments, tags, comments, reactions, and mention events
-- Reference: FR-DIARY-002, FR-DIARY-005, PRD Section 15.1 & Section 21

-- 1. diary_templates (per-department configurable templates)
CREATE TABLE diary_templates (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_unit_id UUID NOT NULL REFERENCES organizational_units(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    schema_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    is_default BOOLEAN NOT NULL DEFAULT FALSE,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_by UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX uq_diary_templates_default_per_unit
    ON diary_templates (org_unit_id)
    WHERE is_default = TRUE AND is_active = TRUE;

CREATE INDEX idx_diary_templates_org_unit_active
    ON diary_templates (org_unit_id, is_active);

CREATE TRIGGER trg_diary_templates_updated_at
    BEFORE UPDATE ON diary_templates
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 2. attachments (stored in object_store; max 10 MB per file, 25 MB per diary entry enforced in service)
CREATE TABLE attachments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    diary_entry_id UUID NOT NULL REFERENCES diary_entries(id) ON DELETE CASCADE,
    uploaded_by UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    file_name TEXT NOT NULL,
    file_key TEXT NOT NULL UNIQUE,
    mime_type TEXT NOT NULL,
    size_bytes BIGINT NOT NULL CHECK (size_bytes > 0 AND size_bytes <= 10485760),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_attachments_diary_entry_id
    ON attachments (diary_entry_id, created_at ASC);

-- 3. tags (normalized lowercase tags per diary entry)
CREATE TABLE tags (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    diary_entry_id UUID NOT NULL REFERENCES diary_entries(id) ON DELETE CASCADE,
    author_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    tag_name TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_tags_entry_name UNIQUE (diary_entry_id, tag_name)
);

CREATE INDEX idx_tags_tag_name ON tags (tag_name);

-- 4. comments (asynchronous collaboration on accessible diaries)
CREATE TABLE comments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    diary_entry_id UUID NOT NULL REFERENCES diary_entries(id) ON DELETE CASCADE,
    author_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    body TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_comments_diary_entry_id
    ON comments (diary_entry_id, created_at ASC);

CREATE TRIGGER trg_comments_updated_at
    BEFORE UPDATE ON comments
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 5. reactions (emoji reactions per diary entry, unique per user + emoji)
CREATE TABLE reactions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    diary_entry_id UUID NOT NULL REFERENCES diary_entries(id) ON DELETE CASCADE,
    author_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    emoji TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_reactions_entry_author_emoji UNIQUE (diary_entry_id, author_id, emoji)
);

CREATE INDEX idx_reactions_diary_entry_id
    ON reactions (diary_entry_id, created_at ASC);

-- 6. mention_notification_events (only emitted for mentioned users authorized to read the diary)
CREATE TABLE mention_notification_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    diary_entry_id UUID NOT NULL REFERENCES diary_entries(id) ON DELETE CASCADE,
    comment_id UUID REFERENCES comments(id) ON DELETE CASCADE,
    actor_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    mentioned_user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'sent', 'suppressed')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_mention_events_mentioned_user
    ON mention_notification_events (mentioned_user_id, status, created_at DESC);
