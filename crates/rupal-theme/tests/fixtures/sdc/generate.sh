#!/usr/bin/env bash
# Regenerate sdc.json (single-directory components and icons)
# with PHP Drupal 12.0.0-rc1. Run as root on the host; the DDEV reference site
# must run (scripts/env-up.sh). The script is copied into the site.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work=/home/dev/rupal-ref/rupal-spikes/sdc
rm -rf "$work"; mkdir -p "$work"; cp "$here/generate.php" "$work/"
chown -R dev:dev /home/dev/rupal-ref/rupal-spikes
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/sdc/generate.php -- /var/www/html/rupal-spikes/sdc/sdc.json"
cp "$work/sdc.json" "$here/sdc.json"
