#!/usr/bin/env bash
# Phase 8 exit journeys on the two-language scratch site
# (parity/multilingual/README.md). Run as root from the repository root,
# after parity/multilingual/site.sh and with the drupal-themes build
# of `rupal` and `rupal-parity` in $CARGO_TARGET_DIR/debug:
#   parity/multilingual/run.sh <out dir> [journey ...]
# Journeys: login node-ce node fui-ce fui block menu ct (each side starts
# from the same snapshot; the whole database is compared after it) and
# lang cfg locale (scripts that run both sides themselves); default: all.
# Opt-in, like the first group: block-vis, menu-move (menu-move needs
# parity/journeys/menu/move_setup.php and `drush cr` on the site before the
# first run makes the snapshot).
# The base snapshot is <out dir>/base.sql (made on the first run).
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out="$(realpath -m "${1:?out dir}")"
shift
journeys=("$@")
[ ${#journeys[@]} -gt 0 ] || journeys=(login node-ce node fui-ce fui block menu ct lang cfg locale)
site="${ML_SITE:-ml-scratch}"
db="${ML_DB:-ml_scratch}"
port="${ML_PORT:-8617}"
bin="${CARGO_TARGET_DIR:-target}/debug"
web_port=$(docker port ddev-rupal-ref-web 80/tcp | head -1 | sed 's/.*://')
db_port=$(docker port ddev-rupal-ref-db 3306/tcp | head -1 | sed 's/.*://')
php_url="http://127.0.0.1:$web_port"
rupal_url="http://127.0.0.1:$port"
export JOURNEY_HOST="$site" JOURNEY_DRUSH_URI="http://$site" FUI_DB_NAME="$db" FUI_DB_USER=root \
  CT_DB="$db" JOURNEY_DB="$db" LOC_DB="$db" RUPAL_PARITY_HOST="$site"
mkdir -p "$out"
[ -f "$out/base.sql" ] || parity/locale/db.sh save "$out/base.sql"
[ -f "$out/base.json" ] || python3 -I parity/multilingual/dbdump.py dump "$db" "$out/base.json"

rupal_pid=""
start_rupal() {
  RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$db_port/$db" "$bin/rupal" \
    --settings "/home/dev/rupal-ref/web/sites/$site/settings.php" \
    serve --site-root /home/dev/rupal-ref/web --listen "127.0.0.1:$port" > "$out/rupal-serve.log" 2>&1 &
  rupal_pid=$!
  for _ in $(seq 1 100); do
    curl --noproxy '*' -s -o /dev/null -H "Host: $site" "$rupal_url/user/login" && return 0
    sleep 0.3
  done
  echo "rupal serve did not start" >&2
  return 1
}
stop_rupal() {
  [ -n "$rupal_pid" ] && kill "$rupal_pid" 2> /dev/null && wait "$rupal_pid" 2> /dev/null || true
  rupal_pid=""
}
trap 'stop_rupal; parity/locale/db.sh restore "$out/base.sql"' EXIT

# One side of a whole-database journey: $1 journey, $2 side, $3 base URL.
side() {
  local j=$1 s=$2 u=$3 d="$out/$1/$2"
  rm -rf "$d"
  mkdir -p "$d"
  case "$j" in
    login) python3 -I parity/multilingual/login.py "$u" "$d/log.json" ;;
    node-ce) python3 -I parity/journeys/node/journey.py "$u" ml "$d" --no-delete ;;
    node) python3 -I parity/journeys/node/journey.py "$u" ml "$d" ;;
    fui-ce) python3 -I -B parity/journeys/field_ui/journey.py "$u" "$s" "$out/$j" type text int form display ;;
    fui) python3 -I -B parity/journeys/field_ui/journey.py "$u" "$s" "$out/$j" ;;
    block) python3 -I parity/journeys/block/journey.py "$u" "$out/$j/$s.json" ;;
    menu) python3 -I parity/journeys/menu/journey.py "$u" "$out/$j/$s.json" ;;
    block-vis) python3 -I parity/journeys/block/visibility.py "$u" "$out/$j/$s.json" ;;
    menu-move) python3 -I parity/journeys/menu/move.py "$u" "$out/$j/$s.json" ;;
    ct) python3 -I parity/content_translation/journey.py "$u" "$out/$j/$s.json" ;;
  esac > "$d/stdout.txt" 2>&1 || {
    echo "  $s: journey failed (see $d/stdout.txt)"
    tail -3 "$d/stdout.txt" | sed 's/^/    /'
  }
  python3 -I parity/multilingual/dbdump.py dump "$db" "$out/$j/$s-db.json"
}

for j in "${journeys[@]}"; do
  echo "== $j"
  case "$j" in
    lang | cfg | locale)
      parity/locale/db.sh restore "$out/base.sql"
      start_rupal
      case "$j" in
        lang) JOURNEY_LANG2=de JOURNEY_LABEL="Deutsch (Journey)" \
          python3 -I parity/language/journey_edit.py --php "$php_url" --rupal "$rupal_url" ;;
        cfg) JOURNEY_SITE_OP=add JOURNEY_LANG2=de \
          python3 -I parity/config_translation/journey_save.py --php "$php_url" --rupal "$rupal_url" ;;
        locale) python3 -I parity/locale/journey_translate.py --php "$php_url" --rupal "$rupal_url" ;;
      esac > "$out/$j.txt" 2>&1 || true
      stop_rupal
      cat "$out/$j.txt"
      ;;
    *)
      parity/locale/db.sh restore "$out/base.sql"
      side "$j" php "$php_url"
      parity/locale/db.sh restore "$out/base.sql"
      start_rupal
      side "$j" rupal "$rupal_url"
      stop_rupal
      python3 -I parity/multilingual/dbdump.py compare "$out/base.json" "$out/$j/php-db.json" \
        "$out/$j/rupal-db.json" > "$out/$j.txt" || true
      case "$j" in
        block | menu | block-vis | menu-move) python3 -I parity/journeys/block/compare.py "$out/$j/php.json" "$out/$j/rupal.json" \
          >> "$out/$j.txt" 2>&1 || true ;;
        ct) python3 -I parity/content_translation/compare.py "$out/$j/php.json" "$out/$j/rupal.json" \
          >> "$out/$j.txt" 2>&1 || true ;;
      esac
      grep -E "DIFF|MISSING|tables equal|rows equal|equal:|different" "$out/$j.txt" | head -40 || true
      ;;
  esac
done
