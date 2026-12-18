-- Daylog Initial Foundation Schema (PRD Section 21, FR-ADMIN-001)
-- Single-tenant per installation (no tenant_id), plural snake_case tables,
-- internal UUID surrogate keys, and created_at / updated_at timestamps.

CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- Trigger helper to automatically maintain updated_at on row updates.
CREATE OR REPLACE FUNCTION set_updated_at()
RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = NOW();
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

-- Trigger helper to enforce append-only immutability on audit_logs.
CREATE OR REPLACE FUNCTION prevent_audit_logs_mutation()
RETURNS TRIGGER AS $$
BEGIN
    RAISE EXCEPTION 'audit_logs is append-only and cannot be modified or deleted';
END;
$$ LANGUAGE plpgsql;

-- 1. installation_settings (FR-ADMIN-001, single-tenant global configuration)
CREATE TABLE installation_settings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    singleton_key BOOLEAN NOT NULL DEFAULT TRUE CHECK (singleton_key = TRUE),
    organization_name TEXT NOT NULL,
    default_timezone TEXT NOT NULL DEFAULT 'Asia/Jakarta',
    identity_mode TEXT NOT NULL DEFAULT 'nusawork'
        CHECK (identity_mode IN ('nusawork', 'external_idp', 'standalone')),
    google_sso_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    google_allowed_domains TEXT[] NOT NULL DEFAULT '{}',
    local_auth_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    edit_lock_hours_after_day_end INTEGER NOT NULL DEFAULT 24
        CHECK (edit_lock_hours_after_day_end >= 0),
    work_days SMALLINT[] NOT NULL DEFAULT ARRAY[1, 2, 3, 4, 5],
    diary_retention_days INTEGER NOT NULL DEFAULT 1825
        CHECK (diary_retention_days > 0),
    audit_log_retention_days INTEGER NOT NULL DEFAULT 1095
        CHECK (audit_log_retention_days >= 730),
    ai_daily_quota_per_user INTEGER NOT NULL DEFAULT 20
        CHECK (ai_daily_quota_per_user >= 0),
    settings_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_installation_settings_singleton UNIQUE (singleton_key)
);

CREATE TRIGGER trg_installation_settings_updated_at
    BEFORE UPDATE ON installation_settings
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 2. organizational_units (branches, departments, divisions)
CREATE TABLE organizational_units (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    external_id TEXT,
    type TEXT NOT NULL CHECK (type IN ('branch', 'department', 'division')),
    name TEXT NOT NULL,
    parent_unit_id UUID REFERENCES organizational_units(id) ON DELETE SET NULL,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_organizational_units_type_external_id UNIQUE (type, external_id)
);

CREATE INDEX idx_organizational_units_parent_unit_id
    ON organizational_units (parent_unit_id);
CREATE INDEX idx_organizational_units_type_status
    ON organizational_units (type, status);

CREATE TRIGGER trg_organizational_units_updated_at
    BEFORE UPDATE ON organizational_units
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 3. users (permanent internal employee identities; soft-deactivated, never hard-deleted)
CREATE TABLE users (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    nik TEXT NOT NULL,
    email TEXT NOT NULL,
    full_name TEXT NOT NULL,
    job_title TEXT,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'inactive')),
    timezone TEXT NOT NULL DEFAULT 'Asia/Jakarta',
    primary_branch_id UUID REFERENCES organizational_units(id) ON DELETE SET NULL,
    primary_dept_id UUID REFERENCES organizational_units(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_users_nik UNIQUE (nik),
    CONSTRAINT uq_users_email UNIQUE (email)
);

CREATE INDEX idx_users_status ON users (status);
CREATE INDEX idx_users_primary_branch_id ON users (primary_branch_id);
CREATE INDEX idx_users_primary_dept_id ON users (primary_dept_id);

CREATE TRIGGER trg_users_updated_at
    BEFORE UPDATE ON users
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 4. user_identities (login method & external identifier mapping)
CREATE TABLE user_identities (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    provider TEXT NOT NULL CHECK (provider IN ('google', 'local', 'oidc', 'saml', 'nusawork')),
    provider_subject TEXT NOT NULL,
    password_hash TEXT,
    mfa_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_user_identities_provider_subject UNIQUE (provider, provider_subject)
);

