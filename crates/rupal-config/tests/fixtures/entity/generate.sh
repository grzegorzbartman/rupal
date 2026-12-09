#!/usr/bin/env bash
# Regenerate the config override / config entity golden fixtures with PHP Drupal
# 12.0.0-rc1 (PHP 8.5). Run as root on the host; the DDEV sites must run
# (scripts/env-up.sh, scripts/ref-extra-db.sh postgres:18).
# The worktree is not mounted in the container: copy the script.
# Nothing is written to the sites (see generate.php).
#
# Outputs (in this folder):
#   types.json.gz          the 27 core config entity type definitions
#   site-mysql.json.gz     config entities + dependency manager of ~/rupal-ref
#   site-postgres.json.gz  the same for ~/rupal-ref-postgres
#   overrides.json.gz      ConfigFactory overrides (MemoryStorage + system.site)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"

run() { # <site dir> <mode> <out name>
  local dir="$1" mode="$2" name="$3"
  local work="/home/dev/$dir/rupal-spikes/config-entity"
  rm -rf "$work"; mkdir -p "$work"; cp "$here/generate.php" "$work/"; chown -R dev:dev "/home/dev/$dir/rupal-spikes"
  su - dev -c "cd ~/$dir && ddev drush php:script rupal-spikes/config-entity/generate.php -- $mode /var/www/html/rupal-spikes/config-entity/$name"
  gzip -9n -c "$work/$name" > "$here/$name.gz"
}

what="${1:-all}"
if [ "$what" = all ] || [ "$what" = types ]; then run rupal-ref types types.json; fi
if [ "$what" = all ] || [ "$what" = site ]; then
  run rupal-ref site site-mysql.json
  run rupal-ref-postgres site site-postgres.json
fi
if [ "$what" = all ] || [ "$what" = overrides ]; then run rupal-ref overrides overrides.json; fi
