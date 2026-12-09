#!/usr/bin/env bash
# Regenerates the rupal-render golden fixtures from PHP Drupal 12.0.0-rc1
# (DDEV reference site). Run as root from the repo root.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ref=/home/dev/rupal-ref
work="$ref/rupal-spikes/render"
mkdir -p "$work/out"
cp "$here/generate.php" "$work/"
chown -R dev:dev "$work"
su - dev -c "cd $ref && ddev drush php:script rupal-spikes/render/generate.php /var/www/html/rupal-spikes/render/out"
for f in render_cases render_partial render_cache element_info children_order; do
  test -s "$work/out/$f.json"
  cp "$work/out/$f.json" "$here/$f.json"
done
