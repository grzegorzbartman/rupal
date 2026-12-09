#!/usr/bin/env bash
# Config import of field storage changes, field deletes and menu deletes
# : `drush config:import` on a PHP scratch
# site and `rupal config:import` on a copy of the same database, step by
# step from the same snapshot; each step's database change (pm_delta.py:
# tables and their DDL, config, key_value, menu_tree) and the row counts of
# the entity tables are compared.
#
#   RUPAL_BIN=<rupal binary> cim_fields_menus.sh [keep]
#
# Scratch databases pm_cim_php, pm_cim_base*, pm_cim_rust in the DDEV MySQL,
# site folder web/sites/cim-php (never the reference site's `db`). Steps:
#   A  the empty storage user.field_rimp: max_length 60 -> 120, cardinality 1 -> 3
#   B  the same storage with a row: max_length 120 -> 200 (PHP's error, nothing written)
#   C  delete field_rimp (field + storage), block_content.basic.body (field;
#      the displays change), the menu `rimp` with a parent and a child link
#   D  (Rupal only) delete field_rimp while it has data: refused, nothing written
# Each sync directory is PHP's `config:export` after the same change made
# with the entity API on the step's snapshot (B: the YAML edited).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
fixtures="$(cd "$here/../../../crates/rupal-installer/tests/fixtures" && pwd)"
bin="${RUPAL_BIN:?the rupal binary}"
bin="$(cd "$(dirname "$bin")" && pwd)/$(basename "$bin")"
ref=/home/dev/rupal-ref
work_host="$ref/cimp-work"
work_ct=/var/www/html/cimp-work
out="${CIM_OUT:-$(mktemp -d)}"
drush() { su - dev -c "cd $ref && ddev drush --uri=http://cim-php $*" 2>&1; }
ddev_exec() { su - dev -c "cd $ref && ddev exec '$1'" > /dev/null 2>&1; }
db_copy() {
  ddev_exec "mariadb -hdb -uroot -proot --skip-ssl -e \"DROP DATABASE IF EXISTS $2; CREATE DATABASE $2;\" && mariadb-dump -hdb -uroot -proot --skip-ssl $1 | mariadb -hdb -uroot -proot --skip-ssl $2"
}
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot "$1" -e "$2" 2>/dev/null; }
dump() { "$fixtures/db.sh" dump "$1" > "$out/$2.json"; }
php_script() {
  # A PHP snippet run with the site bootstrapped (drush php:script).
  printf '<?php\n%s\n' "$1" > "$work_host/step.php"
  chmod 644 "$work_host/step.php"
  drush php:script "$work_ct/step.php" > /dev/null
}
cex() {
  rm -rf "${work_host:?}/$1"
  drush config:export -y "--destination=$work_ct/$1" > /dev/null
}
port="$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')"
export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$port/pm_cim_rust"
export RUPAL_HASH_SALT=cim-rust-scratch-salt RUST_BACKTRACE=0

mkdir -p "$work_host"
chown dev "$work_host"
"$fixtures/db.sh" reset pm_cim_php
su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=cim-php \
  --db-url=mysql://root:root@db/pm_cim_php --account-name=admin --account-pass=admin \
  --account-mail=admin@example.com --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
php_script "
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\field\Entity\FieldConfig;
use Drupal\system\Entity\Menu;
use Drupal\menu_link_content\Entity\MenuLinkContent;
FieldStorageConfig::create(['field_name' => 'field_rimp', 'entity_type' => 'user', 'type' => 'string', 'settings' => ['max_length' => 60]])->save();
FieldConfig::create(['field_name' => 'field_rimp', 'entity_type' => 'user', 'bundle' => 'user', 'label' => 'Rimp'])->save();
Menu::create(['id' => 'rimp', 'label' => 'Rimp', 'description' => 'Config import test menu'])->save();
\$p = MenuLinkContent::create(['title' => 'Parent', 'link' => ['uri' => 'internal:/'], 'menu_name' => 'rimp']);
\$p->save();
MenuLinkContent::create(['title' => 'Child', 'link' => ['uri' => 'internal:/'], 'menu_name' => 'rimp', 'parent' => \$p->getPluginId()])->save();
"
drush cr > /dev/null
db_copy pm_cim_php pm_cim_base_a

