#!/usr/bin/env bash
# The content moderation scratch site: `standard` in
# its own database, workflows + content_moderation + rupal_parity enabled,
# `update` uninstalled, the `editorial` workflow (standard's optional config)
# applied to the `article` type (setup.php). PHP and Rupal serve the same
# database one after the other (Host header).
#
#   scratch.sh up     create it (drops an existing one)
#   scratch.sh down   drop the database and the site folder
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
S="${CM_SITE:-wf-scratch}"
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
    drush pm:install workflows content_moderation rupal_parity -y
    drush pm:uninstall update -y
    mkdir -p "$ref/rupal-spikes/content_moderation"
    cp "$here/setup.php" "$here/setup_entities.php" "$ref/rupal-spikes/content_moderation/"
    chown -R dev:dev "$ref/rupal-spikes/content_moderation"
    drush php:script rupal-spikes/content_moderation/setup.php
    # CM_ENTITIES=1: media, and editorial over tags, basic and image
    # (entity_forms.py).
    if [ -n "${CM_ENTITIES:-}" ]; then
      drush pm:install media -y
      drush php:script rupal-spikes/content_moderation/setup_entities.php
    fi
    chmod u+w "$ref/web/sites/$S" "$ref/web/sites/$S/settings.php"
    echo "\$settings['file_public_path'] = 'sites/$S/files';" >> "$ref/web/sites/$S/settings.php"
    drush cr
    ;;
  down)
    sql "DROP DATABASE IF EXISTS $DB"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S" "$ref/rupal-spikes/content_moderation"
    ;;
esac
