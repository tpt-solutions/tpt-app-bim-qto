#!/usr/bin/env bash
# serde boundary (spec §4 as amended, ADR 0012).
# - No manifest may list serde or serde_json directly, except serde_json in the root
#   [workspace.dependencies] (declared once) and in crates/tpt-app-bim-qto-api/Cargo.toml.
# - No Rust source may use serde, except crates/tpt-app-bim-qto-api/src/ingest.rs.
# serde reaches the tree transitively through tpt-c-model. That is allowed by ADR 0012.
set -uo pipefail
cd "$(dirname "$0")/.."

failed=0

# Direct manifest entries: a line that names serde or serde_json as a dependency key.
while IFS= read -r line; do
    file=${line%%:*}
    case "$line" in
        *'serde_json'*)
            # The root declares it once in [workspace.dependencies]; the api crate inherits it.
            if [ "$file" != "crates/tpt-app-bim-qto-api/Cargo.toml" ] && [ "$file" != "Cargo.toml" ]; then
                echo "ERROR: serde_json listed outside the ingest crate: $line" >&2; failed=1
            fi ;;
        *)
            echo "ERROR: serde listed directly in a manifest: $line" >&2; failed=1 ;;
    esac
done < <(grep -rnE '^[[:space:]]*serde(_json)?[[:space:]]*(=|\.workspace)' \
    --include=Cargo.toml . 2>/dev/null | grep -v '/target/' | grep -v '/node_modules/' \
    | sed 's#^\./##')

# Rust source: any use of the serde crates outside ingest.rs.
while IFS= read -r line; do
    file=${line%%:*}
    if [ "$file" != "crates/tpt-app-bim-qto-api/src/ingest.rs" ]; then
        echo "ERROR: serde used outside ingest.rs: $line" >&2; failed=1
    fi
done < <(grep -rnE '\bserde(_json)?\b' --include='*.rs' crates apps 2>/dev/null \
    | grep -v '/target/' | grep -vE '^[^:]+:[0-9]+:[[:space:]]*//' || true)

if [ "$failed" -ne 0 ]; then
    echo "Keep serde to the neutral-model boundary (ADR 0012)." >&2
    exit 1
fi
echo "serde boundary: serde and serde_json used only at the neutral-model boundary"
