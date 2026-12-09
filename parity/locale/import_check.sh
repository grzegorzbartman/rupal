#!/usr/bin/env bash
# Import parity: `drush locale:import` vs
# `rupal locale:import` on the same base snapshot of the scratch site.
# Run as root from the repository root after parity/locale/site.sh:
#   parity/locale/import_check.sh <work dir> [base.sql]
# Without base.sql the current database is the base (right after site.sh:
# a first import; after an earlier run: a re-import of the same files).
# Leaves the database in PHP's imported state (for parity/locale/run.sh) and
# writes <work dir>/{base,php-imported}.sql, php-rows.txt, rupal-rows.txt.
# The .po files are read at /var/www/html/loc-po on both sides (the path in
# the container; mirrored on the host), so the `@files` log variable is equal.
set -euo pipefail
cd "$(dirname "$0")/../.."
work="${1:?work dir}"
mkdir -p "$work" /var/www/html/loc-po /home/dev/rupal-ref/loc-po
cp parity/locale/de.po parity/locale/pl.po /var/www/html/loc-po/
cp parity/locale/de.po parity/locale/pl.po /home/dev/rupal-ref/loc-po/
chown -R dev:dev /home/dev/rupal-ref/loc-po
bin="${CARGO_TARGET_DIR:-target}/debug/rupal"
settings=/home/dev/rupal-ref/web/sites/loc-scratch/settings.php
port=$(docker port ddev-rupal-ref-db 3306/tcp | head -1 | sed 's/.*://')
export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$port/loc_scratch"

if [ -n "${2:-}" ]; then
  parity/locale/db.sh restore "$2"
fi
parity/locale/db.sh save "$work/base.sql"
for lc in de pl; do
  su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://loc-scratch locale:import $lc /var/www/html/loc-po/$lc.po" > /dev/null 2>&1
done
parity/locale/db.sh rows "$work/php-rows.txt"
parity/locale/db.sh save "$work/php-imported.sql"

parity/locale/db.sh restore "$work/base.sql"
for lc in de pl; do
  "$bin" --settings "$settings" locale:import "$lc" "/var/www/html/loc-po/$lc.po" --uri http://loc-scratch
done
parity/locale/db.sh rows "$work/rupal-rows.txt"
parity/locale/db.sh restore "$work/php-imported.sql"
python3 parity/locale/compare_rows.py "$work/php-rows.txt" "$work/rupal-rows.txt"
