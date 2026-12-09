#!/usr/bin/env bash
# The default views scratch site (Phase 6.4): `standard` in its own database, workflows + content_moderation +
# rupal_parity enabled, `update` uninstalled, the data of setup.php
# (articles with moderation states and drafts, files with usage, the
# `promoted_content` view enabled; comment + the
# comment_base recipe, the comments of comments.php and the
# `comments_recent` block, the fixed clock 1796200000 of rupal_parity;
# the content blocks of blocks.php).
# PHP and Rupal serve the same database
# one after the other (Host header). Never run against the shared `db`.
#
#   scratch.sh up     create it (drops an existing one)
#   scratch.sh down   drop the database and the site folder
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
S="${DV_SITE:-vd-scratch}"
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
    drush pm:install workflows content_moderation rupal_parity -y
    drush pm:uninstall update -y
    chmod u+w "$ref/web/sites/$S" "$ref/web/sites/$S/settings.php"
    echo "\$settings['file_public_path'] = 'sites/$S/files';" >> "$ref/web/sites/$S/settings.php"
    echo "\$settings['rupal_parity_clock'] = 1796200000;" >> "$ref/web/sites/$S/settings.php"
    mkdir -p "$ref/rupal-spikes/default_views"
    cp "$here/setup.php" "$here/comments.php" "$here/blocks.php" "$ref/rupal-spikes/default_views/"
    cp "$here/../journeys/comment/setup.php" "$ref/rupal-spikes/default_views/comment_field.php"
    chown -R dev:dev "$ref/rupal-spikes/default_views"
    drush php:script rupal-spikes/default_views/setup.php
    drush pm:install comment -y
    drush recipe core/recipes/comment_base
    drush php:script rupal-spikes/default_views/comment_field.php
    drush php:script rupal-spikes/default_views/comments.php
    drush php:script rupal-spikes/default_views/blocks.php
    drush cr
    ;;
  down)
    sql "DROP DATABASE IF EXISTS $DB"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S" "$ref/rupal-spikes/default_views"
    ;;
esac
