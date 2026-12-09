#!/usr/bin/env bash
# Deletes of fields with data and their purge against PHP, on scratch databases (never the reference site's `db`):
#
#   RUPAL_BIN=<rupal binary> run.sh [keep]
#
# Base (PHP, entity API): `standard` + an `article` type, the string field
# node.article.field_rpurge with values on twelve nodes (node 1 with two
# revisions), field.settings:purge_batch_size 2, system.advisories off (without
# network the fetch throws in system_cron() before the purge). Then from that snapshot on
# PHP (DB pm_fpurge_php, site folder web/sites/fpurge-php) and on Rupal (DB
# pm_fpurge_rust; `rupal serve` on the scratch copy, Rupal's themes enabled
# first so the default build serves it):
#   UI   the Field UI delete form (ui_delete.py over HTTP; its purgeBatch(10)),
#        then cron twice
#        (drush cron / rupal core:cron)
#   CIM  config import of PHP's export after the delete (drush
#        config:import / rupal config:import), then cron twice
# After each command snapshot.php records the field's live and
# field_deleted_* tables (DDL and rows), the decoded state rows
# field.field.deleted / field.storage.deleted, the field config, the
# entity.storage_schema.sql row, the bundle_field_map entry and the
# entity.definitions.installed entry; compare.py compares PHP's and Rupal's
# snapshots step by step.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
fixtures="$(cd "$here/../../../crates/rupal-installer/tests/fixtures" && pwd)"
bin="${RUPAL_BIN:?the rupal binary}"
bin="$(cd "$(dirname "$bin")" && pwd)/$(basename "$bin")"
ref=/home/dev/rupal-ref
work_host="$ref/fpurge-work"
work_ct=/var/www/html/fpurge-work
out="${FPURGE_OUT:-$(mktemp -d)}"
port="${FPURGE_PORT:-8471}"
delete_path=/admin/structure/types/manage/article/fields/node.article.field_rpurge/delete
drush() { su - dev -c "cd $ref && ddev drush --uri=http://fpurge-php $*" 2>&1; }
ddev_exec() { su - dev -c "cd $ref && ddev exec '$1'" > /dev/null 2>&1; }
db_copy() {
  ddev_exec "mariadb -hdb -uroot -proot --skip-ssl -e \"DROP DATABASE IF EXISTS $2; CREATE DATABASE $2;\" && mariadb-dump -hdb -uroot -proot --skip-ssl $1 | mariadb -hdb -uroot -proot --skip-ssl $2"
}
snap() { docker exec -i ddev-rupal-ref-web php -- "$1" field_rpurge node < "$here/snapshot.php" > "$out/$2.json"; }
php_script() {
  printf '<?php\n%s\n' "$1" > "$work_host/step.php"
  chmod 644 "$work_host/step.php"
  drush php:script "$work_ct/step.php" > /dev/null
}
if curl -s --noproxy '*' -o /dev/null "http://127.0.0.1:$port/"; then
  echo "port $port is taken" >&2
  exit 1
fi
db_port="$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')"
web_port="$(docker port ddev-rupal-ref-web 80/tcp | head -1 | sed 's/.*://')"
export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$db_port/pm_fpurge_rust"
export RUPAL_HASH_SALT=fpurge-rust-scratch-salt RUST_BACKTRACE=0
rust_site="$(mktemp -d)"
mkdir -p "$rust_site/sites/fpurge-php/files"
server=""
cleanup() {
  [ -n "$server" ] && kill "$server" 2> /dev/null || true
  if [ "${1:-}" != keep ]; then
    for d in pm_fpurge_php pm_fpurge_rust pm_fpurge_base; do "$fixtures/db.sh" drop "$d"; done
    rm -rf "${work_host:?}" "$ref/web/sites/fpurge-php" "$rust_site"
    if [ -f "$ref/web/sites/sites.php" ]; then sed -i "/fpurge-php/d" "$ref/web/sites/sites.php"; fi
  fi
}
trap 'cleanup "${KEEP:-}"' EXIT
[ "${1:-}" = keep ] && KEEP=keep

mkdir -p "$work_host"
chown dev "$work_host"
"$fixtures/db.sh" reset pm_fpurge_php
su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=fpurge-php \
  --db-url=mysql://root:root@db/pm_fpurge_php --account-name=admin --account-pass=admin \
  --account-mail=admin@example.com --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
