#!/usr/bin/env bash
# The scratch site of the config form journeys: `standard`
# in its own database with rupal_parity (fixed clock), `update` uninstalled,
# like the shared reference site. PHP and Rupal serve the same database one
# after the other (`Host: cov-scratch`). Pages: parity/scenarios-html-config-forms.
#
#   scratch.sh up     create it (drops an existing one)
#   scratch.sh down   drop the database and the site folder
set -euo pipefail
S="${COV_SITE:-cov-scratch}"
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
    drush pm:install rupal_parity -y
    if drush pm:list --status=enabled --format=list | grep -qx update; then
      drush pm:uninstall update -y
    fi
    chmod u+w "$ref/web/sites/$S" "$ref/web/sites/$S/settings.php"
    echo "\$settings['file_public_path'] = 'sites/$S/files';" >> "$ref/web/sites/$S/settings.php"
    # A settings.php override, as settings.ddev.php of the reference site
    # has it: the "These values are overridden." message of
    # ConfigFormBase::checkConfigOverrides() on the logging page. Rupal does
    # not run the conditional `require` of settings.ddev.php, so the shared
    # site cannot show it.
    echo "\$config['system.logging']['error_level'] = 'verbose';" >> "$ref/web/sites/$S/settings.php"
    drush cr
    ;;
  down)
    sql "DROP DATABASE IF EXISTS $DB"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S"
    ;;
esac
