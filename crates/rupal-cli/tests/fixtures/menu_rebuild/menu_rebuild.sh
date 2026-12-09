#!/usr/bin/env bash
# The menu rebuild golden (`crates/rupal-cli/tests/menu_rebuild.rs`): a
# scratch `standard` site (own database) with the
# menu_link_content links of setup.php; `menu_tree` and the link tables
# before and after `drush cr` (MenuLinkManager::rebuild()).
# Run as root on the host; the reference site must run (scripts/env-up.sh).
#
#   menu_rebuild.sh golden    writes before.json and after.json here
#   menu_rebuild.sh cleanup   drops the scratch site
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
S="${MENU_REBUILD_SITE:-menu-rebuild}"
DB="${S//-/_}"
ref=/home/dev/rupal-ref
work="$ref/rupal-spikes/menu-rebuild"
drush() { su - dev -c "cd $ref && ddev drush --uri=http://$S $*"; }
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -e "$1" 2>/dev/null; }
down() {
  sql "DROP DATABASE IF EXISTS $DB"
  chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
  rm -rf "$ref/web/sites/$S" "$work"
}
case "${1:?golden|cleanup}" in
  golden)
    down
    su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=$S \
      --db-url=mysql://root:root@db/$DB --db-su=root --db-su-pw=root \
      --account-name=admin --account-pass=admin --account-mail=admin@example.com \
      --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
    mkdir -p "$work"
    cp "$here/setup.php" "$here/dump.php" "$work/"
    chown -R dev:dev "$work"
    drush php:script rupal-spikes/menu-rebuild/setup.php
    drush php:script rupal-spikes/menu-rebuild/dump.php > "$here/before.json"
    drush cr > /dev/null 2>&1
    drush php:script rupal-spikes/menu-rebuild/dump.php > "$here/after.json"
    echo "before.json and after.json written; scratch site $S kept (cleanup drops it)"
    ;;
  cleanup)
    down
    ;;
esac
