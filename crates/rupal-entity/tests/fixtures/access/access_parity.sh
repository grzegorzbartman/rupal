#!/usr/bin/env bash
# Entity access parity, PHP side (MySQL). Run as root from the repository root.
# Usage: crates/rupal-entity/tests/fixtures/access/access_parity.sh
#
# Needs the MySQL save scratch snapshot `rupal_scratch_base`
# (crates/rupal-entity/tests/fixtures/save/save_parity.sh mysql).
#
# 1. Two scratch sites next to the save scratch site, with their own
#    databases (copies of rupal_scratch_base; the reference site's `db` is
#    never written):
#    - sites/rupal-scratch-access        -> rupal_access_php (setup.php content)
#    - sites/rupal-scratch-access-grants -> rupal_access_grants (the same
#      content + the test module rupal_access_grants, node_access rebuilt)
# 2. matrix.php on both sites and (read-only) on the reference site writes
#    access.nogrants.json, access.grants.json, access.reference.json.
# 3. Prints RUPAL_ACCESS_MYSQL for `cargo test -p rupal-entity --test live_access`
#    (Rust only reads these databases).
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root=/home/dev/rupal-ref
dest="$root/rupal-spikes/entity-access"
mkdir -p "$dest"
cp "$here"/*.php "$dest/"
cp "$here/../save/boot.inc.php" "$dest/boot.inc.php"
cp "$here/../../../../../reference/spikes/bootstrap.inc.php" "$root/rupal-spikes/bootstrap.inc.php"
chown -R dev:dev "$root/rupal-spikes"
run() { su - dev -c "cd $root && $*"; }
m="mariadb -uroot -proot -hdb --skip-ssl"
copy_db() {
  run "ddev exec '$m -e \"DROP DATABASE IF EXISTS $2; CREATE DATABASE $2\" && mariadb-dump -uroot -proot -hdb --skip-ssl --single-transaction $1 | $m $2'"
}
make_site() {
  local dir="$root/web/sites/$1"
  mkdir -p "$dir/files"
  sed "s/'database' => 'rupal_scratch_php'/'database' => '$2'/" \
    "$root/web/sites/rupal-scratch-mysql/settings.php" > "$dir/settings.php"
  chown -R dev:dev "$dir"
}
make_site rupal-scratch-access rupal_access_php
make_site rupal-scratch-access-grants rupal_access_grants
mkdir -p "$root/web/sites/rupal-scratch-access-grants/modules"
rm -rf "$root/web/sites/rupal-scratch-access-grants/modules/rupal_access_grants"
cp -r "$here/rupal_access_grants" "$root/web/sites/rupal-scratch-access-grants/modules/"
chown -R dev:dev "$root/web/sites/rupal-scratch-access-grants"

copy_db rupal_scratch_base rupal_access_php
run "ddev exec php rupal-spikes/entity-access/setup.php sites/rupal-scratch-access"
copy_db rupal_access_php rupal_access_grants
run "ddev exec php rupal-spikes/entity-access/grants.php sites/rupal-scratch-access-grants"

run "ddev exec php rupal-spikes/entity-access/matrix.php sites/rupal-scratch-access" > "$here/access.nogrants.json"
run "ddev exec php rupal-spikes/entity-access/matrix.php sites/rupal-scratch-access-grants" > "$here/access.grants.json"
run "ddev exec php rupal-spikes/entity-access/matrix.php default" > "$here/access.reference.json"

p=$(su - dev -c "cd $root && ddev describe -j" | python3 -c 'import json,sys; print(json.load(sys.stdin)["raw"]["dbinfo"]["published_port"])')
echo "RUPAL_ACCESS_MYSQL=mysql://root:root@127.0.0.1:$p/rupal_access_php|mysql://root:root@127.0.0.1:$p/rupal_access_grants"
