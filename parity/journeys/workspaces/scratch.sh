#!/usr/bin/env bash
# The workspaces scratch site:
# `standard` in its own database, workspaces + workspaces_ui + rupal_parity
# enabled, `update` uninstalled, an `article` type (setup.php). PHP and Rupal serve the same database one
# after the other (Host header).
#
#   scratch.sh up     create it (drops an existing one)
#   scratch.sh down   drop the database and the site folder
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
S="${WS_SITE:-ws-scratch}"
DB="${S//-/_}"
ref=/home/dev/rupal-ref
drush() { su - dev -c "cd $ref && ddev drush --uri=http://$S $*"; }
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -e "$1" 2>/dev/null; }
case "${1:?up|down}" in
  up)
    sql "DROP DATABASE IF EXISTS $DB"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S"
    su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=$S \
      --db-url=mysql://root:root@db/$DB --db-su=root --db-su-pw=root \
      --account-name=admin --account-pass=admin --account-mail=admin@example.com \
      --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
    drush pm:install workspaces workspaces_ui rupal_parity -y
    drush pm:uninstall update -y
    mkdir -p "$ref/rupal-spikes/workspaces"
    cp "$here/setup.php" "$ref/rupal-spikes/workspaces/setup.php"
    chown -R dev:dev "$ref/rupal-spikes/workspaces"
    drush php:script rupal-spikes/workspaces/setup.php
    chmod u+w "$ref/web/sites/$S" "$ref/web/sites/$S/settings.php"
    echo "\$settings['file_public_path'] = 'sites/$S/files';" >> "$ref/web/sites/$S/settings.php"
    # A fixed hash salt: the query negotiator token of the `stage` workspace
    # in parity/scenarios-html-workspaces/020-*.yml (pc8rCVdx) depends on it.
    echo "\$settings['hash_salt'] = 'rupal-workspaces-scratch';" >> "$ref/web/sites/$S/settings.php"
    # The fixed clock of rupal_parity (the node form's dates in the pages).
    echo "\$settings['rupal_parity_clock'] = 1767225600;" >> "$ref/web/sites/$S/settings.php"
    drush cr
    ;;
  down)
    sql "DROP DATABASE IF EXISTS $DB"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S" "$ref/rupal-spikes/workspaces"
    ;;
esac
