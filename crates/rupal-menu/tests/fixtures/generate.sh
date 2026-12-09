#!/usr/bin/env bash
# Regenerate the golden data of rupal-menu with PHP Drupal 12.0.0-rc1 (read-only
# on the reference site; copy the script into the DDEV project).
# Run as root on the host; the reference site must run (scripts/env-up.sh).
#
# Outputs (in this folder):
#   menu.json      menu_tree rows, menu link / local task / local action definitions,
#                  local tasks, actions, breadcrumbs and titles per path (uid 1),
#                  rendered menus, admin blocks
# The link definitions are Rust declarations (rupal-extension); the golden test uses them, not copies of the YAML files.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work=/home/dev/rupal-ref/rupal-spikes/menu
rm -rf "$work"; mkdir -p "$work"; cp "$here/generate.php" "$work/"
chown -R dev:dev /home/dev/rupal-ref/rupal-spikes
before=$(su - dev -c "cd ~/rupal-ref && ddev drush sql:query 'SELECT COUNT(*) FROM sessions'")
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/menu/generate.php -- /var/www/html/rupal-spikes/menu/menu.json"
after=$(su - dev -c "cd ~/rupal-ref && ddev drush sql:query 'SELECT COUNT(*) FROM sessions'")
[ "$before" = "$after" ] || echo "WARNING: sessions $before -> $after"
python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); json.dump(d, open(sys.argv[2], "w"), indent=1, ensure_ascii=False, sort_keys=False)' "$work/menu.json" "$here/menu.json"
