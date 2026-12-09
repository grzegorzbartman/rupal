#!/usr/bin/env bash
# Full-page parity of logged-in admin pages: the whole HTML document of each page in
# parity/scenarios-html-admin-full, PHP vs `rupal serve`, both logged in as
# admin through the real login form (and logged out with the confirm form).
#
# Start Rupal first, as for scripts/parity-html.sh (RUPAL_HASH_SALT, the
# reference database, aggregation on), with the reference site's PHP upload
# limits (the "100 MB limit." help of the user picture
# on /user/1/edit and /admin/people/create):
#   RUPAL_UPLOAD_MAX_FILESIZE=100M RUPAL_POST_MAX_SIZE=100M
# Then:
#   RUPAL_URL=http://127.0.0.1:8231 scripts/parity-html-admin.sh [out dir]
#
# A sites-subdir scratch site (the comment pages): PHP_URL=http://127.0.0.1:<web port> SITE_URI=http://<site>
# RUPAL_PARITY_HOST=<site> RUPAL_DB=<database> SCENARIOS=<dir>. Both sites get
# `Host: <site>`, drush gets `--uri`, and the cache bins of RUPAL_DB are
# emptied before the PHP capture (both sites write them).
#
# Scenarios with `paired: true` (the dblog pages: rows of the shared
# `watchdog` table) are captured page by page on PHP and at once on Rupal
# (`rupal-parity capture --pair-base-url`), with the
# fixture rows of parity/dblog/fixture-rows.sql in the log; the script adds
# the event pages of those rows and deletes the rows by their location at
# the end (also on error).
#
# The announcements page (parity/scenarios-html-admin-full/
# 080-announcements.yml) reads the feed that parity/announcements/fixture.py
# writes to `key_value_expire` (no network on either site); the row that was
# there before is put back at the end (also on error).
#
# Prints the number of differing normalized lines per page (`compare --stat`)
# and the differing cache header lines of the first and second request
# (`<stem>.headers`),
# then the asset check of scripts/parity-assets.py for the same pages with
# --login (tags byte-equal, aggregate bodies byte-equal). Masks are only the
# ones of crates/rupal-parity/src/normalize.rs: tokens, form build IDs,
# BigPipe placeholder tokens, random ID suffixes, aggregate hashes (checked
# byte for byte by the asset check). The full diffs: `rupal-parity compare
# <out>/php <out>/rupal`.
# The Rupal at RUPAL_URL must be the build with the legacy Drupal-theme path: `cargo build -p rupal-cli --features drupal-themes`, served with `--site-root` (alias
# `--docroot`) on the reference web root; the default build renders only Rupal's themes.
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-/tmp/rupal-parity-html-admin}"
php_url="${PHP_URL:-http://rupal-ref.ddev.site}"
rupal_url="${RUPAL_URL:-http://127.0.0.1:8088}"
scenarios="${SCENARIOS:-parity/scenarios-html-admin-full}"
bin="${CARGO_TARGET_DIR:-target}/debug/rupal-parity"
cargo build -q -p rupal-parity

rm -rf "$out/php" "$out/rupal"
mkdir -p "$out"
# Rupal's cache rows (serialized = 2) make PHP log unserialize() warnings.
# Never delete cachetags rows.
# RUPAL_DB=<name> (default db): the database Rupal serves when it is not the
# PHP site's own (the imported copy of docs/guides/import.md).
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
# Fixture log rows of the paired dblog pages: into PHP's database
# and, when it is another one, Rupal's. Deleted by location, never by time.
fixture_location='http://rupal-parity.fixture/dblog'
fixture_dbs=db
if [ -n "${SITE_URI:-}" ]; then
  fixture_dbs="$rupal_db"
elif [ "$rupal_db" != db ]; then
  fixture_dbs="db $rupal_db"
