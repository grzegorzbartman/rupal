#!/usr/bin/env bash
# `pm:install migrate` parity: the database change of
# installing the migrate module on a fresh `minimal` site, PHP (drush) against
# Rupal (`rupal pm:install`), compared with the installer's pm_delta.py like
# crates/rupal-installer/tests/fixtures/pm_parity.sh.
#
#   pm_migrate.sh golden          PHP side only: writes pm-install-migrate.json
#   pm_migrate.sh <rupal binary>  Rupal side, compared with the golden
#
# Scratch databases pm_mig_php / pm_mig_rust, site pm-mig-php (never the
# reference site). Needs RUPAL_DRUPAL_ROOT for the Rupal side.
#   pm_migrate.sh cleanup         drops both databases and the site folder
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
inst="$here/../../../../crates/rupal-installer/tests/fixtures"
ref=/home/dev/rupal-ref
out="${PM_OUT:-$(mktemp -d)}"
mode="${1:?usage: pm_migrate.sh golden|cleanup|<rupal binary>}"
dump() { "$inst/db.sh" dump "$1" > "$out/$2.json"; }
delta() { python3 "$inst/pm_delta.py" delta "$out/$1.json" "$out/$2.json" > "$3"; }

if [ "$mode" = cleanup ]; then
  "$inst/db.sh" drop pm_mig_php
  "$inst/db.sh" drop pm_mig_rust
  su - dev -c "cd $ref && ddev exec 'chmod -R u+w web/sites/pm-mig-php 2>/dev/null; rm -rf web/sites/pm-mig-php'" > /dev/null 2>&1 || true
  exit 0
fi

if [ "$mode" = golden ]; then
  drush() { su - dev -c "cd $ref && ddev drush --uri=http://pm-mig-php $*" 2>&1; }
  "$inst/db.sh" reset pm_mig_php
  su - dev -c "cd $ref && ddev drush site:install minimal -y --sites-subdir=pm-mig-php \
    --db-url=mysql://root:root@db/pm_mig_php --account-name=admin --account-pass=admin \
    --account-mail=admin@example.com --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
  dump pm_mig_php s0
  drush pm:install migrate -y > "$out/install-migrate.out"
  dump pm_mig_php s1
  delta s0 s1 "$here/pm-install-migrate.json"
  echo "golden written to $here/pm-install-migrate.json (raw dumps: $out)"
  exit 0
fi

bin="$mode"
port="$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')"
export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$port/pm_mig_rust"
export RUPAL_HASH_SALT=pm-rust-scratch-salt RUST_BACKTRACE=0 RUST_LIB_BACKTRACE=0
"$inst/db.sh" reset pm_mig_rust
"$bin" site:install minimal --drupal-defaults --db-url "$RUPAL_DATABASE_URL" --site-name Rupal --site-mail admin@example.com \
  --account-name admin --account-pass admin --account-mail admin@example.com > /dev/null
dump pm_mig_rust s0
"$bin" pm:install migrate -y > "$out/install-migrate.out"
dump pm_mig_rust s1
delta s0 s1 "$out/install-migrate.json"
echo "== install-migrate"
python3 "$inst/pm_delta.py" compare "$here/pm-install-migrate.json" "$out/install-migrate.json" | grep -v '^runtime'
echo "raw dumps and outputs: $out"
