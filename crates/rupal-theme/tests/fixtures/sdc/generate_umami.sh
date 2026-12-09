#!/usr/bin/env bash
# Regenerate sdc-umami.json (umami theme components) on a
# demo_umami scratch site of the reference project (never the shared `db`):
#   docker exec -u <dev uid> -w /var/www/html ddev-rupal-ref-web vendor/bin/drush -y \
#     site:install demo_umami --sites-subdir=<site> --db-url=mysql://root:root@db/<db> \
#     --db-su=root --db-su-pw=root --account-name=admin --account-pass=admin
#   generate_umami.sh <site>
# Drop the site afterwards (its folder under web/sites and its database).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
site="${1:?usage: generate_umami.sh <site>}"
work=/home/dev/rupal-ref/rupal-spikes/sdc
mkdir -p "$work"; cp "$here/generate_umami.php" "$work/"
chown -R dev:dev /home/dev/rupal-ref/rupal-spikes
docker exec -u "$(id -u dev)" -w /var/www/html ddev-rupal-ref-web vendor/bin/drush --uri="http://$site" \
  php:script rupal-spikes/sdc/generate_umami.php -- /var/www/html/rupal-spikes/sdc/sdc-umami.json
cp "$work/sdc-umami.json" "$here/sdc-umami.json"
