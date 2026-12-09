#!/usr/bin/env bash
# Regenerate the golden fixtures of rupal-theme with PHP Drupal 12.0.0-rc1.
# Run as root on the host; the DDEV reference site must run (scripts/env-up.sh).
# The worktree is not mounted in the container: the script is copied.
#
# Outputs (in this folder):
#   registry.json   inputs and result of the theme registry (default_admin, stark)
#   render.json     #theme render arrays rendered under each theme
#   drupal/         copies of the templates that the render cases use
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work=/home/dev/rupal-ref/rupal-spikes/theme
rm -rf "$work"; mkdir -p "$work"; cp "$here/generate.php" "$work/"
chown -R dev:dev /home/dev/rupal-ref/rupal-spikes
modes="${*:-registry render}"
for mode in $modes; do
  su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/theme/generate.php -- $mode /var/www/html/rupal-spikes/theme/$mode.json"
  cp "$work/$mode.json" "$here/$mode.json"
done
if [ -f "$here/render.json" ]; then
  web=/home/dev/rupal-ref/web
  rm -rf "$here/drupal"
  python3 -c 'import json,sys; print("\n".join(json.load(open(sys.argv[1]))["templates"]))' "$here/render.json" |
  while read -r t; do
    mkdir -p "$here/drupal/$(dirname "$t")"
    cp "$web/$t" "$here/drupal/$t"
  done
fi
