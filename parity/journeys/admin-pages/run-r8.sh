#!/bin/bash
# The write parity (README): three snapshots of the PHP
# scratch site adm2-php, each restored on both sides, the same posts, then
# compare.php. Needs the snapshots adm2_base, adm2_base2, adm2_base3.
#   RUPAL_BIN=<rupal binary> [PHP_URL=http://127.0.0.1:<web port>] [PORT=8141] run-r8.sh
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
: "${RUPAL_BIN:?the rupal binary}"
PHP_URL=${PHP_URL:-http://127.0.0.1:$(docker port ddev-rupal-ref-web 80/tcp | cut -d: -f2)}
PORT=${PORT:-8141}
OUT=${OUT:-$(mktemp -d)}
restore_php() {
  su - dev -c "cd ~/rupal-ref && ddev exec 'mariadb -hdb -uroot -proot --skip-ssl -e \"DROP DATABASE IF EXISTS adm2_php; CREATE DATABASE adm2_php;\" && mariadb-dump -hdb -uroot -proot --skip-ssl $1 | mariadb -hdb -uroot -proot --skip-ssl adm2_php' && ddev drush --uri=http://adm2-php cr" > /dev/null 2>&1
}
run() {
  local base=$1; shift
  restore_php "$base"
  RUPAL_BIN=$RUPAL_BIN SITE=adm2-php BASE=$base DB=adm2_rust PORT=$PORT bash "$D/reset-rust.sh" > /dev/null
  python3 "$D/journey.py" "$PHP_URL" adm2-php "$@" > "$OUT/php-$base.out" 2>&1
  python3 "$D/journey.py" "http://127.0.0.1:$PORT" "$@" > "$OUT/rust-$base.out" 2>&1
  echo "== $base: $*"
  if diff <(sed 's/ -> [0-9]* [^ ]* ::/ ::/' "$OUT/php-$base.out") <(sed 's/ -> [0-9]* [^ ]* ::/ ::/' "$OUT/rust-$base.out") > /dev/null; then
    echo "messages: equal ($(grep -c ' :: ' "$OUT/php-$base.out") posts)"
  else
    echo "messages: DIFFER (see $OUT)"
  fi
  php "$D/compare.php" "$base" adm2_php adm2_rust | grep -v '^EQUAL   table' | tail -n 20
}
# The export first, on the untouched snapshot (new config entities have
# random UUIDs).
restore_php adm2_base
RUPAL_BIN=$RUPAL_BIN SITE=adm2-php BASE=adm2_base DB=adm2_rust PORT=$PORT bash "$D/reset-rust.sh" > /dev/null
echo "== export"
python3 "$D/export_check.py" "$PHP_URL" adm2-php "http://127.0.0.1:$PORT" | tail -n 3
run adm2_base step_text_format_forms step_comment_types step_responsive_image_styles step_display_modes
run adm2_base2 step_permissions_ct_rest
run adm2_base3 step_theme_settings_stark
