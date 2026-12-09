#!/usr/bin/env bash
# Content translation scratch site (docs/guides/modules/content_translation.md). Run as root from the repository root:
#   parity/content_translation/site.sh        # install sites/ct-scratch (DB ct_scratch)
#   parity/content_translation/site.sh drop   # drop it
# site:install standard, `en language content_translation rupal_parity`,
# then setup.php (German, the article type with translation enabled, one
# English article). Never on rupal-ref. Snapshot it with
# `LOC_DB=ct_scratch parity/locale/db.sh save <file>` before a journey.
set -euo pipefail
cd "$(dirname "$0")/../.."
site=ct-scratch
db=ct_scratch
ref=/home/dev/rupal-ref
drush() { su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://$site $*"; }

if [ "${1:-}" = drop ]; then
  docker exec ddev-rupal-ref-db mysql -uroot -proot -e "DROP DATABASE IF EXISTS $db" 2> /dev/null
  chmod -R u+w "$ref/web/sites/$site" 2> /dev/null || true
  rm -rf "$ref/web/sites/$site" "$ref/ct-setup.php"
  exit 0
fi

su - dev -c "cd ~/rupal-ref && ddev drush site:install standard -y --sites-subdir=$site \
  --db-url=mysql://root:root@db/$db --db-su=root --db-su-pw=root \
  --account-name=admin --account-pass=admin --site-name=Rupal"
chmod u+w "$ref/web/sites/$site" "$ref/web/sites/$site/settings.php"
cat >> "$ref/web/sites/$site/settings.php" << EOS
\$settings['rupal_parity_clock'] = 1767225600;
\$settings['file_public_path'] = 'sites/$site/files';
EOS
drush en -y language content_translation rupal_parity
cp parity/content_translation/setup.php "$ref/ct-setup.php"
chown dev:dev "$ref/ct-setup.php"
drush php:script ct-setup.php
drush cr
