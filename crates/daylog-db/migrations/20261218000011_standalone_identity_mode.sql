-- Identity Mode 3: Standalone Mode (FR-AUTH-003, PRD Section 6.3, 20.3)
-- Uses migration version 000011 to avoid colliding with PR #44 (000010).

CREATE TABLE IF NOT EXISTS standalone_invitations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email TEXT NOT NULL,
    full_name TEXT NOT NULL,
    role_code TEXT NOT NULL DEFAULT 'employee',
    branch_id UUID REFERENCES organizational_units(id) ON DELETE SET NULL,
    department_id UUID REFERENCES organizational_units(id) ON DELETE SET NULL,
    supervisor_id UUID REFERENCES users(id) ON DELETE SET NULL,
    invited_by UUID REFERENCES users(id) ON DELETE SET NULL,
    token_hash TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'accepted', 'revoked')),
    expires_at TIMESTAMPTZ NOT NULL,
    accepted_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_standalone_invitations_pending_email
    ON standalone_invitations (LOWER(email))
    WHERE status = 'pending';

CREATE TRIGGER trg_standalone_invitations_updated_at
    BEFORE UPDATE ON standalone_invitations
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE IF NOT EXISTS standalone_recovery_tokens (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    expires_at TIMESTAMPTZ NOT NULL,
    used_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_standalone_recovery_tokens_user_id
    ON standalone_recovery_tokens (user_id);