CREATE INDEX idx_user_identities_user_id ON user_identities (user_id);

CREATE TRIGGER trg_user_identities_updated_at
    BEFORE UPDATE ON user_identities
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 5. reporting_relationships (manager-employee hierarchy & admin delegation)
CREATE TABLE reporting_relationships (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    employee_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    manager_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    relationship_type TEXT NOT NULL DEFAULT 'direct'
        CHECK (relationship_type IN ('direct', 'dotted', 'delegation')),
    source TEXT NOT NULL DEFAULT 'nusawork'
        CHECK (source IN ('nusawork', 'admin_override')),
    effective_from TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    effective_to TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ck_reporting_relationships_no_self CHECK (employee_id <> manager_id),
    CONSTRAINT ck_reporting_relationships_effective_range
        CHECK (effective_to IS NULL OR effective_to >= effective_from)
);

CREATE INDEX idx_reporting_relationships_employee_id
    ON reporting_relationships (employee_id);
CREATE INDEX idx_reporting_relationships_manager_id
    ON reporting_relationships (manager_id);
CREATE INDEX idx_reporting_relationships_active
    ON reporting_relationships (manager_id, employee_id)
    WHERE effective_to IS NULL;

CREATE TRIGGER trg_reporting_relationships_updated_at
    BEFORE UPDATE ON reporting_relationships
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 6. teams (cross-functional work / briefing groups)
CREATE TABLE teams (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name TEXT NOT NULL,
    slug TEXT NOT NULL,
    description TEXT,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_teams_slug UNIQUE (slug)
);

CREATE INDEX idx_teams_status ON teams (status);

CREATE TRIGGER trg_teams_updated_at
    BEFORE UPDATE ON teams
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 7. team_memberships (team <-> user mapping)
CREATE TABLE team_memberships (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    team_id UUID NOT NULL REFERENCES teams(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    team_role TEXT NOT NULL DEFAULT 'member' CHECK (team_role IN ('member', 'lead', 'viewer')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_team_memberships_team_user UNIQUE (team_id, user_id)
);

CREATE INDEX idx_team_memberships_user_id ON team_memberships (user_id);

CREATE TRIGGER trg_team_memberships_updated_at
    BEFORE UPDATE ON team_memberships
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 8. user_roles (RBAC role assignments & access scopes)
CREATE TABLE user_roles (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role_code TEXT NOT NULL CHECK (role_code IN ('member', 'manager', 'viewer', 'admin')),
    scope_type TEXT NOT NULL
        CHECK (scope_type IN ('global', 'branch', 'department', 'division', 'team', 'self')),
    scope_target_id UUID,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_user_roles_assignment
        UNIQUE NULLS NOT DISTINCT (user_id, role_code, scope_type, scope_target_id)
);

CREATE INDEX idx_user_roles_user_id ON user_roles (user_id);
CREATE INDEX idx_user_roles_scope ON user_roles (scope_type, scope_target_id);

CREATE TRIGGER trg_user_roles_updated_at
    BEFORE UPDATE ON user_roles
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 9. audit_logs (immutable security & operational audit log, 2-3 year retention)
CREATE TABLE audit_logs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    actor_user_id UUID REFERENCES users(id) ON DELETE SET NULL,
    category TEXT NOT NULL
        CHECK (category IN ('security', 'admin', 'diary', 'integration', 'ai', 'mcp')),
    action TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id UUID,
    ip_address TEXT,
    user_agent TEXT,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_audit_logs_created_at ON audit_logs (created_at DESC);
CREATE INDEX idx_audit_logs_actor_user_id ON audit_logs (actor_user_id);
CREATE INDEX idx_audit_logs_category_action ON audit_logs (category, action);
CREATE INDEX idx_audit_logs_entity ON audit_logs (entity_type, entity_id);

CREATE TRIGGER trg_audit_logs_immutable
    BEFORE UPDATE OR DELETE ON audit_logs
    FOR EACH ROW EXECUTE FUNCTION prevent_audit_logs_mutation();
