#!/bin/bash
# Regenerates the rupal-database golden fixtures from PHP Drupal 12.0.0-rc1.
# Run as root from the repository root:
#   crates/rupal-database/tests/fixtures/generate.sh
# Needs the DDEV reference sites rupal-ref (MySQL 8.0), rupal-ref-postgres
# (PostgreSQL 18) and rupal-ref-mariadb (MariaDB 10.11). SQLite uses a temp
# file inside the rupal-ref web container.
# The worktree is not mounted in the containers: the script is copied
# to /home/dev/<site>/rupal-spikes/.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"

run() {
  local site="$1" out="$2" extra="${3:-}"
  local dir="/home/dev/$site/rupal-spikes"
  mkdir -p "$dir"
  cp "$here/generate.php" "$dir/rupal-db-generate.php"
  chown -R dev:dev "$dir"
  su - dev -c "cd ~/$site && ddev drush php:script rupal-spikes/rupal-db-generate.php -- /var/www/html/rupal-spikes/rupal-db-out.json $extra"
  cp "$dir/rupal-db-out.json" "$out"
}

run rupal-ref "$here/mysql/fixtures.json"
run rupal-ref-mariadb "$here/mariadb/fixtures.json"
run rupal-ref-postgres "$here/pgsql/fixtures.json"
run rupal-ref "$here/sqlite/fixtures.json" "sqlite:/tmp/rupal-db-fixture.sqlite"
