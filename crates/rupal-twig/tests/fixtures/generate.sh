#!/usr/bin/env bash
# Regenerate the golden HTML fixtures of rupal-twig with PHP Twig (Drupal 12.0.0-rc1).
# Run as root on the host. The DDEV site must run (scripts/env-up.sh).
# The worktree is not mounted in the container, so copy the cases to the DDEV project.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work=/home/dev/rupal-ref/spike-s1
rm -rf "$work"
mkdir -p "$work/cases" "$work/semantics/templates"
cp "$here"/*.json "$work/cases/"
cp "$here"/semantics/*.json "$work/semantics/"
cp "$here"/semantics/templates/*.twig "$work/semantics/templates/"
cp "$here/generate.php" "$work/"
chown -R dev:dev "$work"
su - dev -c "cd ~/rupal-ref && ddev exec php spike-s1/generate.php spike-s1/cases"
su - dev -c "cd ~/rupal-ref && ddev exec php spike-s1/generate.php spike-s1/semantics spike-s1/semantics/templates"
cp "$work"/cases/*.html "$here/"
cp "$work"/semantics/*.html "$here/semantics/"
