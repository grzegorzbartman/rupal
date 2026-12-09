#!/usr/bin/env bash
# Recipe parity: the same sequence of recipes on a PHP scratch site
# (`drush recipe`) and on a second scratch site (`rupal recipe`); each step's
# database change compared with recipe_delta.py.
#
#   recipe_parity.sh golden            PHP side: writes recipes-golden/*.json
#   recipe_parity.sh <rupal binary>    Rupal side, compared with the goldens
#   recipe_parity.sh cleanup           drop the scratch databases and sites
#
# Both sides start from `drush site:install minimal` into their own scratch
# database (rcp_php / rcp_rust, sites rcp-php / rcp-rust; never the shared
# `db`). Needs RUPAL_DRUPAL_ROOT for the Rupal side.
# RCP_KEEP=1 keeps the scratch databases and sites; RCP_ONLY=<n> runs the
# first n steps only; RCP_RESUME=<step> (Rupal side) goes on after a step
# of a kept run (RCP_OUT must hold its dumps).
# RCP_EACH=1 (both sides): Drupal's GenericRecipeTestBase instead of the
# sequence: each of the 21 core recipes on a fresh minimal site (a restored
# dump of the first install), applied twice; goldens in recipes-golden/each/
# (<name>.json for the first apply, <name>.again.json for the second).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ref=/home/dev/rupal-ref
mode="${1:?usage: recipe_parity.sh golden|cleanup|<rupal binary>}"
out="${RCP_OUT:-$(mktemp -d)}"
mkdir -p "$out"
# The steps: <name> <recipe path relative to the Drupal root, @ = test recipes>.
steps=(
  "restricted_html_format core/recipes/restricted_html_format"
  "basic_html_format_editor core/recipes/basic_html_format_editor"
  "full_html_format_editor core/recipes/full_html_format_editor"
  "administrator_role core/recipes/administrator_role"
  "rupal_test @/rupal_test"
  "rupal_test_again @/rupal_test"
  "user_picture core/recipes/user_picture"
  "basic_block_type core/recipes/basic_block_type"
  "comment_base core/recipes/comment_base"
  "core_recommended_performance core/recipes/core_recommended_performance"
  "editorial_workflow core/recipes/editorial_workflow"
  "image_media_type core/recipes/image_media_type"
  "document_media_type core/recipes/document_media_type"
  "audio_media_type core/recipes/audio_media_type"
  "local_video_media_type core/recipes/local_video_media_type"
  "remote_video_media_type core/recipes/remote_video_media_type"
  "standard_responsive_images core/recipes/standard_responsive_images"
  "core_recommended_admin_theme core/recipes/core_recommended_admin_theme"
  "example core/recipes/example"
  "core_recommended_maintenance core/recipes/core_recommended_maintenance"
  "standard core/recipes/standard"
  "rupal_actions @/rupal_actions"
  "rupal_rollback @/rupal_rollback"
)
if [ -n "${RCP_ONLY:-}" ]; then steps=("${steps[@]:0:$RCP_ONLY}"); fi
refused=(bad_action bad_file bad_provider)
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -e "$1" 2>/dev/null; }
# A docker exec can come back empty when the host is busy: retry.
dump() {
  local i
  for i in 1 2 3; do
    docker exec -i ddev-rupal-ref-web php -- "$1" < "$here/dump.php" > "$out/$2.json" || true
    [ -s "$out/$2.json" ] && return 0
    sleep 2
  done
  echo "dump of $1 failed" >&2; return 1
}
delta() { python3 "$here/recipe_delta.py" delta "$out/$1.json" "$out/$2.json" > "$3"; }
site_install() { # <db> <site>
  sql "DROP DATABASE IF EXISTS $1; CREATE DATABASE $1"
  su - dev -c "cd $ref && ddev drush site:install minimal -y --sites-subdir=$2 \
    --db-url=mysql://root:root@db/$1 --account-name=admin --account-pass=admin \
    --account-mail=admin@example.com --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
  # The test recipes next to the site (the container sees web/ as /var/www/html/web).
  rm -rf "$ref/web/sites/$2/recipes"
  cp -r "$here/recipes" "$ref/web/sites/$2/recipes"
  chown -R dev: "$ref/web/sites/$2/recipes"
}
cleanup() {
  for s in rcp-php rcp-rust; do
    chmod -R u+w "$ref/web/sites/$s" 2>/dev/null || true
    rm -rf "$ref/web/sites/$s"
    sed -i "/'$s'/d" "$ref/web/sites/sites.php" 2>/dev/null || true
  done
  sql "DROP DATABASE IF EXISTS rcp_php; DROP DATABASE IF EXISTS rcp_rust"
}
if [ "$mode" = cleanup ]; then cleanup; exit 0; fi

