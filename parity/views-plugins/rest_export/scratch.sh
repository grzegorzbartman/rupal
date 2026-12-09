#!/usr/bin/env bash
# The REST export scratch site:
# `standard` in its own database with rest + serialization, three nodes and
# the wizard views of setup.php. Never the shared `db`.
#
#   scratch.sh up                 create it (drops an existing one)
#   scratch.sh config <out dir>   drush config:get of the views
#   scratch.sh down               drop the database and the site folder
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
S="${VR_SITE:-vrest-scratch}"
DB="${S//-/_}"
ref=/home/dev/rupal-ref
drush() { su - dev -c "cd $ref && ddev drush --uri=http://$S $*"; }
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -e "$1"; }
case "${1:?up|config|down}" in
  up)
    sql "DROP DATABASE IF EXISTS $DB"
    chmod -R u+w "$ref/web/sites/$S" 2> /dev/null || true
    rm -rf "$ref/web/sites/$S"
    su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=$S \
      --db-url=mysql://root:root@db/$DB --db-su=root --db-su-pw=root \
      --account-name=admin --account-pass=admin --account-mail=admin@example.com \
      --site-name=Rupal --site-mail=admin@example.com" > /dev/null
    drush pm:install rest serialization -y
    drush pm:uninstall update -y
    chmod u+w "$ref/web/sites/$S" "$ref/web/sites/$S/settings.php"
    echo "\$settings['file_public_path'] = 'sites/$S/files';" >> "$ref/web/sites/$S/settings.php"
    mkdir -p "$ref/rupal-spikes/views_rest"
    cp "$here/setup.php" "$ref/rupal-spikes/views_rest/"
    chown -R dev:dev "$ref/rupal-spikes/views_rest"
    drush php:script rupal-spikes/views_rest/setup.php
    drush cr
    ;;
  config)
    out="${2:?out dir}"
    mkdir -p "$out"
    for v in vr_both vr_rest vr_block vr_users vr_json; do
      drush config:get "views.view.$v" > "$out/views.view.$v.yml"
    done
    ;;
  down)
    sql "DROP DATABASE IF EXISTS $DB"
    chmod -R u+w "$ref/web/sites/$S" 2> /dev/null || true
    rm -rf "$ref/web/sites/$S" "$ref/rupal-spikes/views_rest"
    ;;
esac
