#!/usr/bin/env bash
# Scratch databases of the update parity test, in the MySQL of the DDEV
# reference project (never the site's own `db`).
# Usage: db.sh reset <upd_*>          drop and create an empty database
#        db.sh drop <upd_*>           drop it
#        db.sh copy <src> <upd_*>     copy database <src> (read only) into <upd_*>
#        db.sh sql <upd_*> <sql>      run SQL, tab-separated output
set -euo pipefail
action="$1"
name="$2"
[ "$action" = copy ] && name="$3"
case "$name" in
  upd_*) ;;
  *) echo "refusing database $name: scratch names start with upd_" >&2; exit 1 ;;
esac
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -N -B -e "$1" 2>/dev/null; }
case "$action" in
  reset) sql "DROP DATABASE IF EXISTS $name; CREATE DATABASE $name" ;;
  drop) sql "DROP DATABASE IF EXISTS $name" ;;
  copy)
    src="$2"; dst="$3"
    sql "DROP DATABASE IF EXISTS $dst; CREATE DATABASE $dst"
    docker exec ddev-rupal-ref-db sh -c "mysqldump -uroot -proot --single-transaction $src 2>/dev/null | mysql -uroot -proot $dst 2>/dev/null"
    ;;
  sql) docker exec ddev-rupal-ref-db mysql -uroot -proot -N -B "$name" -e "$3" 2>/dev/null ;;
  *) echo "unknown action $action" >&2; exit 1 ;;
esac
