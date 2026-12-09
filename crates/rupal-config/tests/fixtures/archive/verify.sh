#!/usr/bin/env bash
# Live check of the config archive against PHP Drupal 12.0.0-rc1 (MySQL site
# ~/rupal-ref). Run as root on the host after `cargo build -p rupal-cli`.
# Read-only for the site: export, PHP ArchiveTar extraction and drush cex only.
#
# 1. `rupal config:export --archive` → `tar -tzf` names and the names that PHP
#    ArchiveTar::listContent() reads are equal; the files that ArchiveTar
#    extracts are byte-identical to `drush config:export`.
# 2. Refreshes php-config.tar.gz (the archive of ConfigController::downloadExport()),
#    the fixture of tests/archive.rs.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
rupal="${RUPAL_BIN:-${CARGO_TARGET_DIR:-target}/debug/rupal}"
work_host=/home/dev/rupal-ref/rupal-spikes/config-archive
work=/var/www/html/rupal-spikes/config-archive
rm -rf "$work_host"; mkdir -p "$work_host"
cp "$here/archive.php" "$work_host/"
port=$(su - dev -c "cd ~/rupal-ref && ddev describe -j" | python3 -c 'import json,sys; print(json.load(sys.stdin)["raw"]["dbinfo"]["published_port"])')

RUPAL_DATABASE_URL="mysql://db:db@127.0.0.1:$port/db" "$rupal" config:export --archive "$work_host/rupal.tar.gz"
chown -R dev:dev /home/dev/rupal-ref/rupal-spikes
tar -tzf "$work_host/rupal.tar.gz" | sort > "$work_host/tar-names.txt"
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/config-archive/archive.php -- extract $work/rupal.tar.gz $work/php-extract" | sort > "$work_host/php-names.txt"
su - dev -c "cd ~/rupal-ref && ddev drush config:export --destination=$work/cex -y" >/dev/null 2>&1
(cd "$work_host/cex" && find . -type f -name '*.yml' | sed 's|^\./||' | sort) > "$work_host/cex-names.txt"
diff "$work_host/tar-names.txt" "$work_host/php-names.txt"
diff "$work_host/tar-names.txt" "$work_host/cex-names.txt"
diff -r "$work_host/php-extract" "$work_host/cex"
echo "OK: $(wc -l < "$work_host/tar-names.txt") entries; tar -tzf = ArchiveTar names = drush cex names; extracted bytes = drush cex"

# Collections and a 155-character name (GNU long name entry) through ArchiveTar.
RUPAL_TEST_ARCHIVE_OUT="$work_host/collections.tar.gz" cargo test -q -p rupal-config --test archive collections >/dev/null
chown -R dev:dev /home/dev/rupal-ref/rupal-spikes
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/config-archive/archive.php -- extract $work/collections.tar.gz $work/coll" >/dev/null
test "$(find "$work_host/coll" -type f | wc -l)" = 4
test "$(cat "$work_host/coll/language/fr/system.site.yml")" = "name: 'Site FR'"
echo "OK: ArchiveTar extracts collections and long names of a Rupal archive"

su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/config-archive/archive.php -- make $work/php-config.tar.gz"
cp "$work_host/php-config.tar.gz" "$here/php-config.tar.gz"
cp -r "$work_host/cex" "$here/.cex-tmp"
(cd "$here/.cex-tmp" && find . -type f -name '*.yml' | sed 's|^\./||' | sort | tar -czf "$here/drush-cex.tar.gz" -T - --owner=0 --group=0 --mtime=@0)
rm -rf "$here/.cex-tmp"
echo "refreshed $here/php-config.tar.gz and drush-cex.tar.gz"
