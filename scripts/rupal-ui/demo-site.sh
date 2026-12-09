#!/bin/bash
# The scratch site of Rupal's demo (scripts/screenshots-rupal-demo.js): `rupal site:install demo_umami` on
# SQLite. The install gives the demo theme rupal_demo, rupal_admin, the demo
# config, Rupal's own demo content and pictures in English and Spanish, and
# the Spanish interface strings. No Drupal file is read.
#
#   scripts/rupal-ui/demo-site.sh <site dir> [rupal binary]
#   scripts/rupal-ui/demo-site.sh <site dir> --serve <port> [rupal binary]
#
# The site directory gets settings.toml, db.sqlite and the file folders; it
# is deleted first (a server still running on it is stopped). Never point it
# at a shared site.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
S=${1:?site directory}
shift
SERVE=""
if [ "${1:-}" = "--serve" ]; then SERVE=$2; shift 2; fi
BIN=${1:-$repo/target/debug/rupal}

if [ -z "$SERVE" ]; then
  if [ -f "$S/serve.pid" ]; then kill "$(cat "$S/serve.pid")" 2>/dev/null || true; fi
  rm -rf "$S"
  mkdir -p "$S/files" "$S/private" "$S/tmp"
  S=$(cd "$S" && pwd)
  cat > "$S/settings.toml" <<EOF
hash_salt = "rupal-demo-scratch-salt-0123456789abcdef"
file_public_path = "$S/files"
file_public_base_url = "/files"
file_private_path = "$S/private"
file_temp_path = "$S/tmp"

[databases.default.default]
driver = "sqlite"
database = "$S/db.sqlite"
EOF
  "$BIN" --settings "$S/settings.toml" site:install demo_umami --account-pass admin \
    --site-name "Rupal Kitchen" 2>&1 | tail -3
  exit 0
fi

S=$(cd "$S" && pwd)
cd "$S"
"$BIN" --settings "$S/settings.toml" serve --listen "127.0.0.1:$SERVE" > "$S/serve.log" 2>&1 &
echo $! > "$S/serve.pid"
for _ in $(seq 1 60); do
  # A server that could not bind (the port is taken) exits at once.
  if ! kill -0 "$(cat "$S/serve.pid")" 2>/dev/null; then
    echo "rupal serve exited:" >&2
    tail -5 "$S/serve.log" >&2
    exit 1
  fi
  if curl -s -o /dev/null --noproxy '*' "http://127.0.0.1:$SERVE/robots.txt"; then
    echo "rupal serve: http://127.0.0.1:$SERVE (pid $(cat "$S/serve.pid"))"
    exit 0
  fi
  sleep 1
done
echo "rupal serve did not start:" >&2
tail -20 "$S/serve.log" >&2
exit 1
