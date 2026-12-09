#!/bin/bash
# Regenerates the runtime storage fixtures (rupal-keyvalue, rupal-cache,
# rupal-logger) from PHP Drupal 12.0.0-rc1. Run as root from the repository
# root:
#   crates/rupal-keyvalue/tests/fixtures/generate.sh
# Needs the DDEV reference sites rupal-ref (MySQL 8.0), rupal-ref-postgres
# (PostgreSQL 18) and rupal-ref-mariadb (MariaDB 10.11). SQLite uses a temp
# file inside the rupal-ref web container. All tables have the prefix
# rupal_test_ and are dropped at the end.
# The worktree is not mounted in the containers: the script is copied
# to /home/dev/<site>/rupal-spikes/.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"

run() {
  local site="$1" name="$2" extra="${3:-}"
  local dir="/home/dev/$site/rupal-spikes"
  mkdir -p "$dir" "$here/$name"
  cp "$here/generate.php" "$dir/rupal-kv-generate.php"
  chown -R dev:dev "$dir"
  su - dev -c "cd ~/$site && ddev drush php:script rupal-spikes/rupal-kv-generate.php -- /var/www/html/rupal-spikes/rupal-kv-out.json $extra"
  cp "$dir/rupal-kv-out.json" "$here/$name/runtime.json"
}

run rupal-ref mysql
run rupal-ref-mariadb mariadb
run rupal-ref-postgres pgsql
run rupal-ref sqlite "sqlite:/tmp/rupal-kv-fixture.sqlite"
