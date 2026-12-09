#!/usr/bin/env bash
# PHP's hook_help() texts (core modules
# without a Rupal crate): a `standard` scratch site `hlp4-scratch` (database
# `hlp4_scratch`), `help_texts_core.php` run
# read-only by drush, the site dropped at the end. Never runs against the
# shared `db`.
#
#   help_texts_core.sh > help_texts_core.json
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
S=hlp4-scratch
DB=hlp4_scratch
ref=/home/dev/rupal-ref
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -e "$1" 2>/dev/null; }
drush() { su - dev -c "cd $ref && ddev drush --uri=http://$S $*"; }
down() {
  sql "DROP DATABASE IF EXISTS $DB"
  chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
  rm -rf "$ref/web/sites/$S" "$ref/rupal-spikes/help_texts_core"
}
down
trap down EXIT
su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=$S \
  --db-url=mysql://root:root@db/$DB --db-su=root --db-su-pw=root \
  --account-name=admin --account-pass=admin --account-mail=admin@example.com \
  --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
# the site folder must exist, else drush works on sites/default.
test -f "$ref/web/sites/$S/settings.php"
mkdir -p "$ref/rupal-spikes/help_texts_core"
cp "$here/help_texts_core.php" "$ref/rupal-spikes/help_texts_core/"
chown -R dev:dev "$ref/rupal-spikes/help_texts_core"
drush php:script rupal-spikes/help_texts_core/help_texts_core.php
