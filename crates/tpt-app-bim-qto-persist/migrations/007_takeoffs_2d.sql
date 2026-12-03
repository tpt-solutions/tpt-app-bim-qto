-- 007: takeoffs_2d (spec §8). The PDF or DXF lives in S3; file_key is its object key.
CREATE TABLE takeoffs_2d (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    project_id UUID NOT NULL REFERENCES projects(id),
    file_key TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE takeoffs_2d ENABLE ROW LEVEL SECURITY;
ALTER TABLE takeoffs_2d FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON takeoffs_2d
    USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
