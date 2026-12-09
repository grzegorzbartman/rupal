#!/usr/bin/env bash
# Migrate parity: the test migrations of
# reference/modules/rupal_migrate_test run step by step with drush
# (`migrate:import`, `migrate:rollback`, ...) on a PHP scratch site and with
# `rupal migrate:*` on a second scratch site; each step's database change
# (migrate_delta.py: entity tables, migrate_map_*/migrate_message_* rows and
# DDL, config, key_value) and console output compared.
#
#   migrate_parity.sh golden            PHP side: writes golden/<step>.json and .out
#   migrate_parity.sh <rupal binary>    Rupal side, compared with the goldens
#   migrate_parity.sh cleanup           drop the scratch databases and sites
#
# Both sides start the same way: `drush site:install standard` into their own
# scratch database (mig_php / mig_rust, sites mig-php / mig-rust; never the
# shared `db`), `drush pm:install migrate rupal_migrate_test
# rupal_parity` (fixed clock), setup.php (node types, fields, the rmt_source
# table). Only the migrate steps differ. MIG_KEEP=1 keeps the scratch sites,
# MIG_OUT=<dir> keeps the raw dumps there.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../../../.." && pwd)"
ref=/home/dev/rupal-ref
mode="${1:?usage: migrate_parity.sh golden|cleanup|<rupal binary>}"
out="${MIG_OUT:-$(mktemp -d)}"
mkdir -p "$out"
clock=1767225600
steps=(
  "kitchen|migrate:import rmt_kitchen --execute-dependencies"
  "users|migrate:import rmt_users"
  "tags|migrate:import rmt_tags"
  "files|migrate:import rmt_files"
  "articles|migrate:import rmt_articles"
  "rest|migrate:import rmt_site,rmt_sql_pages,rmt_sql_tracked"
  "status1|migrate:status --format=json"
  "messages_articles|migrate:messages rmt_articles --format=json"
  "messages_files|migrate:messages rmt_files --format=json"
  "messages_kitchen|migrate:messages rmt_kitchen --format=json"
  "modify|@sql"
  "changes|migrate:import rmt_sql_pages,rmt_sql_tracked"
  "update|migrate:import rmt_articles --update"
  "idlist|migrate:import rmt_users --update --idlist=2"
  "rollback_articles|migrate:rollback rmt_articles"
  "status2|migrate:status --format=json"
  "rollback_all|migrate:rollback --tag=rmt"
  "status3|migrate:status --format=json"
  "structure|migrate:import --tag=rmt_structure"
  "messages_structure|migrate:messages rmt_field_instances --format=json"
  "structure_edit|@sql:edit_sql"
  "structure_update|migrate:import rmt_node_types --update"
  "status4|migrate:status --tag=rmt_structure --format=json"
  "structure_rollback|migrate:rollback --tag=rmt_structure"
  "structure_again|migrate:import --tag=rmt_structure"
  "structure_update_fields|migrate:import rmt_field_storages,rmt_field_instances --update"
  "messages_storages|migrate:messages rmt_field_storages --format=json"
)
modify_sql="UPDATE rmt_source SET title = 'Second page (edited)', changed = 1700000900 WHERE id = 2; \
INSERT INTO rmt_source (id, kind, title, body, changed) VALUES (4, 'page', 'Fourth page', 'Body four', 1700000400); \
UPDATE rmt_source SET body = 'T2 edited' WHERE id = 6; \
INSERT INTO rmt_source (id, kind, title, body, changed) VALUES (7, 'tracked', 'Tracked three', 'T3', 1700000700);"
# The structure destinations: the node
# type's name edited in the active config (and its cache_config item), so
# that `--update` writes it back.
edit_sql="UPDATE config SET data = REPLACE(data, 's:4:\"name\";s:6:\"Recipe\";', 's:4:\"name\";s:10:\"Old recipe\";') WHERE name = 'node.type.rmt_recipe'; \
DELETE FROM cache_config WHERE cid LIKE '%node.type.rmt_recipe';"

sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot "$@" 2>/dev/null; }
dump() {
  local i
  for i in 1 2 3; do
    docker exec -i ddev-rupal-ref-web php -- "$1" < "$repo/crates/rupal-recipe/tests/fixtures/dump.php" > "$out/$2.json" || true
    [ -s "$out/$2.json" ] && return 0
    sleep 2
  done
  echo "dump of $1 failed" >&2; return 1
}
delta() { python3 "$here/migrate_delta.py" delta "$out/$1.json" "$out/$2.json" > "$3"; }
drush_on() { # <site> <args...>
  local site="$1"; shift
  su - dev -c "cd $ref && ddev drush --uri=http://$site $*" 2>&1
}
site_setup() { # <db> <site>
  sql -e "DROP DATABASE IF EXISTS $1; CREATE DATABASE $1"
  su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=$2 \
    --db-url=mysql://root:root@db/$1 --account-name=admin --account-pass=admin \
    --account-mail=admin@example.com --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
  local s="$ref/web/sites/$2/settings.php"
  chmod u+w "$ref/web/sites/$2" "$s"
  echo "\$settings['rupal_parity_clock'] = $clock;" >> "$s"
  echo "\$settings['file_public_path'] = 'sites/$2/files';" >> "$s"
  rm -rf "$ref/web/modules/custom/rupal_migrate_test"
  cp -r "$repo/reference/modules/rupal_migrate_test" "$ref/web/modules/custom/"
  [ -d "$ref/web/modules/custom/rupal_parity" ] || cp -r "$repo/reference/modules/rupal_parity" "$ref/web/modules/custom/"
  chown -R dev: "$ref/web/modules/custom" "$ref/web/sites/$2"
  drush_on "$2" pm:install migrate rupal_migrate_test rupal_parity -y > /dev/null
  cp "$here/setup.php" "$ref/web/sites/$2/setup.php"
  chown dev: "$ref/web/sites/$2/setup.php"
  drush_on "$2" php:script "sites/$2/setup.php" > /dev/null
  rm -f "$ref/web/sites/$2/setup.php"
  drush_on "$2" cr > /dev/null
}
cleanup() {
  for s in mig-php mig-rust; do
    chmod -R u+w "$ref/web/sites/$s" 2>/dev/null || true
    rm -rf "$ref/web/sites/$s"
    sed -i "/'$s'/d" "$ref/web/sites/sites.php" 2>/dev/null || true
  done
  sql -e "DROP DATABASE IF EXISTS mig_php; DROP DATABASE IF EXISTS mig_rust"
  # The test module copied into the shared docroot shows on the reference
  # site's /admin/modules and breaks the lead's admin parity.
  rm -rf "$ref/web/modules/custom/rupal_migrate_test"
}
files_of() { # <site>: the migrated files (name and contents)
  local d="$ref/web/sites/$1/files/rmt"
  [ -d "$d" ] || { echo "(no files)"; return; }
  (cd "$d" && for f in $(ls | sort); do echo "== $f"; cat "$f"; done)
}
if [ "$mode" = cleanup ]; then cleanup; exit 0; fi

if [ "$mode" = golden ]; then
  site_setup mig_php mig-php
  dump mig_php s0
  prev=s0
  rm -rf "$here/golden"; mkdir -p "$here/golden"
  for step in "${steps[@]}"; do
    name="${step%%|*}"; cmd="${step#*|}"
    echo "== $name"
    if [ "${cmd%%:*}" = "@sql" ]; then
      var="${cmd#@sql}"; var="${var#:}"; var="${var:-modify_sql}"
      sql mig_php -e "${!var}"
      : > "$here/golden/$name.out"
    else
      drush_on mig-php "$cmd" > "$here/golden/$name.out" || echo "(exit $?)" >> "$here/golden/$name.out"
    fi
    [ "$name" = files ] && files_of mig-php > "$here/golden/files.txt"
    case "$cmd" in migrate:status*|migrate:messages*) continue ;; esac
    dump mig_php "$name"
    delta "$prev" "$name" "$here/golden/$name.json"
    prev="$name"
  done
  files_of mig-php > "$here/golden/files_end.txt"
  echo "goldens written to $here/golden (raw dumps: $out)"
  [ "${MIG_KEEP:-0}" = 1 ] || cleanup
  exit 0
fi

bin="$mode"
port="$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')"
export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$port/mig_rust"
export RUPAL_HASH_SALT=mig-rust-scratch-salt RUST_BACKTRACE=0 RUST_LIB_BACKTRACE=0
export RUPAL_DRUPAL_ROOT="$ref/web"
settings="$ref/web/sites/mig-rust/settings.php"
site_setup mig_rust mig-rust
dump mig_rust s0
prev=s0
fail=0
for step in "${steps[@]}"; do
  name="${step%%|*}"; cmd="${step#*|}"
  echo "== $name"
  if [ "${cmd%%:*}" = "@sql" ]; then
    var="${cmd#@sql}"; var="${var#:}"; var="${var:-modify_sql}"
    sql mig_rust -e "${!var}"
    : > "$out/$name.out"
  else
    (cd "$ref/web" && "$bin" --settings "$settings" $cmd) > "$out/$name.out" 2>&1 || echo "(exit $?)" >> "$out/$name.out"
  fi
  python3 "$here/migrate_delta.py" output "$here/golden/$name.out" "$out/$name.out" || fail=1
  if [ "$name" = files ]; then
    files_of mig-rust > "$out/files.txt"
    if diff -u "$here/golden/files.txt" "$out/files.txt"; then echo "files equal"; else fail=1; fi
  fi
  case "$cmd" in migrate:status*|migrate:messages*) continue ;; esac
  dump mig_rust "$name"
  delta "$prev" "$name" "$out/$name.delta.json"
  python3 "$here/migrate_delta.py" compare "$here/golden/$name.json" "$out/$name.delta.json" || fail=1
  prev="$name"
done
files_of mig-rust > "$out/files_end.txt"
if diff -u "$here/golden/files_end.txt" "$out/files_end.txt"; then echo "files after rollback equal"; else fail=1; fi
echo "raw dumps and outputs: $out"
[ "${MIG_KEEP:-0}" = 1 ] || cleanup
exit $fail
