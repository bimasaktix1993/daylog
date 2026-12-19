-- AI generations log, citations, quota accounting, and summary cache
-- Reference: FR-AI-001, BR-011, US-03, PRD Section 16

CREATE TABLE ai_generations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    feature TEXT NOT NULL CHECK (
        feature IN (
            'writing_polish',
            'writing_four_sections',
            'writing_draft_from_activities',
            'summary_personal',
            'summary_team',
            'summary_comparator'
        )
    ),
    provider TEXT NOT NULL,
    model TEXT NOT NULL,
    prompt_tokens INTEGER NOT NULL DEFAULT 0 CHECK (prompt_tokens >= 0),
    completion_tokens INTEGER NOT NULL DEFAULT 0 CHECK (completion_tokens >= 0),
    redaction_count INTEGER NOT NULL DEFAULT 0 CHECK (redaction_count >= 0),
    ai_label TEXT NOT NULL DEFAULT 'Dihasilkan AI',
    citations JSONB NOT NULL DEFAULT '[]'::jsonb,
    cache_key TEXT,
    output_text TEXT,
    status TEXT NOT NULL CHECK (
        status IN ('succeeded', 'failed', 'unavailable', 'quota_exceeded')
    ),
    error_message TEXT,
    applied_by_user BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_ai_generations_user_created_at
    ON ai_generations (user_id, created_at DESC);

CREATE INDEX idx_ai_generations_cache_key
    ON ai_generations (cache_key, created_at DESC)
    WHERE cache_key IS NOT NULL AND status = 'succeeded';

CREATE TRIGGER trg_ai_generations_updated_at
    BEFORE UPDATE ON ai_generations
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
