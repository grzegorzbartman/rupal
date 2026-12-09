#!/usr/bin/env bash
# node_access_rebuild() parity on copies of shared databases (never on the
# shared databases themselves). Two sets:
#   ref     copy of the reference site `db` (no hook_node_grants(): default grant)
#   grants  copy of `rupal_access_grants` (the access parity site with the test
#           module rupal_access_grants, crates/rupal-entity/tests/fixtures/access)
# Usage:
#   node_access.sh prepare <set>   copy the source to upd_<set>_php and
#                                  upd_<set>_rust, put bogus node_access rows and
#                                  the needs-rebuild state into both, add the
#                                  scratch site sites/upd-<set> (PHP)
#   node_access.sh php <set>       PHP: NodeAccessRebuild::rebuild() on upd_<set>_php
#   node_access.sh rows <db>       node_access rows and the node.* state rows
#   node_access.sh clean <set>     drop both copies and the scratch site
# The Rupal side: `rupal node:access-rebuild` (set ref) or
# modules/node/tests/live_access_rebuild.rs (set grants, its Rust hooks).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ref=/home/dev/rupal-ref
set_name="${2:-}"
case "$set_name" in
  ref) source_db=db ;;
  grants) source_db=rupal_access_grants ;;
  *) [ "$1" = rows ] || { echo "unknown set $set_name (ref|grants)" >&2; exit 1; } ;;
esac
site="$ref/web/sites/upd-$set_name"
case "$1" in
  prepare)
    for d in "upd_${set_name}_php" "upd_${set_name}_rust"; do
      "$here/db.sh" copy "$source_db" "$d"
      "$here/db.sh" sql "$d" "DELETE FROM node_access; INSERT INTO node_access VALUES (1,'en',1,7,'bogus',1,1,0),(2,'en',1,7,'bogus',1,0,0); DELETE FROM key_value WHERE collection = 'state' AND name = 'node.node_access_needs_rebuild'; INSERT INTO key_value VALUES ('state','node.node_access_needs_rebuild','b:1;')"
    done
    mkdir -p "$site"
    if [ "$set_name" = grants ]; then
      cp -r "$ref/web/sites/rupal-scratch-access-grants/modules" "$site/"
    fi
    salt=$(grep -o "^\$settings\['hash_salt'\] = '[^']*'" "$ref/web/sites/default/settings.php" | sed "s/.*= '//; s/'$//")
    cat > "$site/settings.php" <<EOF
<?php
// Scratch site of crates/rupal-update/tests/fixtures/node_access.sh: remove it.
\$databases['default']['default'] = [
  'database' => 'upd_${set_name}_php', 'username' => 'root', 'password' => 'root',
  'host' => 'db', 'port' => 3306, 'driver' => 'mysql', 'prefix' => '',
  'namespace' => 'Drupal\\\\mysql\\\\Driver\\\\Database\\\\mysql',
  'autoload' => 'core/modules/mysql/src/Driver/Database/mysql/',
];
\$settings['hash_salt'] = '$salt';
\$settings['config_sync_directory'] = '/tmp/upd-$set_name-sync';
\$settings['file_public_path'] = 'sites/upd-$set_name/files';
EOF
    chown -R dev:dev "$site"
    ;;
  php)
    docker exec -u "$(id -u dev)" -w /var/www/html ddev-rupal-ref-web vendor/bin/drush --uri="http://upd-$set_name" \
      php:eval "\Drupal::service(\Drupal\node\NodeAccessRebuild::class)->rebuild(); echo 'rebuilt';"
    ;;
  rows)
    "$here/db.sh" sql "$2" "SELECT nid, langcode, fallback, gid, realm, grant_view, grant_update, grant_delete FROM node_access ORDER BY nid, realm, gid, langcode; SELECT name, value FROM key_value WHERE collection = 'state' AND name LIKE 'node.%' ORDER BY name"
    ;;
  clean)
    "$here/db.sh" drop "upd_${set_name}_php"
    "$here/db.sh" drop "upd_${set_name}_rust"
    rm -rf "$site"
    ;;
  *) echo "unknown action $1" >&2; exit 1 ;;
esac
