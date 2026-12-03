-- 009: quantity_audit.changed_by holds the JWT subject (spec §8, ADR 0007). The subject is not
-- always a UUID, so the column becomes text. No rows exist yet, so the cast is lossless.
ALTER TABLE quantity_audit ALTER COLUMN changed_by TYPE TEXT USING changed_by::text;
