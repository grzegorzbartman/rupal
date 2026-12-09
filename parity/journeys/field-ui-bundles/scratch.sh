#!/usr/bin/env bash
# The scratch sites of the Field UI bundle journey: `standard` in its own database `fui_scratch`
# (PHP, reached with `Host: fui-scratch`), its pristine snapshot `fui_base`,
# and the copy `fui_rupal` that Rupal serves (`RUPAL_DATABASE_URL`). Never the
# shared `db`.
#
#   scratch.sh up        install the PHP site (drops an existing one) and snapshot it
#   scratch.sh copy      fui_base -> fui_rupal (drops an existing copy)
#   scratch.sh reset     fui_base -> fui_scratch (PHP starts again)
#   scratch.sh down      drop the three databases and the site folder
set -euo pipefail
S="${FUI_SITE:-fui-scratch}"
DB="${S//-/_}"
BASE="${FUI_BASE:-fui_base}"
COPY="${FUI_COPY:-fui_rupal}"
ref=/home/dev/rupal-ref
drush() { su - dev -c "cd $ref && ddev drush --uri=http://$S $*"; }
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -e "$1" 2>/dev/null; }
clone() {
  sql "DROP DATABASE IF EXISTS $2"
  sql "CREATE DATABASE $2"
  docker exec ddev-rupal-ref-db sh -c "mysqldump -uroot -proot --single-transaction $1 2>/dev/null | mysql -uroot -proot $2 2>/dev/null"
}
case "${1:?up|copy|reset|down}" in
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
    # Drupal 12's standard has no vocabulary and one block type: the journey's
    # bundles (`fu_second` is the target of the re-use steps).
    drush php:eval "\"foreach (['fu_tags' => 'FU Tags', 'fu_second' => 'FU Second'] as \\\$id => \\\$l) { \\\\Drupal\\\\taxonomy\\\\Entity\\\\Vocabulary::create(['vid' => \\\$id, 'name' => \\\$l])->save(); } \\\\Drupal\\\\block_content\\\\Entity\\\\BlockContentType::create(['id' => 'fu_second', 'label' => 'FU Second'])->save();\""
    drush php:eval "\"foreach (['fu_page' => 'FU Page', 'fu_second' => 'FU Second'] as \\\$id => \\\$l) { \\\\Drupal\\\\node\\\\Entity\\\\NodeType::create(['type' => \\\$id, 'name' => \\\$l])->save(); }\""
    drush cr
    clone "$DB" "$BASE"
    ;;
  copy) clone "$BASE" "$COPY" ;;
  reset)
    clone "$BASE" "$DB"
    # PHP-FPM's APCu still holds the chained fast cache items of the last
    # run: a cache rebuild moves the last write timestamp past them.
    drush cr > /dev/null 2>&1
    ;;
  down)
    sql "DROP DATABASE IF EXISTS $DB"
    sql "DROP DATABASE IF EXISTS $BASE"
    sql "DROP DATABASE IF EXISTS $COPY"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S"
    ;;
esac
