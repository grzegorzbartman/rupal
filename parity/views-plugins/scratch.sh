#!/usr/bin/env bash
# The views plugins scratch site (Phase 6.1/6.3): `standard` in its own database with rupal_parity, the data of
# setup.php (articles and pages by four authors over two years, a tags
# hierarchy, roles). The plugin goldens (`modules/views/tests/fixtures/
# plugins_matrix.php`) and the Views UI journey run here. PHP and Rupal
# serve the same database one after the other (Host header). Never run
# against the shared `db`.
#
#   scratch.sh up     create it (drops an existing one)
#   scratch.sh down   drop the database and the site folder
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
S="${VP_SITE:-vp-scratch}"
DB="${S//-/_}"
ref=/home/dev/rupal-ref
drush() { su - dev -c "cd $ref && ddev drush --uri=http://$S $*"; }
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -e "$1"; }
case "${1:?up|down}" in
  up)
    sql "DROP DATABASE IF EXISTS $DB"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S"
    su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=$S \
      --db-url=mysql://root:root@db/$DB --db-su=root --db-su-pw=root \
      --account-name=admin --account-pass=admin --account-mail=admin@example.com \
      --site-name=Rupal --site-mail=admin@example.com" > /dev/null
    drush pm:install rupal_parity -y
    drush pm:uninstall update -y
    chmod u+w "$ref/web/sites/$S" "$ref/web/sites/$S/settings.php"
    echo "\$settings['file_public_path'] = 'sites/$S/files';" >> "$ref/web/sites/$S/settings.php"
    echo "\$settings['rupal_parity_clock'] = 1796200000;" >> "$ref/web/sites/$S/settings.php"
    mkdir -p "$ref/rupal-spikes/views_plugins"
    cp "$here/setup.php" "$ref/rupal-spikes/views_plugins/"
    chown -R dev:dev "$ref/rupal-spikes/views_plugins"
    drush php:script rupal-spikes/views_plugins/setup.php
    drush cr
    ;;
  down)
    sql "DROP DATABASE IF EXISTS $DB"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S" "$ref/rupal-spikes/views_plugins"
    ;;
esac
