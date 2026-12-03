-- 010: measurements (spec §8, ADR 0013). The engine's raw result for each element, stored so
-- every quantity traces to a real row. Quantities may later be overridden (ADR 0007); the
-- measurement they came from does not change.
CREATE TABLE measurements (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    takeoff_id UUID NOT NULL REFERENCES takeoffs(id),
    element_id TEXT NOT NULL,
    classification TEXT NOT NULL,
    value DOUBLE PRECISION NOT NULL,
    unit TEXT NOT NULL,
    rule_id TEXT NOT NULL,
    measured_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE measurements ENABLE ROW LEVEL SECURITY;
ALTER TABLE measurements FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON measurements
    USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Every quantity must point at a stored measurement.
ALTER TABLE quantities
    ADD CONSTRAINT quantities_measurement_fk FOREIGN KEY (measurement_id) REFERENCES measurements(id);
