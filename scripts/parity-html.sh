#!/usr/bin/env bash
# Full HTML parity of the pages that Rupal renders (docs/guides/page.md):
# PHP reference site vs `rupal serve` on the same MySQL database.
#
# Start Rupal first (as root, from the repository root):
#   port=$(su - dev -c "cd ~/rupal-ref && ddev describe -j" | python3 -c 'import json,sys; print(json.load(sys.stdin)["raw"]["dbinfo"]["published_port"])')
#   RUPAL_DATABASE_URL=mysql://db:db@127.0.0.1:$port/db target/debug/rupal \
#     --settings /home/dev/rupal-ref/web/sites/default/settings.php \
#     serve --site-root /home/dev/rupal-ref/web --listen 127.0.0.1:8088
# Export RUPAL_HASH_SALT from settings.ddev.php: aggregate file names and
# image style tokens are HMACs with the hash salt (docs/guides/modules/node.md).
#
# Then: scripts/parity-html.sh [out dir]
#
# RUPAL_DB=<name> (default db): the MySQL database that Rupal serves, when it
# is not the PHP site's own (for example the imported copy imp_copy of
# docs/guides/import.md). Rupal's cache rows are then deleted there (as the
# DDEV root user), and PHP's database is left alone.
#
# Besides the HTML, `compare` checks the cache headers of the first and the
# second request of each page (`<stem>.headers`: X-Drupal-Cache,
# X-Drupal-Dynamic-Cache, Cache-Control, Expires, Content-Type, Vary,
# ETag/Last-Modified presence). The script empties the
# `page` and `dynamic_page_cache` bins on PHP before its capture and deletes
# Rupal's rows before the Rupal capture, so both first requests are misses.
#
# CSS/JS aggregation stays ON (the reference site default): after the HTML comparison, scripts/parity-assets.py checks that the
# <link>/<script> URLs of every scenario page are byte-equal (aggregate file
# names, hashes, query strings) and that each aggregate body served by Rupal
# is byte-equal to PHP's for the same URL.
#
# PARITY_NO_AGG=1 keeps the old mode: during the PHP capture the script sets
# system.performance css.preprocess and js.preprocess to FALSE and clears
# the page cache bin (the page cache would serve the aggregated page); a
# trap restores both settings and clears the page cache bin again, also on
# error. Rupal then has to run with aggregation off as well, so this mode
# only makes sense against a Rupal that reads the same config.
# The Rupal at RUPAL_URL must be the build with the legacy Drupal-theme path: `cargo build -p rupal-cli --features drupal-themes`, served with `--site-root` (alias
# `--docroot`) on the reference web root; the default build renders only Rupal's themes.
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-/tmp/rupal-parity-html}"
php_url="${PHP_URL:-http://rupal-ref.ddev.site}"
rupal_url="${RUPAL_URL:-http://127.0.0.1:8088}"
scenarios="${SCENARIOS:-parity/scenarios-html}"
bin="${CARGO_TARGET_DIR:-target}/debug/rupal-parity"
cargo build -q -p rupal-parity

drush() { su - dev -c "cd ~/rupal-ref && ddev drush $*"; }
clear_page_cache() { drush php:eval "'\\Drupal::cache(\"page\")->deleteAll();'" > /dev/null; }
clear_response_caches() {
  drush php:eval "'\\Drupal::cache(\"page\")->deleteAll(); \\Drupal::cache(\"dynamic_page_cache\")->deleteAll();'" > /dev/null
}

rm -rf "$out/php" "$out/rupal"
mkdir -p "$out"
if [ "${PARITY_NO_AGG:-0}" = "1" ]; then
  before_css=$(drush cget system.performance css.preprocess --format=string 2> /dev/null || echo 1)
  before_js=$(drush cget system.performance js.preprocess --format=string 2> /dev/null || echo 1)
  [ -z "$before_css" ] && before_css=0
  [ -z "$before_js" ] && before_js=0
  restore() {
    drush cset -y system.performance css.preprocess "$before_css" > /dev/null 2>&1 || true
    drush cset -y system.performance js.preprocess "$before_js" > /dev/null 2>&1 || true
    clear_page_cache || true
    echo "restored system.performance: css.preprocess=$before_css js.preprocess=$before_js"
  }
  trap restore EXIT
  drush cset -y system.performance css.preprocess 0 > /dev/null 2>&1
  drush cset -y system.performance js.preprocess 0 > /dev/null 2>&1
  clear_page_cache
fi
# Cache headers: the first request of each page must be a page cache
# and dynamic page cache MISS on both sites. Empty both bins on PHP (cache
# items only; never cachetags rows) and Rupal's rows.
clear_response_caches
"$bin" capture --base-url "$php_url" --scenarios "$scenarios" --out "$out/php" > "$out-php.log"
if [ "${PARITY_NO_AGG:-0}" = "1" ]; then
  restore
  trap - EXIT
fi
# Rupal's cache rows (serialized = 2) make PHP log unserialize() warnings when it reads
# them. Delete them after the Rupal capture, also on error.
rupal_db="${RUPAL_DB:-db}"
rupal_mysql() {
  if [ "$rupal_db" = db ]; then
    su - dev -c "cd ~/rupal-ref && ddev mysql $1 -e \"$2\""
  else
    docker exec ddev-rupal-ref-db mysql -uroot -proot $1 "$rupal_db" -e "$2" 2> /dev/null
  fi
}
delete_rupal_cache_rows() {
  local tables
  tables=$(rupal_mysql -N "SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name LIKE 'cache%' AND table_name <> 'cachetags'")
  for t in $tables; do
    rupal_mysql "" "DELETE FROM $t WHERE serialized = 2" > /dev/null || true
  done
}
trap delete_rupal_cache_rows EXIT
delete_rupal_cache_rows
"$bin" capture --base-url "$rupal_url" --scenarios "$scenarios" --out "$out/rupal" > "$out-rupal.log"
status=0
"$bin" compare "$out/php" "$out/rupal" || status=$?
if [ "${PARITY_NO_AGG:-0}" != "1" ]; then
  # The GET paths of the scenarios: tags and aggregate bodies, byte for byte.
  mapfile -t paths < <(grep -hoE '^\s*-\s*GET\s+\S+' "$scenarios"/*.yml | awk '{print $3}')
  python3 -I scripts/parity-assets.py --php "$php_url" --rupal "$rupal_url" "${paths[@]}" || status=$?
fi
delete_rupal_cache_rows
trap - EXIT
exit "$status"
