#!/usr/bin/env bash
# npm licence gate (spec §0, §5): fails on any dependency whose licence
# is not on the allow-list. The list mirrors deny.toml [licenses].allow.
# Checks the whole installed tree, dev dependencies included: spec §0 says "anywhere".
# A licence expression such as "MIT OR Apache-2.0" passes when the MIT option is available.
# Apache-2.0 on its own is rejected.
#
# Skips with exit 0 until the web app exists. CI runs it once apps/tpt-app-bim-qto-web is present.
set -euo pipefail
cd "$(dirname "$0")/.."

app="apps/tpt-app-bim-qto-web"
if [ ! -f "$app/package.json" ]; then
    echo "npm license check: skipped, $app/package.json not found"
    exit 0
fi

allow="MIT;BSD-2-Clause;BSD-3-Clause;ISC;Zlib;Unicode-3.0;Unicode-DFS-2016;CC0-1.0;0BSD;BlueOak-1.0.0"

# license-checker is a dev tool, not a shipped dependency. Pinned so the gate is reproducible.
npx --yes license-checker@25.0.1 --start "$app" --onlyAllow "$allow" --excludePrivatePackages
echo "npm license check: every installed dependency is on the allow-list"
