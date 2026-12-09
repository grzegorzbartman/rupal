#!/usr/bin/env bash
# Multilingual full-page parity (docs/guides/modules/language.md). Run as root from the repository root:
#   parity/language/run.sh [out dir]
# The scratch site is `sites/lang-scratch` of ~/rupal-ref (database
# `lang_scratch` in the rupal-ref MySQL container; language + rupal_parity
# enabled, content from parity/language/setup.php). It is never the shared
# reference site. Both sides get `Host: lang-scratch`.
# Start Rupal first:
#   RUPAL_DATABASE_URL=mysql://root:root@127.0.0.1:$(docker port ddev-rupal-ref-db 3306/tcp | sed 's/.*://')/lang_scratch \
#     $CARGO_TARGET_DIR/debug/rupal --settings /home/dev/rupal-ref/web/sites/lang-scratch/settings.php \
#     serve --site-root /home/dev/rupal-ref/web --listen 127.0.0.1:8321
# Each capture empties the scratch cache bins first (not `cachetags`),
# so the first request of each page is a miss on both sides.
set -euo pipefail
cd "$(dirname "$0")/../.."
out="${1:-/tmp/lang-parity}"
db_container="${LANG_DB_CONTAINER:-ddev-rupal-ref-db}"
db="${LANG_DB:-lang_scratch}"
web_port=$(docker port ddev-rupal-ref-web 80/tcp | head -1 | sed 's/.*://')
php_url="${PHP_URL:-http://127.0.0.1:$web_port}"
rupal_url="${RUPAL_URL:-http://127.0.0.1:8321}"
bin="${CARGO_TARGET_DIR:-target}/debug/rupal-parity"
export RUPAL_PARITY_HOST=lang-scratch

empty_caches() {
  local tables
  tables=$(docker exec "$db_container" mysql -uroot -proot -N "$db" -e \
    "SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name LIKE 'cache%' AND table_name <> 'cachetags'" 2> /dev/null)
  for t in $tables; do
    docker exec "$db_container" mysql -uroot -proot "$db" -e "DELETE FROM $t" 2> /dev/null
  done
}

rm -rf "$out/php" "$out/rupal"
mkdir -p "$out"
empty_caches
"$bin" capture --base-url "$php_url" --scenarios parity/language/scenarios --out "$out/php" > "$out/php.log"
empty_caches
"$bin" capture --base-url "$rupal_url" --scenarios parity/language/scenarios --out "$out/rupal" > "$out/rupal.log"
empty_caches
"$bin" compare --stat "$out/php" "$out/rupal"
