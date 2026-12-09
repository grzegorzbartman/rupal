#!/usr/bin/env bash
# Regenerates modules/link/tests/fixtures/plugins.json (the plugin definitions
# of the `link` module in PHP Drupal 12.0.0-rc1). Run as root from the
# repository root: modules/link/tests/fixtures/plugins.sh
# Agent worktrees are not mounted in the container, so the
# script is copied to /home/dev/rupal-ref/rupal-spikes/link/ first.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
dest=/home/dev/rupal-ref/rupal-spikes/link
mkdir -p "$dest"
cp "$here/plugins.php" "$dest/plugins.php"
chown -R dev:dev "$dest"
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/link/plugins.php" > "$here/plugins.json.tmp"
mv "$here/plugins.json.tmp" "$here/plugins.json"
echo "wrote $here/plugins.json"