fi
fixture_mysql() {
  docker exec -i ddev-rupal-ref-db mysql -uroot -proot -N "$1" 2> /dev/null
}
delete_fixture_rows() {
  for d in $fixture_dbs; do
    echo "DELETE FROM watchdog WHERE location = '$fixture_location'" | fixture_mysql "$d" || true
  done
}
paired=$(grep -l '^paired: true' "$scenarios"/*.yml || true)
# The announcements feed fixture row: the rows of each database are kept in
# "$out-announcements-<db>.tsv" (HEX(value), expire) and restored.
announcements=$(grep -l 'GET /admin/announcements_feed' "$scenarios"/*.yml || true)
announce_where="collection = 'announcements_feed' AND name = 'announcements'"
restore_announcements() {
  for d in $fixture_dbs; do
    [ -f "$out-announcements-$d.tsv" ] || continue
    python3 -I parity/announcements/fixture.py delete | fixture_mysql "$d" || true
    while IFS=$'\t' read -r hex expire; do
      [ -n "$hex" ] || continue
      echo "INSERT INTO key_value_expire (collection, name, value, expire) VALUES ('announcements_feed', 'announcements', UNHEX('$hex'), $expire)" | fixture_mysql "$d" || true
    done < "$out-announcements-$d.tsv"
    rm -f "$out-announcements-$d.tsv"
  done
}
cleanup() {
  delete_rupal_cache_rows
  if [ -n "$paired" ]; then delete_fixture_rows; fi
  if [ -n "$announcements" ]; then restore_announcements; fi
}
trap cleanup EXIT
if [ -n "$announcements" ]; then
  for d in $fixture_dbs; do
    echo "SELECT HEX(value), expire FROM key_value_expire WHERE $announce_where" | fixture_mysql "$d" > "$out-announcements-$d.tsv"
    python3 -I parity/announcements/fixture.py insert | fixture_mysql "$d"
  done
fi
# Cache headers: first requests are misses on both sites. Empty the
# page and dynamic page cache bins on PHP (never cachetags rows) and
# Rupal's rows. Also PHP's render cache items of the navigation top
# bar: they vary by route, not by query, so the "Add content block" action of
# the block library keeps the `region` of whichever request rendered it first
# (BlockContentAddLocalAction::getOptions()).
drush_uri="${SITE_URI:+--uri=$SITE_URI}"
if [ -n "${SITE_URI:-}" ]; then
  # One database for both sites: PHP must not read Rupal's rows and the
  # reverse. Empty every bin (not cachetags).
  for t in $(rupal_mysql -N "SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name LIKE 'cache%' AND table_name <> 'cachetags'"); do
    rupal_mysql "" "DELETE FROM $t" > /dev/null || true
  done
fi
su - dev -c "cd ~/rupal-ref && ddev drush $drush_uri php:eval '\\Drupal::cache(\"page\")->deleteAll(); \\Drupal::cache(\"dynamic_page_cache\")->deleteAll(); \\Drupal::database()->delete(\"cache_render\")->condition(\"cid\", \"navigation:top_bar:%\", \"LIKE\")->execute();'" > /dev/null
empty_scratch_bins() {
  if [ -n "${SITE_URI:-}" ]; then
    for t in $(rupal_mysql -N "SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name LIKE 'cache%' AND table_name <> 'cachetags'"); do
      rupal_mysql "" "DELETE FROM $t" > /dev/null || true
    done
  fi
}
"$bin" capture --skip-paired --base-url "$php_url" --scenarios "$scenarios" --out "$out/php" > "$out-php.log"
delete_rupal_cache_rows
empty_scratch_bins
"$bin" capture --skip-paired --base-url "$rupal_url" --scenarios "$scenarios" --out "$out/rupal" > "$out-rupal.log"
if [ -n "$paired" ]; then
  # Rupal's cache rows stay: its render and dynamic page cache IDs have the
  # `rupal:` prefix, and the asset check below needs the warm render
  # cache of the Rupal capture (a cold one streams BigPipe placeholders
  # with more script tags).
  delete_fixture_rows
  for d in $fixture_dbs; do
    fixture_mysql "$d" < parity/dblog/fixture-rows.sql
  done
  # The event pages of five fixture rows (their wids are new per run):
  # placeholders and a link, a long message with a referer, a NULL link and
  # referer, a `:url` placeholder, the access denied row.
  first_db=${fixture_dbs%% *}
  wids=$(echo "SELECT wid FROM watchdog WHERE location = '$fixture_location' ORDER BY wid" | fixture_mysql "$first_db")
  events="$out-paired-scenarios"
  rm -rf "$events"
  mkdir -p "$events"
  {
    echo "name: dblog-events"
    echo "user: admin"
    echo "paired: true"
    echo "requests:"
    for w in $wids; do echo "  - GET /admin/reports/dblog/event/$w"; done | sed -n '1p;2p;3p;4p;8p'
  } > "$events/021-dblog-events.yml"
  "$bin" capture --base-url "$php_url" --pair-base-url "$rupal_url" --scenarios "$scenarios" \
    --scenarios "$events" --out "$out/php" --pair-out "$out/rupal" > "$out-paired.log"
  # The fixture rows stay for the asset check below (the filtered views
  # would log an illegal choice without them); `cleanup` deletes them.
fi
status=0
echo "Differing lines per page (0 = equal):"
RUST_BACKTRACE=0 "$bin" compare --stat "$out/php" "$out/rupal" > "$out-stat.txt" 2>&1 || status=$?
cat "$out-stat.txt"
# PHP's status-report error message on /admin/config can come from the
# reference site's PHP-FPM, not from the database: APCu over 90% full is a
# runtime requirement error.
if grep -rlq "One or more problems were detected with your Drupal installation" "$out/php" 2>/dev/null; then
  echo "WARNING: PHP shows its status-report error message. If /admin/reports/status says APCu is over 90% full,"
  echo "  reload PHP-FPM: su - dev -c \"cd ~/rupal-ref && ddev exec 'kill -USR2 \$(pgrep -o php-fpm)'\""
fi
# The asset check runs before the retry: the retry deletes Rupal's cache
# rows, and a cold render cache streams BigPipe placeholders with more script
# tags on every page.
asset_status=0
mapfile -t paths < <(grep -hoE '^\s*-\s*GET\s+\S+' "$scenarios"/*.yml | awk '{print $3}')
# On a scratch site PHP and Rupal share the cache bins, which were emptied
# for the Rupal capture: warm PHP's render cache again, or its pages stream
# BigPipe placeholders (more script tags) in the asset check.
if [ -n "${SITE_URI:-}" ]; then
  "$bin" capture --skip-paired --base-url "$php_url" --scenarios "$scenarios" --out "$out/php-warm" > "$out-php-warm.log"
fi
python3 -I scripts/parity-assets.py --login --php "$php_url" --rupal "$rupal_url" "${paths[@]}" || asset_status=$?
# One retry of the differing scenarios (PARITY_RETRY=0 turns it off): other
# agents on the shared site empty Rupal's cache rows and log dblog rows during
# a run, so a page can differ once by a cold render cache (BigPipe
# placeholders) or a new log row. A real difference
# differs again; the script prints both results and the retry decides.
if [ "$status" != 0 ] && [ "${PARITY_RETRY:-1}" = 1 ]; then
  names=$(awk '$1 ~ /^[0-9]+$/ && $1 > 0 { split($2, a, "/"); print a[1] }' "$out-stat.txt" | sort -u)
  retry="$out-retry-scenarios"
  rm -rf "$retry" "$out/retry-php" "$out/retry-rupal"
  mkdir -p "$retry"
  for n in $names; do
    for f in "$scenarios"/*.yml ${events:+"$events"/*.yml}; do
      if grep -q "^name: $n\$" "$f"; then cp "$f" "$retry/"; fi
    done
  done
  echo "Retry of the differing scenarios: $(ls "$retry" | tr '\n' ' ')"
  status=0
  "$bin" capture --skip-paired --base-url "$php_url" --scenarios "$retry" --out "$out/retry-php" > "$out-retry-php.log"
  delete_rupal_cache_rows
  empty_scratch_bins
  "$bin" capture --skip-paired --base-url "$rupal_url" --scenarios "$retry" --out "$out/retry-rupal" > "$out-retry-rupal.log"
  if grep -lq '^paired: true' "$retry"/*.yml; then
    "$bin" capture --base-url "$php_url" --pair-base-url "$rupal_url" --scenarios "$retry" \
      --out "$out/retry-php" --pair-out "$out/retry-rupal" > "$out-retry-paired.log"
  fi
  echo "Differing lines per page after the retry (0 = equal):"
  RUST_BACKTRACE=0 "$bin" compare --stat "$out/retry-php" "$out/retry-rupal" > "$out-retry-stat.txt" 2>&1 || status=$?
  cat "$out-retry-stat.txt"
fi
if [ "$asset_status" != 0 ]; then status=$asset_status; fi
cleanup
trap - EXIT
exit "$status"
