#!/usr/bin/env bash
# Scratch databases of the installer parity test, in the MySQL of the DDEV
# reference project (never the site's own `db`).
# Usage: db.sh reset <inst_php|inst_rust>   drop and create an empty database
#        db.sh drop <name>                  drop it
#        db.sh dump <name>                  print the dump JSON (dump.php)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
action="$1"
name="$2"
case "$name" in
  inst_*|std_*|pm_*) ;;
  *) echo "refusing database $name: scratch names start with inst_, std_ or pm_" >&2; exit 1 ;;
esac
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -e "$1" 2>/dev/null; }
case "$action" in
  reset) sql "DROP DATABASE IF EXISTS $name; CREATE DATABASE $name" ;;
  drop) sql "DROP DATABASE IF EXISTS $name" ;;
  dump) docker exec -i ddev-rupal-ref-web php -- "$name" < "$here/dump.php" ;;
  *) echo "unknown action $action" >&2; exit 1 ;;
esac
