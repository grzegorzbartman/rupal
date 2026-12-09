#!/usr/bin/env bash
# The scratch site of the journeys of the remaining 501 routes of the
# standard site:
# `standard` in its own database with rupal_parity's fixed clock. PHP and
# Rupal serve the same database one after the other (`Host: s501-scratch`).
#
#   scratch.sh up     create it (drops an existing one)
#   scratch.sh down   drop the database and the site folder
set -euo pipefail
S="${S501_SITE:-s501-scratch}"
DB="${S//-/_}"
CLOCK="${S501_CLOCK:-1767225600}"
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
    chmod u+w "$ref/web/sites/$S" "$ref/web/sites/$S/settings.php"
    {
      echo "\$settings['file_public_path'] = 'sites/$S/files';"
      echo "\$settings['rupal_parity_clock'] = $CLOCK;"
    } >> "$ref/web/sites/$S/settings.php"
    drush cset -y automated_cron.settings interval 0
    drush cr
    ;;
  down)
    sql "DROP DATABASE IF EXISTS $DB"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S"
    ;;
esac
