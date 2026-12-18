-- Data Integration API: integration_sources, external_identity_mappings, activity_items, integration_events
-- Reference: FR-INT-001, FR-INT-003, BR-006..008, US-04, PRD Section 19 & Section 21

-- 1. integration_sources (machine-to-machine connectors with API key / OAuth / HMAC secrets)
CREATE TABLE integration_sources (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    slug TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    auth_type TEXT NOT NULL DEFAULT 'api_key'
        CHECK (auth_type IN ('api_key', 'oauth_client_credentials', 'webhook_hmac')),
    api_key_hash TEXT,
    previous_api_key_hash TEXT,
    oauth_client_id TEXT,
    webhook_secret TEXT,
    status TEXT NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'disabled')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TRIGGER trg_integration_sources_updated_at
    BEFORE UPDATE ON integration_sources
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 2. external_identity_mappings (external_user_id -> internal user_id per source)
CREATE TABLE external_identity_mappings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    integration_source_id UUID NOT NULL REFERENCES integration_sources(id) ON DELETE CASCADE,
    external_user_id TEXT NOT NULL,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_external_identity_source_ext_user
        UNIQUE (integration_source_id, external_user_id)
);

CREATE INDEX idx_external_identity_mappings_user_id
    ON external_identity_mappings (user_id);

CREATE TRIGGER trg_external_identity_mappings_updated_at
    BEFORE UPDATE ON external_identity_mappings
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 3. activity_items (stored separately from diary_entries; supports Team/Branch Activity without fake users)
CREATE TABLE activity_items (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    integration_source_id UUID NOT NULL REFERENCES integration_sources(id) ON DELETE CASCADE,
    external_id TEXT NOT NULL,
    user_id UUID REFERENCES users(id) ON DELETE SET NULL,
    team_id UUID REFERENCES teams(id) ON DELETE SET NULL,
    branch_id UUID REFERENCES organizational_units(id) ON DELETE SET NULL,
    activity_type TEXT NOT NULL,
    title TEXT NOT NULL,
    description TEXT,
    activity_date DATE NOT NULL,
    activity_timestamp TIMESTAMPTZ NOT NULL,
    received_timestamp TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    source_url TEXT,
    status TEXT NOT NULL DEFAULT 'completed',
    is_hidden_by_user BOOLEAN NOT NULL DEFAULT FALSE,
    user_note TEXT,
    is_late BOOLEAN NOT NULL DEFAULT FALSE,
    is_deleted BOOLEAN NOT NULL DEFAULT FALSE,
    source_updated_at TIMESTAMPTZ NOT NULL,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_activity_items_source_external_id
        UNIQUE (integration_source_id, external_id)
);

CREATE INDEX idx_activity_items_user_date
    ON activity_items (user_id, activity_date DESC);
CREATE INDEX idx_activity_items_team_branch_date
    ON activity_items (team_id, branch_id, activity_date DESC);

CREATE TRIGGER trg_activity_items_updated_at
    BEFORE UPDATE ON activity_items
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 4. integration_events (ingestion log, idempotency keys, Admin Review Queue & Replay)
CREATE TABLE integration_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    batch_id TEXT NOT NULL,
    integration_source_id UUID NOT NULL REFERENCES integration_sources(id) ON DELETE CASCADE,
    idempotency_key TEXT,
    external_id TEXT,
    event_type TEXT NOT NULL,
    payload JSONB NOT NULL,
    payload_status TEXT NOT NULL
        CHECK (payload_status IN ('processed', 'queued_for_mapping', 'failed', 'replayed', 'duplicate')),
    error_message TEXT,
    retry_count INTEGER NOT NULL DEFAULT 0 CHECK (retry_count >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX uq_integration_events_source_idempotency_key
    ON integration_events (integration_source_id, idempotency_key)
    WHERE idempotency_key IS NOT NULL;

CREATE INDEX idx_integration_events_queue
    ON integration_events (integration_source_id, payload_status, created_at DESC);

CREATE TRIGGER trg_integration_events_updated_at
    BEFORE UPDATE ON integration_events
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
