-- 004: takeoffs (spec §8). Status follows pending -> running -> completed | failed (todo.md Phase 3).
CREATE TABLE takeoffs (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    project_id UUID NOT NULL REFERENCES projects(id),
    model_id UUID NOT NULL REFERENCES models(id),
    rule_set_id UUID NOT NULL REFERENCES rule_sets(id),
    status TEXT NOT NULL CHECK (status IN ('pending', 'running', 'completed', 'failed')),
    failure_reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    completed_at TIMESTAMPTZ,
    CHECK (status <> 'failed' OR failure_reason IS NOT NULL)
);

ALTER TABLE takeoffs ENABLE ROW LEVEL SECURITY;
ALTER TABLE takeoffs FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON takeoffs
    USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
