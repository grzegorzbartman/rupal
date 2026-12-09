#!/usr/bin/env bash
# Regenerate the aggregation goldens of rupal-asset
# with PHP Drupal 12.0.0-rc1. Run as root on the host; the DDEV reference
# site must run (scripts/env-up.sh). The worktree is not mounted in the
# container: the scripts are copied to the DDEV project.
#
# Outputs (in this folder):
#   js-min.json.gz      Peast compact rendering of the non-minified JS files of
#                       core/misc and default_admin (sources included)
#   aggregates.json.gz  aggregate URLs and controller bodies (sha256) for the
#                       library sets of ../pages.json (hash salt
#                       "rupal-aggregate-fixture"; nothing is written to the site)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work=/home/dev/rupal-ref/rupal-spikes/agg-fixtures
web=/home/dev/rupal-ref/web
rm -rf "$work"; mkdir -p "$work"
cp "$here/generate-js.php" "$here/generate-aggregates.php" "$here/../pages.json" "$work/"
(cd "$web" && ls core/misc/*.js core/misc/*/*.js core/themes/default_admin/js/*.js \
  core/themes/default_admin/migration/js/*.js | grep -v '\.min\.js' | tr '\n' ' ') > "$work/paths.txt"
chown -R dev:dev "$work"
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/agg-fixtures/generate-js.php -- /var/www/html/rupal-spikes/agg-fixtures/js-min.json \$(cat rupal-spikes/agg-fixtures/paths.txt)"
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/agg-fixtures/generate-aggregates.php -- /var/www/html/rupal-spikes/agg-fixtures/aggregates.json /var/www/html/rupal-spikes/agg-fixtures/pages.json"
gzip -9 -n -c "$work/js-min.json" > "$here/js-min.json.gz"
gzip -9 -n -c "$work/aggregates.json" > "$here/aggregates.json.gz"
rm -rf "$work"
