-- 006: quantity_audit (spec §8, ADR 0007). Each created, adjusted or overridden event.
CREATE TABLE quantity_audit (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    quantity_id UUID NOT NULL REFERENCES quantities(id),
    event_type TEXT NOT NULL CHECK (event_type IN ('created', 'adjusted', 'overridden')),
    old_value DOUBLE PRECISION,
    new_value DOUBLE PRECISION,
    changed_by UUID,
    changed_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE quantity_audit ENABLE ROW LEVEL SECURITY;
ALTER TABLE quantity_audit FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON quantity_audit
    USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
