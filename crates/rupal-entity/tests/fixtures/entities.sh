#!/usr/bin/env bash
# Regenerates crates/rupal-entity/tests/fixtures/entities.json: toArray() of
# PHP-created entities of the reference site (read-only). Run as root from the
# repository root (the script is copied into the project).
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
dest=/home/dev/rupal-ref/rupal-spikes/entity
mkdir -p "$dest"
cp "$here/entities.php" "$dest/entities.php"
chown -R dev:dev "$dest"
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/entity/entities.php" > "$here/entities.json.tmp"
mv "$here/entities.json.tmp" "$here/entities.json"
echo "wrote $here/entities.json"
