#!/bin/bash
# Regenerates the rupal-session fixtures from PHP Drupal 12.0.0-rc1 (PHP 8.5).
# Run as root from the repository root:
#   crates/rupal-session/tests/fixtures/generate.sh
# Needs the DDEV reference site rupal-ref. Writes nothing to the site.
# The worktree is not mounted in the containers: the script is copied
# to /home/dev/rupal-ref/rupal-spikes/.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
dir=/home/dev/rupal-ref/rupal-spikes
mkdir -p "$dir"
cp "$here/session.php" "$dir/rupal-sess.php"
chown -R dev:dev "$dir"
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/rupal-sess.php -- /var/www/html/rupal-spikes/rupal-sess-out.json"
cp "$dir/rupal-sess-out.json" "$here/session.json"
