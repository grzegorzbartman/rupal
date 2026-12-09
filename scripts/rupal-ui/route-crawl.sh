#!/bin/bash
# The phase 13 exit crawl: every page in scope of Rupal's own route table
# (`rupal core:route`) on the `standard`, `minimal` and `demo_umami` scratch
# sites, as admin and anonymous, with axe at desktop and phone width
# (scripts/rupal-ui/route-crawl.js). Meant to run inside
# scripts/without-drupal.sh (no Drupal file, loopback only) with the default
# build:
#
#   AXE_CORE=<axe.min.js> scripts/without-drupal.sh \
#     scripts/rupal-ui/route-crawl.sh <rupal binary> <work dir> <port> [profile ...]
#
# Each profile gets <work dir>/<profile> (deleted first) and writes
# <work dir>/routes-<profile>.{json,md}. Exit status 1 when a page fails.
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
BIN=$(cd "$(dirname "${1:?rupal binary}")" && pwd)/$(basename "$1")
W=${2:?work dir}
PORT=${3:?port}
shift 3
profiles=("$@")
[ ${#profiles[@]} -gt 0 ] || profiles=(standard minimal demo_umami)
mkdir -p "$W"
W=$(cd "$W" && pwd)
status=0
for p in "${profiles[@]}"; do
  S="$W/$p"
  if [ "$p" = demo_umami ]; then
    "$here/demo-site.sh" "$S" "$BIN" || { status=1; continue; }
    "$here/demo-site.sh" "$S" --serve "$PORT" "$BIN" || { status=1; continue; }
  else
    RUPAL_UI_PROFILE=$p "$here/site.sh" "$S" "$BIN" || { status=1; continue; }
    "$here/site.sh" "$S" --serve "$PORT" "$BIN" || { status=1; continue; }
  fi
  node "$here/route-crawl.js" --url "http://127.0.0.1:$PORT" --rupal "$BIN" \
    --settings "$S/settings.toml" --profile "$p" --out "$W" || status=1
  pid=$(cat "$S/serve.pid")
  kill "$pid" 2>/dev/null
  for _ in $(seq 1 40); do kill -0 "$pid" 2>/dev/null || break; sleep 0.25; done
  grep -iE 'panicked' "$S/serve.log" | head -5
done
exit $status
