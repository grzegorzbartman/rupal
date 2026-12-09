#!/usr/bin/env bash
# Regenerates a golden fixture of crates/rupal-field from the reference site
# (PHP Drupal 12.0.0-rc1). Read-only scripts only. Run as root from the
# repository root:
#   crates/rupal-field/tests/fixtures/gen.sh <name> [site]
# <name> is a PHP script in this folder (field_types, field_definitions,
# formatters); [site] is the DDEV project folder (default: rupal-ref;
# rupal-ref-postgres for PostgreSQL). Output: <name>[.<site>].json.
# Agent worktrees are not mounted in the container, so the
# script is copied to /home/dev/<site>/rupal-spikes/field/ first.
set -euo pipefail
name="$1"
site="${2:-rupal-ref}"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
dest="/home/dev/$site/rupal-spikes/field"
mkdir -p "$dest"
cp "$here/$name.php" "$dest/$name.php"
chown -R dev:dev "$dest"
out="$here/$name.json"
if [ "$site" != "rupal-ref" ]; then
  out="$here/$name.${site#rupal-ref-}.json"
fi
su - dev -c "cd ~/$site && ddev drush php:script rupal-spikes/field/$name.php" > "$out.tmp"
mv "$out.tmp" "$out"
echo "wrote $out"