php_script "
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\field\Entity\FieldConfig;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
if (!NodeType::load('article')) {
  NodeType::create(['type' => 'article', 'name' => 'Article'])->save();
}
FieldStorageConfig::create(['field_name' => 'field_rpurge', 'entity_type' => 'node', 'type' => 'string'])->save();
FieldConfig::create(['field_name' => 'field_rpurge', 'entity_type' => 'node', 'bundle' => 'article', 'label' => 'Rpurge'])->save();
for (\$i = 1; \$i <= 12; \$i++) {
  Node::create(['type' => 'article', 'title' => 'Purge ' . \$i, 'uid' => 1, 'field_rpurge' => 'v' . \$i])->save();
}
\$n = Node::load(1);
\$n->setNewRevision(TRUE);
\$n->set('field_rpurge', 'v1b');
\$n->save();
\Drupal::configFactory()->getEditable('field.settings')->set('purge_batch_size', 2)->save();
// No security advisories fetch: without network it throws in system_cron()
// before the field purge on PHP.
\Drupal::configFactory()->getEditable('system.advisories')->set('enabled', FALSE)->save();
"
drush cr > /dev/null
db_copy pm_fpurge_php pm_fpurge_base

# The sync directory of CIM: PHP's export after the delete.
php_script "\Drupal\field\Entity\FieldConfig::loadByName('node', 'article', 'field_rpurge')->delete();"
rm -rf "${work_host:?}/sync"
drush config:export -y "--destination=$work_ct/sync" > /dev/null

# UI on PHP.
db_copy pm_fpurge_base pm_fpurge_php
drush cr > /dev/null
snap pm_fpurge_php UI-0-php
python3 "$here/ui_delete.py" "http://127.0.0.1:$web_port" fpurge-php "$delete_path" > "$out/UI-php.out"
snap pm_fpurge_php UI-1-php
drush cron > /dev/null
snap pm_fpurge_php UI-2-php
drush cron > /dev/null
snap pm_fpurge_php UI-3-php

# UI on Rupal (the snapshot before the theme switch is the base).
db_copy pm_fpurge_base pm_fpurge_rust
snap pm_fpurge_rust UI-0-rust
"$bin" theme:enable rupal_front --default > /dev/null
"$bin" theme:enable rupal_admin --admin > /dev/null
(cd "$rust_site" && exec "$bin" serve --site-root "$rust_site" --listen "127.0.0.1:$port" > "$out/serve.log" 2>&1) &
server=$!
for _ in $(seq 1 120); do
  curl -s --noproxy '*' -o /dev/null "http://127.0.0.1:$port/user/login" && break
  sleep 0.5
done
python3 "$here/ui_delete.py" "http://127.0.0.1:$port" fpurge-php "$delete_path" > "$out/UI-rust.out"
kill "$server"
wait "$server" 2> /dev/null || true
server=""
snap pm_fpurge_rust UI-1-rust
"$bin" core:cron > /dev/null
snap pm_fpurge_rust UI-2-rust
"$bin" core:cron > /dev/null
snap pm_fpurge_rust UI-3-rust

# CIM on PHP and on Rupal.
db_copy pm_fpurge_base pm_fpurge_php
drush cr > /dev/null
drush config:import -y "--source=$work_ct/sync" > "$out/CIM-php.out" || true
snap pm_fpurge_php CIM-1-php
drush cron > /dev/null
snap pm_fpurge_php CIM-2-php
drush cron > /dev/null
snap pm_fpurge_php CIM-3-php
db_copy pm_fpurge_base pm_fpurge_rust
"$bin" config:import --source "$work_host/sync" > "$out/CIM-rust.out" 2>&1 || true
snap pm_fpurge_rust CIM-1-rust
"$bin" core:cron > /dev/null
snap pm_fpurge_rust CIM-2-rust
"$bin" core:cron > /dev/null
snap pm_fpurge_rust CIM-3-rust

echo "UI PHP:   $(tr '\n' ' ' < "$out/UI-php.out")"
echo "UI Rupal: $(tr '\n' ' ' < "$out/UI-rust.out")"
echo "CIM PHP:   $(grep -c 'imported successfully' "$out/CIM-php.out" || true) success line(s)"
echo "CIM Rupal: $(grep -c 'imported successfully' "$out/CIM-rust.out" || true) success line(s)"
python3 "$here/compare.py" "$out"
status=$?
echo "outputs: $out"
exit $status