# RCP_EACH=1: the 21 core recipes, each on a fresh minimal site, twice.
each_recipes=(administrator_role audio_media_type basic_block_type basic_html_format_editor
  comment_base content_editor_role core_recommended_admin_theme core_recommended_maintenance
  core_recommended_performance document_media_type editorial_workflow example
  full_html_format_editor image_media_type local_video_media_type remote_video_media_type
  restricted_html_format standard standard_responsive_images tags_taxonomy user_picture)
if [ -n "${RCP_ONLY_EACH:-}" ]; then read -r -a each_recipes <<< "$RCP_ONLY_EACH"; fi
base_save() { # <db> <site>: the fresh site, restored before each recipe
  docker exec ddev-rupal-ref-db mysqldump -uroot -proot --single-transaction "$1" 2> /dev/null > "$out/base-$1.sql"
  rm -rf "$out/base-files-$2"
  cp -a "$ref/web/sites/$2/files" "$out/base-files-$2"
}
base_restore() { # <db> <site>
  sql "DROP DATABASE IF EXISTS $1; CREATE DATABASE $1"
  docker exec -i ddev-rupal-ref-db mysql -uroot -proot "$1" < "$out/base-$1.sql" 2> /dev/null
  rm -rf "$ref/web/sites/$2/files"
  cp -a "$out/base-files-$2" "$ref/web/sites/$2/files"
}
if [ "${RCP_EACH:-0}" = 1 ]; then
  bin="$mode"
  if [ "$mode" = golden ]; then db=rcp_php; site=rcp-php; else db=rcp_rust; site=rcp-rust; fi
  gold="$here/recipes-golden/each"
  mkdir -p "$gold"
  if [ "$mode" != golden ]; then
    port="$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')"
    export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$port/$db"
    export RUPAL_HASH_SALT=rcp-rust-scratch-salt RUST_BACKTRACE=0 RUST_LIB_BACKTRACE=0
    export RUPAL_DRUPAL_ROOT="${RUPAL_DRUPAL_ROOT:?set RUPAL_DRUPAL_ROOT}"
  fi
  site_install "$db" "$site"
  dump "$db" s0
  base_save "$db" "$site"
  fail=0 applied=0 equal=0
  for r in "${each_recipes[@]}"; do
    base_restore "$db" "$site"
    prev=s0 ok=1
    for run in 1 2; do
      name="$r"; [ "$run" = 2 ] && name="$r.again"
      echo "== $name"
      if [ "$mode" = golden ]; then
        rm -f "$gold/$name.txt"
        if ! su - dev -c "cd $ref && ddev drush --uri=http://$site recipe /var/www/html/web/core/recipes/$r -v" > "$out/$name.out" 2>&1; then
          echo "PHP refused: $name"
          sed 's/\x1b\[[0-9;]*m//g' "$out/$name.out" > "$gold/$name.txt"
          ok=0
        fi
        dump "$db" "$name"
        delta "$prev" "$name" "$gold/$name.json"
      else
        if ! "$bin" recipe "$RUPAL_DRUPAL_ROOT/core/recipes/$r" -v > "$out/$name.out" 2>&1; then
          ok=0
          if [ -f "$gold/$name.txt" ]; then
            python3 "$here/recipe_delta.py" message "$gold/$name.txt" "$out/$name.out" || fail=1
          else
            echo "Rupal refused: $(grep -v '^$' "$out/$name.out" | tail -1)"
            fail=1
            break
          fi
        elif [ -f "$gold/$name.txt" ]; then
          echo "PHP refused, Rupal applied"; fail=1
        fi
        dump "$db" "$name"
        delta "$prev" "$name" "$out/$name.delta.json"
        if python3 "$here/recipe_delta.py" compare "$gold/$name.json" "$out/$name.delta.json" > "$out/$name.cmp"; then
          equal=$((equal + 1))
        else
          fail=1
        fi
        grep -v '^runtime' "$out/$name.cmp" || true
      fi
      prev="$name"
    done
    [ "$ok" = 1 ] && applied=$((applied + 1))
  done
  echo "applied twice: $applied/${#each_recipes[@]}"
  [ "$mode" = golden ] || echo "deltas equal to drush: $equal/$((2 * ${#each_recipes[@]}))"
  echo "raw dumps and outputs: $out"
  [ "${RCP_KEEP:-0}" = 1 ] || cleanup
  exit $fail
