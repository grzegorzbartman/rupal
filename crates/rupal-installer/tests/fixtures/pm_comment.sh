#!/usr/bin/env bash
# `pm:install comment` parity: the database change of installing the
# comment module on a fresh `standard` site, PHP (drush) against Rupal
# (`rupal pm:install`), compared with pm_delta.py like pm_parity.sh.
#
#   pm_comment.sh golden          PHP side only: writes pm/install-comment.json
#   pm_comment.sh <rupal binary>  Rupal side, compared with the golden
#
# Scratch databases pm_cmt_php / pm_cmt_rust, site pm-cmt-php (never the
# reference site). Needs RUPAL_DRUPAL_ROOT for the Rupal side.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ref=/home/dev/rupal-ref
out="${PM_OUT:-$(mktemp -d)}"
mode="${1:?usage: pm_comment.sh golden|<rupal binary>}"
dump() { "$here/db.sh" dump "$1" > "$out/$2.json"; }
delta() { python3 "$here/pm_delta.py" delta "$out/$1.json" "$out/$2.json" > "$3"; }

if [ "$mode" = golden ]; then
  drush() { su - dev -c "cd $ref && ddev drush --uri=http://pm-cmt-php $*" 2>&1; }
  "$here/db.sh" reset pm_cmt_php
  su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=pm-cmt-php \
    --db-url=mysql://root:root@db/pm_cmt_php --account-name=admin --account-pass=admin \
    --account-mail=admin@example.com --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
  dump pm_cmt_php s0
  drush pm:install comment -y > "$out/install-comment.out"
  dump pm_cmt_php s1
  mkdir -p "$here/pm"
  delta s0 s1 "$here/pm/install-comment.json"
  echo "golden written to $here/pm/install-comment.json (raw dumps: $out)"
  exit 0
fi

bin="$mode"
port="$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')"
export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$port/pm_cmt_rust"
export RUPAL_HASH_SALT=pm-rust-scratch-salt RUST_BACKTRACE=0 RUST_LIB_BACKTRACE=0
"$here/db.sh" reset pm_cmt_rust
"$bin" site:install standard --drupal-defaults --db-url "$RUPAL_DATABASE_URL" --site-name Rupal --site-mail admin@example.com \
  --account-name admin --account-pass admin --account-mail admin@example.com > /dev/null
dump pm_cmt_rust s0
"$bin" pm:install comment -y > "$out/install-comment.out"
dump pm_cmt_rust s1
delta s0 s1 "$out/install-comment.json"
echo "== install-comment"
python3 "$here/pm_delta.py" compare "$here/pm/install-comment.json" "$out/install-comment.json" | grep -v '^runtime'
echo "raw dumps and outputs: $out"
