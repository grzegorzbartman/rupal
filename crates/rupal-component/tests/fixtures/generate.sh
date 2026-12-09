#!/usr/bin/env bash
# Regenerates the golden fixtures of rupal-component from PHP Drupal 12.0.0-rc1
# (DDEV reference site, PHP 8.5). Run as root on the host, from the repo root:
#   crates/rupal-component/tests/fixtures/generate.sh
# The worktree is not mounted in the container: copy the script into
# the DDEV project, run it there, copy the JSON back.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ref="${RUPAL_REF_DIR:-/home/dev/rupal-ref}"
work="$ref/rupal-spikes/component-utility"
mkdir -p "$work/out"
cp "$here/generate.php" "$work/generate.php"
chown -R dev:dev "$work"
su - dev -c "cd $ref && ddev exec php rupal-spikes/component-utility/generate.php rupal-spikes/component-utility/out"
cp "$work"/out/*.json "$here/"
