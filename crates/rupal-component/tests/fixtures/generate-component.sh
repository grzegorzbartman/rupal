#!/usr/bin/env bash
# Regenerates the golden fixtures of rupal-component for Graph, Uuid,
# Transliteration, Gettext, Datetime and Diff from PHP Drupal 12.0.0-rc1
# (DDEV reference site, PHP 8.5). Run as root on the host, from the repo root:
#   crates/rupal-component/tests/fixtures/generate-component.sh [part ...]
# The worktree is not mounted in the container: copy the script into
# the DDEV project, run it there, copy the JSON back.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ref="${RUPAL_REF_DIR:-/home/dev/rupal-ref}"
work="$ref/rupal-spikes/component"
rm -rf "$work/out"
mkdir -p "$work/out"
cp "$here/generate_component.php" "$work/generate_component.php"
chown -R dev:dev "$work"
su - dev -c "cd $ref && ddev exec php rupal-spikes/component/generate_component.php rupal-spikes/component/out $*"
cp "$work"/out/*.json "$here/"
