#!/usr/bin/env bash
# The media scratch site: `standard` in its own
# database, media + media_library + rupal_parity enabled, `update`
# uninstalled, then setup.php (article type, field_media, 3 media, 1 node).
# PHP and Rupal serve the same database one after the other (Host header).
#
#   scratch.sh up     create it (drops an existing one)
#   scratch.sh down   drop the database and the site folder
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
S="${MEDIA_SITE:-media-scratch}"
DB="${S//-/_}"
ref=/home/dev/rupal-ref
drush() { su - dev -c "cd $ref && ddev drush --uri=http://$S $*"; }
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -e "$1" 2>/dev/null; }
case "${1:?up|down}" in
  up)
    sql "DROP DATABASE IF EXISTS $DB"
    rm -rf "$ref/web/sites/$S"
    su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=$S \
      --db-url=mysql://root:root@db/$DB --db-su=root --db-su-pw=root \
      --account-name=admin --account-pass=admin --account-mail=admin@example.com \
      --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
    drush pm:install media media_library rupal_parity -y
    drush pm:uninstall update -y
    mkdir -p "$ref/rupal-spikes/media"
    cp "$here/setup.php" "$ref/rupal-spikes/media/setup.php"
    chown -R dev:dev "$ref/rupal-spikes/media"
    drush php:script rupal-spikes/media/setup.php
    chmod u+w "$ref/web/sites/$S" "$ref/web/sites/$S/settings.php"
    echo "\$settings['file_public_path'] = 'sites/$S/files';" >> "$ref/web/sites/$S/settings.php"
    drush cr
    ;;
  down)
    sql "DROP DATABASE IF EXISTS $DB"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S"
    ;;
esac
