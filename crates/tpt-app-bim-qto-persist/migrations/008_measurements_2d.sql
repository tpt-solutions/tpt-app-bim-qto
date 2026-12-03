-- 008: measurements_2d (spec §8). Manual length, area and count measurements.
CREATE TABLE measurements_2d (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    takeoff_2d_id UUID NOT NULL REFERENCES takeoffs_2d(id),
    measurement_type TEXT NOT NULL CHECK (measurement_type IN ('length', 'area', 'count')),
    value DOUBLE PRECISION NOT NULL,
    unit TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE measurements_2d ENABLE ROW LEVEL SECURITY;
ALTER TABLE measurements_2d FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON measurements_2d
    USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
