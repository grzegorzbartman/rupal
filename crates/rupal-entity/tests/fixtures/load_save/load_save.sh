#!/usr/bin/env bash
# Load/save parity (Phase 3 exit criterion), PHP side, MySQL. Run as root
# from the repository root. Never touches the reference site's `db`.
#
#   load_save.sh up     drush si standard into `ls_scratch_php` (site
#                       sites/ls-scratch), modules comment media workflows
#                       content_moderation workspaces, the recipes comment_base,
#                       document_media_type, basic_block_type, ../save/setup.php,
#                       the comment field, content.php; snapshot `ls_scratch_base`
#   load_save.sh run    reset `ls_scratch_php` and `ls_scratch_rust` from the
#                       snapshot, run scenario.json with PHP on `ls_scratch_php`,
#                       print RUPAL_LOAD_SAVE_MYSQL for
#                       `cargo test -p rupal-entity --test live_load_save`
#   load_save.sh down   drop the three databases and the site folder
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ref=/home/dev/rupal-ref
S=ls-scratch
dest="$ref/rupal-spikes/load-save"
run() { su - dev -c "cd $ref && $*"; }
drush() { run "ddev drush --uri=http://$S $*"; }
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -e "$1"; }
copy() {
  sql "DROP DATABASE IF EXISTS $2; CREATE DATABASE $2"
  docker exec ddev-rupal-ref-db sh -c "mysqldump -uroot -proot --single-transaction $1 | mysql -uroot -proot $2"
}
stage() {
  mkdir -p "$dest/load_save" "$dest/save"
  cp "$here"/*.php "$here"/scenario.json "$dest/load_save/"
  cp "$here"/../save/boot.inc.php "$here"/../save/setup.php "$dest/save/"
  cp "$here"/../../../../../parity/journeys/comment/setup.php "$dest/load_save/comment_field.php"
  chown -R dev:dev "$ref/rupal-spikes"
}
case "${1:?up|run|down}" in
  up)
    sql "DROP DATABASE IF EXISTS ls_scratch_php"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S"
    had_sites_php=0
    [ -f "$ref/web/sites/sites.php" ] && had_sites_php=1
    run "ddev drush site:install standard -y --sites-subdir=$S \
      --db-url=mysql://root:root@db/ls_scratch_php --db-su=root --db-su-pw=root \
      --account-name=admin --account-pass=admin --account-mail=admin@example.com \
      --site-name=LoadSave --site-mail=admin@example.com" > /dev/null
    if [ "$had_sites_php" = 0 ]; then rm -f "$ref/web/sites/sites.php"; fi
    stage
    drush pm:install comment media workflows content_moderation workspaces -y
    drush recipe core/recipes/comment_base
    drush recipe core/recipes/document_media_type
    drush recipe core/recipes/basic_block_type
    run "ddev exec php rupal-spikes/load-save/save/setup.php sites/$S"
    drush php:script rupal-spikes/load-save/load_save/comment_field.php
    run "ddev exec php rupal-spikes/load-save/load_save/content.php sites/$S"
    drush cr
    copy ls_scratch_php ls_scratch_base
    ;;
  run)
    stage
    copy ls_scratch_base ls_scratch_php
    copy ls_scratch_base ls_scratch_rust
    run "ddev exec php rupal-spikes/load-save/load_save/load_save.php sites/$S rupal-spikes/load-save/load_save/scenario.json"
    p=$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')
    echo "RUPAL_LOAD_SAVE_MYSQL='mysql://root:root@127.0.0.1:$p/ls_scratch_php|mysql://root:root@127.0.0.1:$p/ls_scratch_rust'"
    ;;
  down)
    sql "DROP DATABASE IF EXISTS ls_scratch_php; DROP DATABASE IF EXISTS ls_scratch_base; DROP DATABASE IF EXISTS ls_scratch_rust"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S" "$dest"
    ;;
esac
