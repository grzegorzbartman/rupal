#!/usr/bin/env bash
# Status-only parity of the HTTP layer (docs/guides/http.md):
# PHP reference site vs `rupal serve` on the same MySQL database.
#
# Start Rupal first (as root, from the repository root):
#   port=$(su - dev -c "cd ~/rupal-ref && ddev describe -j" | python3 -c 'import json,sys; print(json.load(sys.stdin)["raw"]["dbinfo"]["published_port"])')
#   RUPAL_DATABASE_URL=mysql://db:db@127.0.0.1:$port/db target/debug/rupal \
#     --settings /home/dev/rupal-ref/web/sites/default/settings.php \
#     serve --site-root /home/dev/rupal-ref/web --listen 127.0.0.1:8088 --debug-login
#
# Then: scripts/parity-status.sh [out dir]
# The admin scenarios log in on PHP with the login form and log out with the
# logout confirm form (the session row is deleted); on Rupal with
# /_rupal/debug/login and /_rupal/debug/logout.
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-/tmp/rupal-parity-status}"
php_url="${PHP_URL:-http://rupal-ref.ddev.site}"
rupal_url="${RUPAL_URL:-http://127.0.0.1:8088}"
bin="${CARGO_TARGET_DIR:-target}/debug/rupal-parity"
cargo build -q -p rupal-parity
rm -rf "$out/php" "$out/rupal"
scenarios=(--scenarios parity/scenarios --scenarios parity/scenarios-status)
"$bin" capture --status-only --base-url "$php_url" "${scenarios[@]}" --out "$out/php" > "$out-php.log"
"$bin" capture --status-only --login rupal-debug --base-url "$rupal_url" "${scenarios[@]}" --out "$out/rupal" > "$out-rupal.log"
"$bin" compare --status-only "$out/php" "$out/rupal"