fi

if [ "$mode" = golden ]; then
  site_install rcp_php rcp-php
  drush() { su - dev -c "cd $ref && ddev drush --uri=http://rcp-php $*" 2>&1; }
  dump rcp_php s0
  prev=s0
  mkdir -p "$here/recipes-golden"
  for step in "${steps[@]}"; do
    set -- $step
    path="${2/#@/sites/rcp-php/recipes}"
    echo "== $1"
    rm -f "$here/recipes-golden/$1.txt"
    if ! drush recipe "/var/www/html/web/$path" -v > "$out/$1.out"; then
      echo "PHP refused: $1"
      sed 's/\x1b\[[0-9;]*m//g' "$out/$1.out" > "$here/recipes-golden/$1.txt"
    fi
    dump rcp_php "$1"
    delta "$prev" "$1" "$here/recipes-golden/$1.json"
    prev="$1"
  done
  for r in "${refused[@]}"; do
    drush recipe "/var/www/html/web/sites/rcp-php/recipes/$r" > "$out/refused-$r.out" || true
    sed 's/\x1b\[[0-9;]*m//g' "$out/refused-$r.out" > "$here/recipes-golden/refused-$r.txt"
  done
  echo "goldens written to $here/recipes-golden (raw dumps: $out)"
  [ "${RCP_KEEP:-0}" = 1 ] || cleanup
  exit 0
fi

bin="$mode"
port="$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')"
export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$port/rcp_rust"
export RUPAL_HASH_SALT=rcp-rust-scratch-salt RUST_BACKTRACE=0 RUST_LIB_BACKTRACE=0
export RUPAL_DRUPAL_ROOT="${RUPAL_DRUPAL_ROOT:?set RUPAL_DRUPAL_ROOT}"
# RCP_RESUME=<step>: keep the scratch site and the dumps in RCP_OUT and go
# on after that step.
prev="${RCP_RESUME:-s0}"
if [ -z "${RCP_RESUME:-}" ]; then
  site_install rcp_rust rcp-rust
  dump rcp_rust s0
fi
skip=$([ -n "${RCP_RESUME:-}" ] && echo 1 || echo 0)
fail=0
for step in "${steps[@]}"; do
  set -- $step
  if [ "$skip" = 1 ]; then [ "$1" = "$RCP_RESUME" ] && skip=0; continue; fi
  path="${2/#@/$here/recipes}"
  [ "${path#/}" = "$path" ] && path="$RUPAL_DRUPAL_ROOT/$path"
  echo "== $1"
  if ! "$bin" recipe "$path" -v > "$out/$1.out" 2>&1; then
    if [ -f "$here/recipes-golden/$1.txt" ]; then
      python3 "$here/recipe_delta.py" message "$here/recipes-golden/$1.txt" "$out/$1.out" || fail=1
    else
      echo "Rupal refused: $(grep -v '^$' "$out/$1.out" | tail -1)"
      fail=1
      continue
    fi
    # A refusal after the checkpoint: the rollback's database change.
    if [ ! -f "$here/recipes-golden/$1.json" ]; then continue; fi
  elif [ -f "$here/recipes-golden/$1.txt" ]; then
    echo "PHP refused, Rupal applied"; fail=1
  fi
  dump rcp_rust "$1"
  delta "$prev" "$1" "$out/$1.delta.json"
  python3 "$here/recipe_delta.py" compare "$here/recipes-golden/$1.json" "$out/$1.delta.json" | grep -v '^runtime' || fail=1
  prev="$1"
done
for r in "${refused[@]}"; do
  echo "== refused: $r"
  "$bin" recipe "$here/recipes/$r" > "$out/refused-$r.out" 2>&1 || true
  python3 "$here/recipe_delta.py" message "$here/recipes-golden/refused-$r.txt" "$out/refused-$r.out" || fail=1
done
echo "raw dumps and outputs: $out"
[ "${RCP_KEEP:-0}" = 1 ] || cleanup
exit $fail
