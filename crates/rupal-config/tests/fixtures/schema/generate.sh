#!/usr/bin/env bash
# Regenerate the config schema golden fixtures with PHP Drupal 12.0.0-rc1 (PHP 8.5).
# Run as root on the host. The DDEV sites must run (scripts/env-up.sh, scripts/ref-extra-db.sh postgres:18).
# The worktree is not mounted in the container: copy the script to the DDEV project.
#
# Outputs (in this folder):
#   definitions.json.gz   all core schema types: serialize(getDefinition($type)) (no alter hooks)
#   site-mysql.json.gz    active config of ~/rupal-ref: types, violations, mutations, service data
#   site-postgres.json.gz the same for ~/rupal-ref-postgres
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"

run() { # <site dir> <mode> <out name>
  local dir="$1" mode="$2" name="$3"
  local work="/home/dev/$dir/rupal-spikes/config-schema"
  rm -rf "$work"; mkdir -p "$work"; cp "$here/generate.php" "$work/"; chown -R dev:dev "/home/dev/$dir/rupal-spikes"
  su - dev -c "cd ~/$dir && ddev drush php:script rupal-spikes/config-schema/generate.php -- $mode /var/www/html/rupal-spikes/config-schema/$name"
  gzip -9n -c "$work/$name" > "$here/$name.gz"
}

run rupal-ref definitions definitions.json
run rupal-ref site site-mysql.json
run rupal-ref-postgres site site-postgres.json
run rupal-ref cast cast-mysql.json
