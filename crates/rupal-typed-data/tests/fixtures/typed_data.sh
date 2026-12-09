#!/usr/bin/env bash
# Regenerates crates/rupal-typed-data/tests/fixtures/typed_data.json from PHP
# Drupal 12.0.0-rc1 (read-only). Run as root from the repository root.
# Agent worktrees are not mounted in the container.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
dest=/home/dev/rupal-ref/rupal-spikes/typed-data
mkdir -p "$dest"
cp "$here/typed_data.php" "$dest/typed_data.php"
chown -R dev:dev "$dest"
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/typed-data/typed_data.php" > "$here/typed_data.json.tmp"
mv "$here/typed_data.json.tmp" "$here/typed_data.json"
echo "wrote $here/typed_data.json"
