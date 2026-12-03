#!/usr/bin/env bash
# Migration checks for crates/tpt-app-bim-qto-persist/migrations (ADR 0006).
# 1. Static (always runs): every table with a tenant_id column enables AND forces
#    row-level security, and has a tenant_isolation policy.
# 2. Database (runs only when TPT_TEST_DATABASE_URL is set): applies the migrations
#    in order to an empty database with ON_ERROR_STOP.
set -euo pipefail
cd "$(dirname "$0")/.."

dir="crates/tpt-app-bim-qto-persist/migrations"
failed=0

shopt -s nullglob
files=("$dir"/*.sql)
if [ ${#files[@]} -eq 0 ]; then
    echo "ERROR: no migrations found in $dir" >&2
    exit 1
fi

for f in "${files[@]}"; do
    # Every CREATE TABLE block that has a tenant_id column must be covered by RLS.
    tables=$(awk '/^CREATE TABLE/ {t=$3} /tenant_id UUID NOT NULL/ && t {print t}' "$f" | sort -u)
    for t in $tables; do
        if ! grep -q "ALTER TABLE $t ENABLE ROW LEVEL SECURITY;" "$f"; then
            echo "ERROR: $f: $t has tenant_id but no ENABLE ROW LEVEL SECURITY" >&2; failed=1
        fi
        if ! grep -q "ALTER TABLE $t FORCE ROW LEVEL SECURITY;" "$f"; then
            echo "ERROR: $f: $t has tenant_id but no FORCE ROW LEVEL SECURITY" >&2; failed=1
        fi
        if ! grep -q "CREATE POLICY tenant_isolation ON $t" "$f"; then
            echo "ERROR: $f: $t has no tenant_isolation policy" >&2; failed=1
        fi
    done
done

if [ "$failed" -ne 0 ]; then
    exit 1
fi
echo "migration RLS check: every tenant-scoped table is covered (${#files[@]} files)"

if [ -n "${TPT_TEST_DATABASE_URL:-}" ]; then
    command -v psql >/dev/null || { echo "ERROR: psql not on PATH" >&2; exit 1; }
    for f in "${files[@]}"; do
        psql "$TPT_TEST_DATABASE_URL" -v ON_ERROR_STOP=1 -q -f "$f"
    done
    echo "migrations applied to TPT_TEST_DATABASE_URL"
else
    echo "migration apply: skipped (set TPT_TEST_DATABASE_URL to apply to a test database)"
fi
