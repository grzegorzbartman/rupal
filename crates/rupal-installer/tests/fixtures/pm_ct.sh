#!/usr/bin/env bash
# `pm:install content_translation` parity: the database change of installing
# content_translation on a fresh `standard` site with `language` installed, PHP (drush) against Rupal
# (`rupal pm:install`), compared with pm_delta.py like pm_parity.sh.
#
#   pm_ct.sh golden          PHP side only: writes pm/install-content_translation.json
#   pm_ct.sh <rupal binary>  Rupal side, compared with the golden
#
# Scratch databases pm_ct_php / pm_ct_rust, site pm-ct-php (never the
# reference site). Needs RUPAL_DRUPAL_ROOT for the Rupal side.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ref=/home/dev/rupal-ref
out="${PM_OUT:-$(mktemp -d)}"
mode="${1:?usage: pm_ct.sh golden|<rupal binary>}"
dump() { "$here/db.sh" dump "$1" > "$out/$2.json"; }
delta() { python3 "$here/pm_delta.py" delta "$out/$1.json" "$out/$2.json" > "$3"; }

if [ "$mode" = golden ]; then
  drush() { su - dev -c "cd $ref && ddev drush --uri=http://pm-ct-php $*" 2>&1; }
  "$here/db.sh" reset pm_ct_php
  su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=pm-ct-php \
    --db-url=mysql://root:root@db/pm_ct_php --account-name=admin --account-pass=admin \
    --account-mail=admin@example.com --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
  drush pm:install language -y > "$out/install-language.out"
  dump pm_ct_php s0
  drush pm:install content_translation -y > "$out/install-content_translation.out"
  dump pm_ct_php s1
  mkdir -p "$here/pm"
  delta s0 s1 "$here/pm/install-content_translation.json"
  echo "golden written to $here/pm/install-content_translation.json (raw dumps: $out)"
  exit 0
fi

bin="$mode"
port="$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')"
export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$port/pm_ct_rust"
export RUPAL_HASH_SALT=pm-rust-scratch-salt RUST_BACKTRACE=0 RUST_LIB_BACKTRACE=0
"$here/db.sh" reset pm_ct_rust
"$bin" site:install standard --drupal-defaults --db-url "$RUPAL_DATABASE_URL" --site-name Rupal --site-mail admin@example.com \
  --account-name admin --account-pass admin --account-mail admin@example.com > /dev/null
"$bin" pm:install language -y > "$out/install-language.out"
dump pm_ct_rust s0
"$bin" pm:install content_translation -y > "$out/install-content_translation.out"
dump pm_ct_rust s1
delta s0 s1 "$out/install-content_translation.json"
echo "== install-content_translation"
python3 "$here/pm_delta.py" compare "$here/pm/install-content_translation.json" "$out/install-content_translation.json" | grep -v '^runtime'
echo "raw dumps and outputs: $out"
