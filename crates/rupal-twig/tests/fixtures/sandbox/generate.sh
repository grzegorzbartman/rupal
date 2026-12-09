#!/usr/bin/env bash
# Golden data for the Twig sandbox policy (TwigSandboxPolicy, Drupal 12.0.0-rc1).
# Run as root on the host; the DDEV reference site must run (scripts/env-up.sh).
# The worktree is not mounted in the container: copy the script to rupal-spikes/.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work=/home/dev/rupal-ref/rupal-spikes/twig-sandbox
rm -rf "$work"
mkdir -p "$work"
cp "$here/generate.php" "$work/"
chown -R dev:dev "$work"
su - dev -c "cd ~/rupal-ref && ddev exec bash -c 'cd rupal-spikes/twig-sandbox && php generate.php'"
cp "$work/sandbox.json" "$here/sandbox.json"
