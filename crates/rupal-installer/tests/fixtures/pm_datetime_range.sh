#!/usr/bin/env bash
# `pm:install datetime_range` parity: the database change of installing
# datetime_range on a fresh `standard` site, PHP (drush) against Rupal
# (`rupal pm:install`), compared with pm_delta.py like pm_parity.sh.
#
#   pm_datetime_range.sh golden          PHP side only: writes pm/install-datetime_range.json
#   pm_datetime_range.sh <rupal binary>  Rupal side, compared with the golden
#   pm_datetime_range.sh cleanup         drops both databases and the PHP site folder
#
# Scratch databases pm_drange_php / pm_drange_rust, site pm-drange-php (never the
# reference site). The Rupal side needs no Drupal file.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ref=/home/dev/rupal-ref
out="${PM_OUT:-$(mktemp -d)}"
mode="${1:?usage: pm_datetime_range.sh golden|<rupal binary>}"
dump() { "$here/db.sh" dump "$1" > "$out/$2.json"; }
delta() { python3 "$here/pm_delta.py" delta "$out/$1.json" "$out/$2.json" > "$3"; }

if [ "$mode" = cleanup ]; then
  "$here/db.sh" drop pm_drange_php
  "$here/db.sh" drop pm_drange_rust
  chmod -R u+w "$ref/web/sites/pm-drange-php" 2>/dev/null || true
  rm -rf "$ref/web/sites/pm-drange-php"
  exit 0
fi

if [ "$mode" = golden ]; then
  drush() { su - dev -c "cd $ref && ddev drush --uri=http://pm-drange-php $*" 2>&1; }
  "$here/db.sh" reset pm_drange_php
  su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=pm-drange-php \
    --db-url=mysql://root:root@db/pm_drange_php --account-name=admin --account-pass=admin \
    --account-mail=admin@example.com --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
  dump pm_drange_php s0
  drush pm:install datetime_range -y > "$out/install-datetime_range.out"
  dump pm_drange_php s1
  mkdir -p "$here/pm"
  delta s0 s1 "$here/pm/install-datetime_range.json"
  echo "golden written to $here/pm/install-datetime_range.json (raw dumps: $out)"
  exit 0
fi

bin="$mode"
port="$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')"
export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$port/pm_drange_rust"
export RUPAL_HASH_SALT=pm-rust-scratch-salt RUST_BACKTRACE=0 RUST_LIB_BACKTRACE=0
"$here/db.sh" reset pm_drange_rust
"$bin" site:install standard --drupal-defaults --db-url "$RUPAL_DATABASE_URL" --site-name Rupal --site-mail admin@example.com \
  --account-name admin --account-pass admin --account-mail admin@example.com > /dev/null
dump pm_drange_rust s0
"$bin" pm:install datetime_range -y > "$out/install-datetime_range.out"
dump pm_drange_rust s1
delta s0 s1 "$out/install-datetime_range.json"
echo "== install-datetime_range"
python3 "$here/pm_delta.py" compare "$here/pm/install-datetime_range.json" "$out/install-datetime_range.json" | grep -v '^runtime'
echo "raw dumps and outputs: $out"
