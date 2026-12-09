#!/usr/bin/env bash
# JSON:API parity (docs/guides/modules/jsonapi.md).
# Run as root from the repository root:
#   parity/jsonapi/run.sh php   <out dir>   # capture the PHP scratch site
#   parity/jsonapi/run.sh rupal <out dir>   # capture `rupal serve` (RUPAL_URL)
#   parity/jsonapi/run.sh compare <out dir>
# The scratch site is `sites/jsonapi-scratch` of ~/rupal-ref (database
# `jsonapi_scratch` in the rupal-ref MySQL container, jsonapi + serialization
# + rupal_parity enabled, content from parity/jsonapi/setup.php). It is never
# the shared reference site. Each capture empties the scratch site's cache
# bins first (not `cachetags`), so both sides start cold.
set -euo pipefail
cd "$(dirname "$0")/../.."
mode="$1"
out="${2:-/tmp/jsonapi-parity}"
db_container="${JSONAPI_DB_CONTAINER:-ddev-rupal-ref-db}"
db="${JSONAPI_DB:-jsonapi_scratch}"
web_port=$(docker port ddev-rupal-ref-web 80/tcp | head -1 | sed 's/.*://')
php_url="${PHP_URL:-http://127.0.0.1:$web_port}"
rupal_url="${RUPAL_URL:-http://127.0.0.1:8271}"

empty_caches() {
  local tables
  tables=$(docker exec "$db_container" mysql -uroot -proot -N "$db" -e \
    "SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name LIKE 'cache%' AND table_name <> 'cachetags'" 2> /dev/null)
  for t in $tables; do
    docker exec "$db_container" mysql -uroot -proot "$db" -e "DELETE FROM $t" 2> /dev/null
  done
}

case "$mode" in
  php)
    empty_caches
    python3 -I parity/jsonapi/capture.py capture --base "$php_url" --out "$out/php" \
      --login --cookie-file "$out/cookie-php"
    ;;
  rupal)
    empty_caches
    # Rupal does not read PHP's session rows (PHP `serialize()` data): each side logs in with its own login form.
    python3 -I parity/jsonapi/capture.py capture --base "$rupal_url" --out "$out/rupal" \
      --login --cookie-file "$out/cookie-rupal"
    empty_caches
    ;;
  compare)
    python3 -I parity/jsonapi/capture.py compare "$out/php" "$out/rupal"
    ;;
  *)
    echo "usage: $0 php|rupal|compare <out dir>" >&2
    exit 2
    ;;
esac
