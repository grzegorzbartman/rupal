#!/usr/bin/env bash
# Regenerate the URL generator fixture (url.json) with PHP Drupal 12.0.0-rc1.
# Run as root on the host; the DDEV reference site must run (scripts/env-up.sh).
# The worktree is not mounted in the container: the script is copied.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work=/home/dev/rupal-ref/rupal-spikes/url
rm -rf "$work"; mkdir -p "$work"; cp "$here/generate.php" "$work/"
chown -R dev:dev /home/dev/rupal-ref/rupal-spikes
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/url/generate.php -- /var/www/html/rupal-spikes/url/url.json"
cp "$work/url.json" "$here/url.json"
