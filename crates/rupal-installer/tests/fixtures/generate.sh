#!/usr/bin/env bash
# Makes the installer goldens from PHP Drupal 12.0.0-rc1 (DDEV reference project).
# Never touches the reference site's database: drush installs into the scratch
# database inst_php with --sites-subdir=inst-php.
#   minimal.mysql.json  the database after `drush site:install minimal` (dump.php)
#   schemas.json        Schema API arrays of the install (schemas.php)
#   standard.mysql.json, schemas.standard.json  the same for `generate.sh standard`
#                       (database std_php, site std-php)
# Usage: crates/rupal-installer/tests/fixtures/generate.sh [minimal|standard]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ref=/home/dev/rupal-ref
profile="${1:-minimal}"
case "$profile" in
  minimal) db=inst_php; subdir=inst-php; schemas=schemas.json ;;
  standard) db=std_php; subdir=std-php; schemas=schemas.standard.json ;;
  *) echo "unknown profile $profile" >&2; exit 1 ;;
esac
"$here/db.sh" reset "$db"
had_sites_php=0
[ -f "$ref/web/sites/sites.php" ] && had_sites_php=1
su - dev -c "cd $ref && ddev drush site:install $profile -y --sites-subdir=$subdir \
  --db-url=mysql://root:root@db/$db --account-name=admin --account-pass=admin \
  --account-mail=admin@example.com --site-name=Rupal --site-mail=admin@example.com"
# Drush writes sites/sites.php for a sites-subdir install.
if [ "$had_sites_php" = 0 ] && [ -f "$ref/web/sites/sites.php" ]; then
  echo "note: drush created $ref/web/sites/sites.php (empty \$sites); remove it if it was not there" >&2
fi
"$here/db.sh" dump "$db" > "$here/$profile.mysql.json"
docker cp "$here/schemas.php" "ddev-rupal-ref-web:/tmp/$subdir-schemas.php"
docker exec -u "$(id -u dev)" -w /var/www/html ddev-rupal-ref-web \
  vendor/bin/drush --uri="http://$subdir" php:script "/tmp/$subdir-schemas.php" > "$here/$schemas"
# The installer's declared hook_schema data (src/hook_schema_data.rs) is
# compared with these goldens by tests/parity.rs
# (declared_hook_schema_matches_php: node, user, menu_tree, router from
# minimal; file, layout_builder from standard).
echo "goldens written to $here"
