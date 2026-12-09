#!/bin/bash
# The scratch site of Rupal's UI screenshots (scripts/screenshots-rupal.js): `rupal site:install standard` on SQLite. The
# install gives the Rupal themes (rupal_front default, rupal_admin admin) with
# their blocks, the `article` and `page` content types, comments and the
# promoted content front page; no recipe and no
# theme:enable step. scripts/screenshots-rupal-front.js uses it too.
#
#   scripts/rupal-ui/site.sh <site dir> [rupal binary]
#   scripts/rupal-ui/site.sh <site dir> --serve <port> [rupal binary]
#
# The site directory gets settings.toml, db.sqlite and the file folders; it
# is deleted first. Never point it at a shared site. No Drupal file is read:
# the definitions are Rust and `rupal serve` runs without --site-root.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
S=${1:?site directory}
shift
SERVE=""
if [ "${1:-}" = "--serve" ]; then SERVE=$2; shift 2; fi
BIN=${1:-$repo/target/debug/rupal}

if [ -z "$SERVE" ]; then
  rm -rf "$S"
  mkdir -p "$S/files" "$S/private" "$S/tmp"
  S=$(cd "$S" && pwd)
  cat > "$S/settings.toml" <<EOF
hash_salt = "rupal-ui-scratch-salt-0123456789abcdef"
file_public_path = "$S/files"
# Public files and image derivatives are served below /files (the public
# path is outside the docroot).
file_public_base_url = "/files"
file_private_path = "$S/private"
file_temp_path = "$S/tmp"

[databases.default.default]
driver = "sqlite"
database = "$S/db.sqlite"
EOF
  # RUPAL_UI_PROFILE=minimal: the same site on `minimal`
  # (scripts/rupal-ui/route-crawl.sh).
  "$BIN" --settings "$S/settings.toml" site:install "${RUPAL_UI_PROFILE:-standard}" --account-pass admin \
    --site-name "Rupal" 2>&1 | tail -1
  exit 0
fi

S=$(cd "$S" && pwd)
cd "$S"
"$BIN" --settings "$S/settings.toml" serve --listen "127.0.0.1:$SERVE" > "$S/serve.log" 2>&1 &
echo $! > "$S/serve.pid"
for _ in $(seq 1 60); do
  # A server that could not bind (the port is taken) exits at once; the
  # port then answers from another process.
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
