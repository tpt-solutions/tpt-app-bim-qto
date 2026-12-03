-- 005: quantities (spec §8, §11). Units and provenance only; no money or rate columns.
CREATE TABLE quantities (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    takeoff_id UUID NOT NULL REFERENCES takeoffs(id),
    element_id TEXT NOT NULL,
    classification TEXT NOT NULL,
    quantity DOUBLE PRECISION NOT NULL,
    unit TEXT NOT NULL,
    measurement_id UUID NOT NULL,
    rule_id TEXT NOT NULL,
    computed_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE quantities ENABLE ROW LEVEL SECURITY;
ALTER TABLE quantities FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON quantities
    USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
