#!/usr/bin/env bash
# Boundary check (spec §1, §11; todo.md Boundary checks): this app emits quantities
# with units and provenance, never money. Fails if a money, rate or currency word
# appears as an identifier (or part of one, split on underscores) in Rust, SQL or
# JavaScript source under crates/ and apps/.
#
# Comment-only lines are ignored, so doc prose may name the rule. A line that must
# name these words (for example a test that asserts they are absent) is exempt when
# it carries the marker `boundary-allow` or when the line directly above it is a
# comment with that marker. The marker form on its own line survives rustfmt.
set -uo pipefail
cd "$(dirname "$0")/.."

# Word match: the term must not be preceded or followed by a letter. "unit_price" matches,
# "generate" does not.
pattern='(^|[^A-Za-z])(price|prices|pricing|rate|rates|currency|currencies|cost|costs|amount|amounts|money|vat|gst)([^A-Za-z]|$)'

files=$(find crates apps \( -name target -o -name node_modules -o -name dist \) -prune -o \
    \( -name '*.rs' -o -name '*.sql' -o -name '*.js' -o -name '*.ts' \) -type f -print)
if [ -z "$files" ]; then
    echo "ERROR: no source files found under crates/ and apps/" >&2
    exit 1
fi

tmp=$(mktemp)
trap 'rm -f "$tmp" "$tmp.allow" "$tmp.hits"' EXIT

# Lines exempt by marker: the marker line itself and the line below it, as file:line keys.
# shellcheck disable=SC2086
grep -n 'boundary-allow' $files | awk -F: '{print $1":"$2; print $1":"($2+1)}' > "$tmp.allow"

# grep exit 1 means no match, which is the good case. Exit 2 is a real error.
# shellcheck disable=SC2086
grep -inE "$pattern" $files | grep -vE '^[^:]+:[0-9]+:[[:space:]]*(//|--|#)' > "$tmp.hits"
status=$?
if [ "$status" -gt 1 ]; then
    echo "ERROR: grep failed" >&2
    exit 1
fi

hits=$(awk -F: -v allowfile="$tmp.allow" 'FILENAME == allowfile { allow[$0]=1; next } !(($1":"$2) in allow)' "$tmp.allow" "$tmp.hits")

if [ -n "$hits" ]; then
    echo "$hits" >&2
    echo "ERROR: money, rate or currency words found in code (spec §1). Remove them or mark the line boundary-allow." >&2
    exit 1
fi
echo "boundary check: no money, rate or currency fields in crates/ or apps/"
