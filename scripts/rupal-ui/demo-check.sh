#!/bin/bash
# The proof of Rupal's demo, meant to run
# inside scripts/without-drupal.sh (no Drupal file, loopback only):
#
#   scripts/without-drupal.sh scripts/rupal-ui/demo-check.sh <rupal binary> <site dir> <port> [out dir]
#
# 1. `rupal site:install demo_umami` into SQLite (scripts/rupal-ui/demo-site.sh);
# 2. `rupal config:export` of the site and `rupal config:inspect` (schema
#    validation of every config object), then `config:import` of the export
#    into the same site and `config:inspect` again (the export is importable);
# 3. `rupal serve` without a docroot, then scripts/screenshots-rupal-demo.js
#    (crawl in English and Spanish with axe, journey, screenshots into the out
#    dir, default docs/screenshots/rupal/demo); the server is stopped at the
#    end. AXE_CORE must name axe.min.js.
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
BIN=$(cd "$(dirname "${1:?rupal binary}")" && pwd)/$(basename "$1")
S=${2:?site directory}
PORT=${3:?port}
OUT=${4:-$repo/docs/screenshots/rupal/demo}
status=0

"$here/demo-site.sh" "$S" "$BIN" || exit 1
S=$(cd "$S" && pwd)
rm -rf "$S/export"
"$BIN" --settings "$S/settings.toml" config:export --destination "$S/export" | tail -1
echo "config export: $(find "$S/export" -name '*.yml' | wc -l) files"
"$BIN" --settings "$S/settings.toml" config:inspect | grep -v '^Not checked' | tail -4
"$BIN" --settings "$S/settings.toml" config:import --source "$S/export" | tail -1 || status=1
"$BIN" --settings "$S/settings.toml" config:inspect | grep -v '^Not checked' | tail -2

"$here/demo-site.sh" "$S" --serve "$PORT" "$BIN" || exit 1
trap 'kill "$(cat "$S/serve.pid")" 2>/dev/null' EXIT
node "$repo/scripts/screenshots-rupal-demo.js" --url "http://127.0.0.1:$PORT" --out "$OUT" || status=1
exit $status
