#!/usr/bin/env bash
# PHP's hook_help() texts of a scratch site
# `hlp-scratch` (database `hlp_scratch`) with the
# modules enabled, `help_texts_modules.php` run read-only by drush, the
# site dropped at the end. Never runs against the shared `db`.
#
#   help_texts_modules.sh > help_texts_modules.json
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
S=hlp-scratch
DB=hlp_scratch
ref=/home/dev/rupal-ref
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -e "$1" 2>/dev/null; }
drush() { su - dev -c "cd $ref && ddev drush --uri=http://$S $*"; }
down() {
  sql "DROP DATABASE IF EXISTS $DB"
  chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
  rm -rf "$ref/web/sites/$S" "$ref/rupal-spikes/help_texts"
}
down
trap down EXIT
su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=$S \
  --db-url=mysql://root:root@db/$DB --db-su=root --db-su-pw=root \
  --account-name=admin --account-pass=admin --account-mail=admin@example.com \
  --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
# the site folder must exist, else drush works on sites/default.
test -f "$ref/web/sites/$S/settings.php"
drush pm:install -y ckeditor5 comment workflows content_moderation language locale \
  content_translation config_translation contextual editor file serialization jsonapi \
  basic_auth rest layout_discovery layout_builder media media_library menu_ui \
  menu_link_content migrate responsive_image views views_ui workspaces workspaces_ui \
  field_ui config > /dev/null 2>&1
mkdir -p "$ref/rupal-spikes/help_texts"
cp "$here/help_texts_modules.php" "$ref/rupal-spikes/help_texts/"
chown -R dev:dev "$ref/rupal-spikes/help_texts"
drush php:script rupal-spikes/help_texts/help_texts_modules.php
