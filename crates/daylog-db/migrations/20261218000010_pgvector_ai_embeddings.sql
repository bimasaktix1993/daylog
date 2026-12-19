-- Phase 2: Optional pgvector embeddings metadata for AI Q&A semantic retrieval (FR-AI-002)
-- Uses a separate table so core diary writes remain unaffected if pgvector is not enabled.

CREATE TABLE IF NOT EXISTS diary_embedding_chunks (
    id UUID PRIMARY KEY,
    diary_entry_id UUID NOT NULL REFERENCES diary_entries(id) ON DELETE CASCADE,
    owner_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    entry_date DATE NOT NULL,
    chunk_text TEXT NOT NULL,
    model_name TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_diary_embedding_chunks_owner_date
    ON diary_embedding_chunks (owner_id, entry_date DESC);

CREATE INDEX IF NOT EXISTS idx_diary_embedding_chunks_entry
    ON diary_embedding_chunks (diary_entry_id);
