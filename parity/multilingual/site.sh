#!/usr/bin/env bash
# Two-language scratch site for the phase 8 exit journeys
# (parity/multilingual/README.md). Run as root from the repository root:
#   parity/multilingual/site.sh        # install sites/ml-scratch (DB ml_scratch)
#   parity/multilingual/site.sh drop   # drop it
# site:install standard, `en language locale content_translation
# config_translation rupal_parity`, no remote translation source, then
# parity/content_translation/setup.php (German with the URL prefix `de`, the
# article type with translation enabled, node 1 in English) and
# `drush locale:import de` of parity/locale/de.po. Never on rupal-ref.
set -euo pipefail
cd "$(dirname "$0")/../.."
site="${ML_SITE:-ml-scratch}"
db="${ML_DB:-ml_scratch}"
ref=/home/dev/rupal-ref
drush() { su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://$site $*"; }

if [ "${1:-}" = drop ]; then
  docker exec ddev-rupal-ref-db mysql -uroot -proot -e "DROP DATABASE IF EXISTS $db" 2> /dev/null
  chmod -R u+w "$ref/web/sites/$site" 2> /dev/null || true
  rm -rf "$ref/web/sites/$site" "$ref/ml-setup.php" "$ref/ml-po"
  exit 0
fi

su - dev -c "cd ~/rupal-ref && ddev drush site:install standard -y --sites-subdir=$site \
  --db-url=mysql://root:root@db/$db --db-su=root --db-su-pw=root \
  --account-name=admin --account-pass=admin --site-name=Rupal"
chmod u+w "$ref/web/sites/$site" "$ref/web/sites/$site/settings.php"
cat >> "$ref/web/sites/$site/settings.php" << EOS
\$settings['rupal_parity_clock'] = 1767225600;
\$settings['file_public_path'] = 'sites/$site/files';
// The journeys restore a database snapshot before each side: no APCu items
// may outlive a restore (ChainedFastBackend would serve them).
foreach (['bootstrap', 'config', 'discovery'] as \$bin) {
  \$settings['cache']['bins'][\$bin] = 'cache.backend.database';
}
EOS
drush en -y language locale content_translation config_translation rupal_parity
# No remote translation source: imports come from the file below only.
drush cset -y locale.settings translation.import_enabled 0
drush cset -y locale.settings translation.use_source local
# No cron run after a response: it would run on one side only (fetch errors).
drush cset -y automated_cron.settings interval 0
cp parity/content_translation/setup.php "$ref/ml-setup.php"
chown dev:dev "$ref/ml-setup.php"
drush php:script ml-setup.php
mkdir -p "$ref/ml-po"
cp parity/locale/de.po "$ref/ml-po/"
chown -R dev:dev "$ref/ml-po"
drush locale:import de /var/www/html/ml-po/de.po
drush cr
# Warm PHP before run.sh takes its snapshot: the first anonymous pages after
# `drush cr` write the Twig cache prefix state (a uniqid()) and LocaleLookup's
# sources ("Create new account", which the locale journey translates).
web_port=$(docker port ddev-rupal-ref-web 80/tcp | head -1 | sed 's/.*://')
for p in /user/login /de/user/login; do
  curl --noproxy '*' -s -o /dev/null -H "Host: $site" "http://127.0.0.1:$web_port$p"
done