# step <name> <base db> <next base db> <sync dir in the work folder>
status=0
step() {
  local name=$1 base=$2 next=$3 sync=$4
  db_copy "$base" pm_cim_php
  dump pm_cim_php "$name-php-before"
  drush config:import -y "--source=$work_ct/$sync" > "$out/$name-php.out" || true
  dump pm_cim_php "$name-php-after"
  [ -n "$next" ] && db_copy pm_cim_php "$next"
  db_copy "$base" pm_cim_rust
  dump pm_cim_rust "$name-rust-before"
  "$bin" config:import --source "$work_host/$sync" > "$out/$name-rust.out" 2>&1 || true
  dump pm_cim_rust "$name-rust-after"
  python3 "$fixtures/pm_delta.py" delta "$out/$name-php-before.json" "$out/$name-php-after.json" > "$out/$name-php-delta.json"
  python3 "$fixtures/pm_delta.py" delta "$out/$name-rust-before.json" "$out/$name-rust-after.json" > "$out/$name-rust-delta.json"
  echo "== step $name"
  python3 "$here/cim_compare.py" "$out" "$name" || status=1
}

# A: the empty storage changes.
db_copy pm_cim_base_a pm_cim_php
php_script "
\$s = \Drupal\field\Entity\FieldStorageConfig::loadByName('user', 'field_rimp');
\$s->setSetting('max_length', 120);
\$s->setCardinality(3);
\$s->save();
"
cex sync_a
step A pm_cim_base_a pm_cim_base_b sync_a

# B: a schema change of the storage with data (PHP's
# FieldStorageDefinitionUpdateForbiddenException; nothing written).
sql pm_cim_base_b "INSERT INTO user__field_rimp (bundle, deleted, entity_id, revision_id, langcode, delta, field_rimp_value) VALUES ('user', 0, 1, 1, 'en', 0, 'x')"
db_copy pm_cim_base_b pm_cim_php
cex sync_b
sed -i 's/max_length: 120/max_length: 200/' "$work_host/sync_b/field.storage.user.field_rimp.yml"
step B pm_cim_base_b "" sync_b
sql pm_cim_base_b "DELETE FROM user__field_rimp"

# C: field, storage, a field with displays, the menu with its links.
db_copy pm_cim_base_b pm_cim_php
php_script "
\Drupal\field\Entity\FieldConfig::loadByName('user', 'user', 'field_rimp')->delete();
\Drupal\field\Entity\FieldConfig::loadByName('block_content', 'basic', 'body')->delete();
\Drupal\system\Entity\Menu::load('rimp')->delete();
"
cex sync_c
step C pm_cim_base_b "" sync_c

# D: Rupal refuses the delete of a field with data before writing.
sql pm_cim_base_b "INSERT INTO user__field_rimp (bundle, deleted, entity_id, revision_id, langcode, delta, field_rimp_value) VALUES ('user', 0, 1, 1, 'en', 0, 'x')"
db_copy pm_cim_base_b pm_cim_rust
dump pm_cim_rust D-rust-before
"$bin" config:import --source "$work_host/sync_c" > "$out/D-rust.out" 2>&1 && status=1
dump pm_cim_rust D-rust-after
echo "== step D (Rupal only): $(tail -1 "$out/D-rust.out")"
if cmp -s <(python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(json.dumps([d["tables"], d["config"], d["counts"].get("user__field_rimp")]))' "$out/D-rust-before.json") \
          <(python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(json.dumps([d["tables"], d["config"], d["counts"].get("user__field_rimp")]))' "$out/D-rust-after.json"); then
  echo "   nothing written (tables, config, the row): equal"
else
  echo "   CHANGED"; status=1
fi

echo "outputs: $out"
if [ "${1:-}" != keep ]; then
  for d in pm_cim_php pm_cim_rust pm_cim_base_a pm_cim_base_b; do "$fixtures/db.sh" drop "$d"; done
  rm -rf "${work_host:?}" "$ref/web/sites/cim-php"
  if [ -f "$ref/web/sites/sites.php" ]; then sed -i "/cim-php/d" "$ref/web/sites/sites.php"; fi
fi
exit $status
