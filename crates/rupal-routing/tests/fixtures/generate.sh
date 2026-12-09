#!/usr/bin/env bash
# Regenerate the golden fixtures of rupal-routing with PHP Drupal 12.0.0-rc1.
# Run as root on the host. The DDEV reference site must run (scripts/env-up.sh).
# The worktree is not mounted in the container: copy the script to the DDEV project.
#
# Outputs (in this folder):
#   routes.json        all routes of the router table, aliases, menu masks, compiled data
#   match.json         requests and the router result (route + attributes, or the exception)
#   random.json.gz     3000 seeded random requests (route paths with random values and edits), same result
#   routing-yml/       the *.routing.yml files of the enabled modules and the profile
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work=/home/dev/rupal-ref/rupal-spikes/routing
rm -rf "$work"; mkdir -p "$work"; cp "$here/generate.php" "$work/"
chown -R dev:dev /home/dev/rupal-ref/rupal-spikes
for mode in routes match; do
  su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/routing/generate.php -- $mode /var/www/html/rupal-spikes/routing/$mode.json"
  cp "$work/$mode.json" "$here/$mode.json"
done
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/routing/generate.php -- random /var/www/html/rupal-spikes/routing/random.json 3000 7"
gzip -9 -n -c "$work/random.json" > "$here/random.json.gz"
# The routing files of the enabled extensions (core only; rupal_parity has none).
rm -rf "$here/routing-yml"; mkdir -p "$here/routing-yml"
web=/home/dev/rupal-ref/web
modules="$(python3 -c 'import json,sys; print(" ".join(json.load(open(sys.argv[1]))["modules"]))' "$here/routes.json")"
for m in $modules; do
  for dir in "$web/core/modules/$m" "$web/core/profiles/$m" "$web/modules/custom/$m"; do
    if [ -f "$dir/$m.routing.yml" ]; then cp "$dir/$m.routing.yml" "$here/routing-yml/"; fi
  done
done
ls "$here/routing-yml" | wc -l
