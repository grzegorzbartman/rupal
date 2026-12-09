#!/usr/bin/env bash
# Save parity, PHP side. Run as root from the repository root.
# Usage: crates/rupal-entity/tests/fixtures/save/save_parity.sh <mysql|pgsql|sqlite>
#
# 1. Once: `drush site:install standard --sites-subdir=rupal-scratch-<driver>`
#    into a scratch database `rupal_scratch_php` (MySQL: server of ~/rupal-ref,
#    PostgreSQL: ~/rupal-ref-postgres, SQLite: a file in that site folder),
#    then setup.php (article + fields + file), then a snapshot
#    `rupal_scratch_base`. The reference sites' own databases are not touched;
#    the `sites/sites.php` that drush writes is removed again.
# 2. Each run: reset rupal_scratch_php and rupal_scratch_rust from the
#    snapshot, run scenario.json with PHP on rupal_scratch_php.
# 3. Prints the env var for `cargo test -p rupal-entity --test live_save`,
#    which runs the scenario with Rust on rupal_scratch_rust and compares rows.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
driver="${1:?mysql|pgsql|sqlite}"
case "$driver" in
  mysql) proj=rupal-ref; db_url='mysql://root:root@db:3306/rupal_scratch_php'; extra='--db-su=root --db-su-pw=root' ;;
  pgsql) proj=rupal-ref-postgres; db_url='pgsql://db:db@db:5432/rupal_scratch_php'; extra='' ;;
  sqlite) proj=rupal-ref; db_url='sqlite://localhost/sites/rupal-scratch-sqlite/files/rupal_scratch_php.sqlite'; extra='' ;;
  *) echo "unknown driver $driver" >&2; exit 1 ;;
esac
root="/home/dev/$proj"
site="sites/rupal-scratch-$driver"
dest="$root/rupal-spikes/entity-save"
mkdir -p "$dest"
cp "$here"/*.php "$here"/db.sh "$here"/scenario.json "$here"/validation_cases.json "$here"/query_cases.json "$dest/"
# query.php boots the reference site itself with the spike bootstrap.
cp "$here/../../../../../reference/spikes/bootstrap.inc.php" "$root/rupal-spikes/bootstrap.inc.php"
chown -R dev:dev "$root/rupal-spikes"
run() { su - dev -c "cd $root && $*"; }

if [ ! -f "$root/web/$site/settings.php" ]; then
  had_sites_php=0
  [ -f "$root/web/sites/sites.php" ] && had_sites_php=1
  run "ddev drush site:install standard --sites-subdir=rupal-scratch-$driver --db-url=$db_url $extra \
    --site-name=RupalScratch --account-name=admin --account-pass=admin --account-mail=admin@example.com -y \
    install_configure_form.enable_update_status_module=NULL install_configure_form.enable_update_status_emails=NULL"
  if [ "$had_sites_php" = 0 ]; then rm -f "$root/web/sites/sites.php"; fi
  run "ddev exec php rupal-spikes/entity-save/setup.php $site"
  run "ddev exec bash rupal-spikes/entity-save/db.sh $driver snapshot"
fi
run "ddev exec bash rupal-spikes/entity-save/db.sh $driver reset"
run "ddev exec php rupal-spikes/entity-save/run.php $site rupal-spikes/entity-save/scenario.json"
# Golden entity validation results on the same data (read-only).
run "ddev exec php rupal-spikes/entity-save/validate.php $site rupal-spikes/entity-save/validation_cases.json" \
  > "$here/validation.$driver.json"
# Golden entity query results on the same data (read-only).
run "ddev exec php rupal-spikes/entity-save/query.php $site rupal-spikes/entity-save/query_cases.json" \
  > "$here/query.$driver.json"
if [ "$driver" != sqlite ]; then
  # Also on the reference site itself (read-only queries; ~/rupal-ref or ~/rupal-ref-postgres).
  run "ddev exec php rupal-spikes/entity-save/query.php default rupal-spikes/entity-save/query_cases.json" \
    > "$here/query.reference-$driver.json"
fi

port() { su - dev -c "cd $root && ddev describe -j" | python3 -c 'import json,sys; print(json.load(sys.stdin)["raw"]["dbinfo"]["published_port"])'; }
case "$driver" in
  mysql) p=$(port); echo "RUPAL_SAVE_MYSQL=mysql://root:root@127.0.0.1:$p/rupal_scratch_php|mysql://root:root@127.0.0.1:$p/rupal_scratch_rust" ;;
  pgsql) p=$(port); echo "RUPAL_SAVE_PGSQL=postgres://db:db@127.0.0.1:$p/rupal_scratch_php|postgres://db:db@127.0.0.1:$p/rupal_scratch_rust" ;;
  sqlite) f="$root/web/sites/rupal-scratch-sqlite/files"; chmod -R a+rw "$f"; echo "RUPAL_SAVE_SQLITE=sqlite://$f/rupal_scratch_php.sqlite|sqlite://$f/rupal_scratch_rust.sqlite" ;;
esac
