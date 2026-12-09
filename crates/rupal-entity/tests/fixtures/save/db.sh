#!/usr/bin/env bash
# Copies scratch databases inside the DDEV web container (never the site's own `db`).
# Usage: db.sh <mysql|pgsql|sqlite> <snapshot|reset>
#   snapshot: rupal_scratch_php -> rupal_scratch_base
#   reset:    rupal_scratch_base -> rupal_scratch_php and rupal_scratch_rust
set -euo pipefail
driver="$1"
action="$2"
copy_mysql() {
  local m="mariadb -uroot -proot -hdb --skip-ssl"
  $m -e "DROP DATABASE IF EXISTS $2; CREATE DATABASE $2"
  mariadb-dump -uroot -proot -hdb --skip-ssl --single-transaction "$1" | $m "$2"
}
copy_pgsql() {
  export PGPASSWORD=db
  psql -q -h db -U db -d postgres -c "DROP DATABASE IF EXISTS $2" -c "CREATE DATABASE $2 TEMPLATE $1"
}
copy_sqlite() {
  local dir=/var/www/html/web/sites/rupal-scratch-sqlite/files
  # Rupal opens SQLite in WAL mode: a stale -wal file would replay old writes.
  rm -f "$dir/$2.sqlite-wal" "$dir/$2.sqlite-shm" "$dir/$2.sqlite-journal"
  cp "$dir/$1.sqlite" "$dir/$2.sqlite"
}
copy="copy_$driver"
case "$action" in
  snapshot) $copy rupal_scratch_php rupal_scratch_base ;;
  reset)
    $copy rupal_scratch_base rupal_scratch_php
    $copy rupal_scratch_base rupal_scratch_rust
    ;;
  *) echo "unknown action $action" >&2; exit 1 ;;
esac
