#!/usr/bin/env bash
# `pm:install syslog` then `pm:install inline_form_errors` parity: the database
# change of each install on a fresh `standard` site, PHP (drush) against Rupal
# (`rupal pm:install`), compared with pm_delta.py like pm_parity.sh.
#
#   pm_syslog_ife.sh golden          PHP side only: writes pm/install-syslog.json
#                                    and pm/install-inline_form_errors.json
#   pm_syslog_ife.sh <rupal binary>  Rupal side, compared with the goldens
#
# Scratch databases pm_sys_php / pm_sys_rust, site pm-sys-php (never the
# reference site). `PM_KEEP=1` keeps the PHP scratch site (the form journeys
# of docs/guides/modules/syslog.md use it); otherwise it is dropped.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ref=/home/dev/rupal-ref
out="${PM_OUT:-$(mktemp -d)}"
mode="${1:?usage: pm_syslog_ife.sh golden|<rupal binary>}"
dump() { "$here/db.sh" dump "$1" > "$out/$2.json"; }
delta() { python3 "$here/pm_delta.py" delta "$out/$1.json" "$out/$2.json" > "$3"; }

if [ "$mode" = golden ]; then
  drush() { su - dev -c "cd $ref && ddev drush --uri=http://pm-sys-php $*" 2>&1; }
  "$here/db.sh" reset pm_sys_php
  su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=pm-sys-php \
    --db-url=mysql://root:root@db/pm_sys_php --account-name=admin --account-pass=admin \
    --account-mail=admin@example.com --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
  dump pm_sys_php s0
  drush pm:install syslog -y > "$out/install-syslog.out"
  dump pm_sys_php s1
  drush pm:install inline_form_errors -y > "$out/install-ife.out"
  dump pm_sys_php s2
  mkdir -p "$here/pm"
  delta s0 s1 "$here/pm/install-syslog.json"
  delta s1 s2 "$here/pm/install-inline_form_errors.json"
  if [ "${PM_KEEP:-0}" != 1 ]; then
    "$here/db.sh" drop pm_sys_php
    su - dev -c "cd $ref && chmod -R u+w web/sites/pm-sys-php && rm -rf web/sites/pm-sys-php"
  fi
  echo "goldens written to $here/pm/install-{syslog,inline_form_errors}.json (raw dumps: $out)"
  exit 0
fi

bin="$mode"
port="$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')"
export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$port/pm_sys_rust"
export RUPAL_HASH_SALT=pm-rust-scratch-salt RUST_BACKTRACE=0 RUST_LIB_BACKTRACE=0
"$here/db.sh" reset pm_sys_rust
"$bin" site:install standard --drupal-defaults --db-url "$RUPAL_DATABASE_URL" --site-name Rupal --site-mail admin@example.com \
  --account-name admin --account-pass admin --account-mail admin@example.com > /dev/null
dump pm_sys_rust s0
"$bin" pm:install syslog -y > "$out/install-syslog.out"
dump pm_sys_rust s1
"$bin" pm:install inline_form_errors -y > "$out/install-ife.out"
dump pm_sys_rust s2
delta s0 s1 "$out/install-syslog.json"
delta s1 s2 "$out/install-inline_form_errors.json"
rc=0
for m in syslog inline_form_errors; do
  echo "== install-$m"
  if python3 "$here/pm_delta.py" compare "$here/pm/install-$m.json" "$out/install-$m.json" > "$out/compare-$m.txt"; then
    echo "no differences"
  else
    rc=1
  fi
  grep -v '^runtime' "$out/compare-$m.txt" || true
done
"$here/db.sh" drop pm_sys_rust
echo "raw dumps and outputs: $out"
exit $rc
