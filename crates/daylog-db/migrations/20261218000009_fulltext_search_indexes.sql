-- Full-text search GIN indexes for diary entries, comments, and activity items
-- Reference: FR-SRCH-001, PRD Section 9.4

CREATE INDEX idx_diary_entries_fts
    ON diary_entries
    USING GIN (to_tsvector('simple', COALESCE(content_html, '')));

CREATE INDEX idx_comments_fts
    ON comments
    USING GIN (to_tsvector('simple', COALESCE(body, '')));

CREATE INDEX idx_activity_items_fts
    ON activity_items
    USING GIN (to_tsvector('simple', COALESCE(title, '') || ' ' || COALESCE(description, '')));
