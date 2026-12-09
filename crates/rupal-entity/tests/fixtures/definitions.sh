#!/usr/bin/env bash
# Regenerates crates/rupal-entity/tests/fixtures/definitions.json: content
# entity type definitions, base field definitions, configurable field storage,
# field type default settings and the SQL table mapping of the reference site
# (PHP Drupal 12.0.0-rc1, standard profile + spike S3 setup). Read-only.
# Run as root from the repository root.
# Agent worktrees are not mounted in the container, so the
# script is copied to /home/dev/rupal-ref/rupal-spikes/entity/ first.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
dest=/home/dev/rupal-ref/rupal-spikes/entity
mkdir -p "$dest"
cp "$here/definitions.php" "$dest/definitions.php"
chown -R dev:dev "$dest"
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/entity/definitions.php" > "$here/definitions.json.tmp"
mv "$here/definitions.json.tmp" "$here/definitions.json"
echo "wrote $here/definitions.json"
