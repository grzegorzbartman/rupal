#!/usr/bin/env bash
# The scratch site of the cron and update journeys:
# `standard` in its own database with `update` (drush site:install installs
# it, as the installer form does by default) and rupal_parity with a fixed
# clock. PHP and Rupal serve the same database one after the other
# (`Host: upd-scratch`). The release history comes from the fixture server
# (`fixture_server.py`, http://172.17.0.1:8516), never from drupal.org.
#
#   scratch.sh up     create it (drops an existing one)
#   scratch.sh down   drop the database and the site folder
set -euo pipefail
S="${UPD_SITE:-upd-scratch}"
DB="${S//-/_}"
CLOCK="${UPD_CLOCK:-1767225600}"
FIXTURES="${UPD_FIXTURES:-http://172.17.0.1:8516/current}"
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
    drush pm:install rupal_parity -y
    drush pm:list --status=enabled --format=list | grep -qx update || drush pm:install update -y
    chmod u+w "$ref/web/sites/$S" "$ref/web/sites/$S/settings.php"
    {
      echo "\$settings['file_public_path'] = 'sites/$S/files';"
      echo "\$settings['rupal_parity_clock'] = $CLOCK;"
    } >> "$ref/web/sites/$S/settings.php"
    drush cset -y update.settings fetch.url "$FIXTURES"
    drush cr
    ;;
  down)
    sql "DROP DATABASE IF EXISTS $DB"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S"
    ;;
esac
