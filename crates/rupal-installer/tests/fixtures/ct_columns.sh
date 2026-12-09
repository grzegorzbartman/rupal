#!/usr/bin/env bash
# The `content_translation_*` columns: the DDL of every table with such a
# column, PHP (drush) against Rupal, compared with ct_ddl.py.
#
#   ct_columns.sh golden          PHP side: writes ct_columns/*.json
#   ct_columns.sh <rupal binary>  Rupal side, compared with the goldens
#   ct_columns.sh cleanup         drops the scratch databases and sites
#
# Sequence 1 (`demo`): site:install demo_umami (Rupal: its own demo; `--drupal-defaults` is
# refused for demo_umami, and the compared tables are base field tables, the same with both
# defaults); the profile's
# language.content_settings.* with content_translation enabled install the metadata fields
# (ContentTranslationHooks::languageContentSettingsInsert()).
# Sequence 2 (`pm`) on standard: recipe ct_alterable (language, article's language
# alterable) -> pm-s0; pm:install content_translation -> pm-s1; recipe ct_enable
# (setThirdPartySetting content_translation.enabled: languageContentSettingsUpdate()) -> pm-s2.
# Scratch databases inst_umami_php/_rust, pm_ctc_php/_rust, sites inst-umami-php, pm-ctc-php
# (never the reference site). CT_ONLY=pm: sequence 2 only.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ref=/home/dev/rupal-ref
gold="$here/ct_columns"
out="${CT_OUT:-$(mktemp -d)}"
mode="${1:?usage: ct_columns.sh golden|cleanup|<rupal binary>}"
ddl() { python3 "$here/ct_ddl.py" dump "$@"; }
node_tables=(node_field_data node_field_revision)

cleanup() {
  for s in inst-umami-php pm-ctc-php; do
    chmod -R u+w "$ref/web/sites/$s" 2>/dev/null || true
    rm -rf "$ref/web/sites/$s"
    sed -i "/'$s'/d" "$ref/web/sites/sites.php" 2>/dev/null || true
  done
  for d in inst_umami_php inst_umami_rust pm_ctc_php pm_ctc_rust; do "$here/db.sh" drop "$d"; done
}
if [ "$mode" = cleanup ]; then cleanup; exit 0; fi

if [ "$mode" = golden ]; then
  si() { # <profile> <db> <site>
    "$here/db.sh" reset "$2"
    su - dev -c "cd $ref && ddev drush site:install $1 -y --sites-subdir=$3 \
      --db-url=mysql://root:root@db/$2 --account-name=admin --account-pass=admin \
      --account-mail=admin@example.com --site-name=Rupal --site-mail=admin@example.com" > "$out/si-$2.out" 2>&1
  }
  drush() { su - dev -c "cd $ref && ddev drush --uri=http://pm-ctc-php $*" 2>&1; }
  mkdir -p "$gold"
  if [ "${CT_ONLY:-}" != pm ]; then
    si demo_umami inst_umami_php inst-umami-php
    ddl inst_umami_php > "$gold/demo_umami.json"
  fi
  si standard pm_ctc_php pm-ctc-php
  rm -rf "$ref/web/sites/pm-ctc-php/recipes"
  cp -r "$gold/recipes" "$ref/web/sites/pm-ctc-php/recipes"
  chown -R dev: "$ref/web/sites/pm-ctc-php/recipes"
  drush recipe /var/www/html/web/sites/pm-ctc-php/recipes/ct_alterable > "$out/ct_alterable.out"
  ddl pm_ctc_php "${node_tables[@]}" > "$gold/pm-s0.json"
  drush pm:install content_translation -y > "$out/pm-install.out"
  ddl pm_ctc_php "${node_tables[@]}" > "$gold/pm-s1.json"
  drush recipe /var/www/html/web/sites/pm-ctc-php/recipes/ct_enable > "$out/ct_enable.out"
  ddl pm_ctc_php "${node_tables[@]}" > "$gold/pm-s2.json"
  echo "goldens written to $gold (outputs: $out)"
  exit 0
fi

bin="$mode"
port="$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')"
export RUPAL_HASH_SALT=ct-rust-scratch-salt RUST_BACKTRACE=0 RUST_LIB_BACKTRACE=0
fail=0
compare() { # <golden> <actual>
  echo "== $1"
  python3 "$here/ct_ddl.py" compare "$gold/$1.json" "$out/$2.json" || fail=1
}
rsi() { # <profile> <db> [--drupal-defaults]
  "$here/db.sh" reset "$2"
  # A public files folder for the demo content (Rupal's defaults).
  mkdir -p "$out/site-$2/files"
  printf 'hash_salt = "%s"\nfile_public_path = "%s"\n' "$RUPAL_HASH_SALT" "$out/site-$2/files" > "$out/site-$2/settings.toml"
  "$bin" --settings "$out/site-$2/settings.toml" site:install "$1" ${3:-} --db-url "mysql://root:root@127.0.0.1:$port/$2" --site-name Rupal \
    --site-mail admin@example.com --account-name admin --account-pass admin \
    --account-mail admin@example.com > "$out/si-$2.out"
}
if [ "${CT_ONLY:-}" != pm ]; then
  rsi demo_umami inst_umami_rust
  ddl inst_umami_rust > "$out/demo_umami.json"
  compare demo_umami demo_umami
fi
rsi standard pm_ctc_rust --drupal-defaults
export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$port/pm_ctc_rust"
"$bin" recipe "$gold/recipes/ct_alterable" > "$out/ct_alterable.out"
ddl pm_ctc_rust "${node_tables[@]}" > "$out/pm-s0.json"
compare pm-s0 pm-s0
"$bin" pm:install content_translation -y > "$out/pm-install.out"
ddl pm_ctc_rust "${node_tables[@]}" > "$out/pm-s1.json"
compare pm-s1 pm-s1
"$bin" recipe "$gold/recipes/ct_enable" > "$out/ct_enable.out"
ddl pm_ctc_rust "${node_tables[@]}" > "$out/pm-s2.json"
compare pm-s2 pm-s2
echo "outputs: $out"
exit "$fail"
