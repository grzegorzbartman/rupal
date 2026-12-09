#!/usr/bin/env bash
# Regenerates modules/link/tests/fixtures/link.json from PHP Drupal 12.0.0-rc1
# (DDEV reference site). Run as root from the repository root:
#   modules/link/tests/fixtures/generate.sh
# Agent worktrees are not mounted in the container, so the
# script is copied to /home/dev/rupal-ref/rupal-spikes/link/ first.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
dest=/home/dev/rupal-ref/rupal-spikes/link
mkdir -p "$dest"
cp "$here/generate.php" "$dest/generate.php"
chown -R dev:dev "$dest"
su - dev -c "cd ~/rupal-ref && ddev exec php rupal-spikes/link/generate.php" > "$here/link.json.tmp"
mv "$here/link.json.tmp" "$here/link.json"
echo "wrote $here/link.json"
