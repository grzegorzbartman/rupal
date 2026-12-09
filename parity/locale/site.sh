#!/usr/bin/env bash
# Interface translation scratch site (docs/guides/modules/locale.md). Run as root from the repository root:
#   parity/locale/site.sh            # install sites/loc-scratch (DB loc_scratch)
#   parity/locale/site.sh drop       # drop it
# The recipe of parity/language plus `locale`: site:install standard,
# `en language locale rupal_parity`, no remote translation sources (never a
# network download), parity/language/setup.php (de, pl, article type, an
# English and a German node), then `drush locale:import` of the
# handcrafted files parity/locale/de.po and parity/locale/pl.po. Never on
# rupal-ref.
set -euo pipefail
cd "$(dirname "$0")/../.."
site=loc-scratch
db=loc_scratch
ref=/home/dev/rupal-ref
drush() { su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://$site $*"; }

if [ "${1:-}" = drop ]; then
  docker exec ddev-rupal-ref-db mysql -uroot -proot -e "DROP DATABASE IF EXISTS $db" 2> /dev/null
  chmod -R u+w "$ref/web/sites/$site" 2> /dev/null || true
  rm -rf "$ref/web/sites/$site" "$ref/loc-setup.php" "$ref/loc-po" /var/www/html/loc-po
  exit 0
fi

su - dev -c "cd ~/rupal-ref && ddev drush site:install standard -y --sites-subdir=$site \
  --db-url=mysql://root:root@db/$db --db-su=root --db-su-pw=root \
  --account-name=admin --account-pass=admin --site-name=Rupal"
chmod u+w "$ref/web/sites/$site" "$ref/web/sites/$site/settings.php"
cat >> "$ref/web/sites/$site/settings.php" << EOF
\$settings['rupal_parity_clock'] = 1767225600;
\$settings['file_public_path'] = 'sites/$site/files';
EOF
drush en -y language locale rupal_parity
# No remote translation source: imports come from the files below only.
drush cset -y locale.settings translation.import_enabled 0
drush cset -y locale.settings translation.use_source local
cp parity/language/setup.php "$ref/loc-setup.php"
chown dev:dev "$ref/loc-setup.php"
drush php:script loc-setup.php
mkdir -p "$ref/loc-po"
cp parity/locale/de.po parity/locale/pl.po "$ref/loc-po/"
chown -R dev:dev "$ref/loc-po"
