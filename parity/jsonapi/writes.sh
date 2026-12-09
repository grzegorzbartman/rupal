#!/usr/bin/env bash
# JSON:API write parity (docs/guides/modules/jsonapi.md). Run as root from the repository root:
#   parity/jsonapi/writes.sh dump  <dump file>  # once, after write-setup.php
#   parity/jsonapi/writes.sh php   <dump file> <out dir>
#   parity/jsonapi/writes.sh rupal <dump file> <out dir>   # RUPAL_URL
#   parity/jsonapi/writes.sh compare <out dir>
#   parity/jsonapi/writes.sh restore <dump file>   # leave the site as dumped
# Each side starts from the same dump of `jsonapi_scratch` (restored here)
# with empty cache bins (not `cachetags`); PHP also gets a
# `drush cr` (APCu keeps the fast cache bins).
# REQUESTS=parity/jsonapi/rest.jsonl selects the basic_auth + REST list (dump
# made after rest-setup.php). Start `rupal serve` after the restore: it
# reads the enabled modules at startup.
# REQUESTS=parity/jsonapi/uploads.jsonl: the
# file uploads and user DELETEs on a scratch site made with upload-setup.php;
# set JSONAPI_HOST/JSONAPI_DB to that site, CAPTURE_ARGS="--extra-rows
# --files-dir <its files folder>" and CLEAN_DIRS="<upload folders>" (the
# restore deletes them: both sides write into the same folders).
set -euo pipefail
cd "$(dirname "$0")/../.."
mode="$1"
db_container="${JSONAPI_DB_CONTAINER:-ddev-rupal-ref-db}"
db="${JSONAPI_DB:-jsonapi_scratch}"
web_port=$(docker port ddev-rupal-ref-web 80/tcp | head -1 | sed 's/.*://')
php_url="${PHP_URL:-http://127.0.0.1:$web_port}"
rupal_url="${RUPAL_URL:-http://127.0.0.1:8431}"
requests="${REQUESTS:-parity/jsonapi/writes.jsonl}"

host="${JSONAPI_HOST:-jsonapi-scratch}"

restore() {
  for d in ${CLEAN_DIRS:-}; do
    rm -rf "$d"
  done
  docker exec -i "$db_container" mysql -uroot -proot "$db" < "$1" 2> /dev/null
  local tables
  tables=$(docker exec "$db_container" mysql -uroot -proot -N "$db" -e \
    "SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name LIKE 'cache%' AND table_name <> 'cachetags'" 2> /dev/null)
  for t in $tables; do
    docker exec "$db_container" mysql -uroot -proot "$db" -e "DELETE FROM $t" 2> /dev/null
  done
}

case "$mode" in
  dump)
    docker exec "$db_container" mysqldump -uroot -proot --single-transaction "$db" 2> /dev/null > "$2"
    ;;
  restore)
    restore "$2"
    ;;
  php)
    restore "$2"
    su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://$host cr" > /dev/null 2>&1
    python3 -I parity/jsonapi/writes.py capture --base "$php_url" --out "$3/php" \
      --requests "$requests" --host "$host" ${CAPTURE_ARGS:-}
    ;;
  rupal)
    restore "$2"
    python3 -I parity/jsonapi/writes.py capture --base "$rupal_url" --out "$3/rupal" \
      --requests "$requests" --host "$host" ${CAPTURE_ARGS:-}
    ;;
  compare)
    python3 -I parity/jsonapi/writes.py compare "$2/php" "$2/rupal"
    ;;
  *)
    echo "usage: $0 dump|restore|php|rupal|compare ..." >&2
    exit 2
    ;;
esac
