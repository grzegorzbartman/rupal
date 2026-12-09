#!/usr/bin/env bash
# Module install/uninstall parity: the same sequence on a PHP scratch
# site (drush) and on a Rupal-installed scratch site (`rupal pm:*`), each
# step's database change compared with pm_delta.py.
#
#   pm_parity.sh golden          PHP side only: writes pm/*.json goldens
#   pm_parity.sh <rupal binary>  Rupal side, compared with the goldens
#
# Sequence on `minimal`: pm:install menu_ui (+ menu_link_content, link);
# a custom menu link exists -> pm:uninstall is refused; link deleted ->
# pm:uninstall menu_ui menu_link_content link; pm:install language;
# pm:uninstall language. Scratch databases pm_php / pm_rust, site pm-php
# (never the reference site). Needs RUPAL_DRUPAL_ROOT for the Rupal side.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ref=/home/dev/rupal-ref
out="${PM_OUT:-$(mktemp -d)}"
mode="${1:?usage: pm_parity.sh golden|<rupal binary>}"
dump() { "$here/db.sh" dump "$1" > "$out/$2.json"; }
delta() { python3 "$here/pm_delta.py" delta "$out/$1.json" "$out/$2.json" > "$3"; }
steps=(install-menu_ui uninstall-menu_ui install-language uninstall-language)

if [ "$mode" = golden ]; then
  drush() { su - dev -c "cd $ref && ddev drush --uri=http://pm-php $*" 2>&1; }
  "$here/db.sh" reset pm_php
  su - dev -c "cd $ref && ddev drush site:install minimal -y --sites-subdir=pm-php \
    --db-url=mysql://root:root@db/pm_php --account-name=admin --account-pass=admin \
    --account-mail=admin@example.com --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
  dump pm_php s0
  drush pm:install menu_ui -y > "$out/install-menu_ui.out"
  dump pm_php s1
  drush php:eval "'\Drupal\menu_link_content\Entity\MenuLinkContent::create([\"title\"=>\"X\",\"link\"=>[\"uri\"=>\"internal:/\"],\"menu_name\"=>\"main\"])->save();'" > /dev/null
  drush pm:uninstall menu_ui menu_link_content link -y > "$out/refused-content.out" || true
  drush php:eval "'foreach (\Drupal::entityTypeManager()->getStorage(\"menu_link_content\")->loadMultiple() as \$e) \$e->delete();'" > /dev/null
  drush pm:uninstall menu_ui menu_link_content link -y > "$out/uninstall-menu_ui.out"
  dump pm_php s2
  drush pm:install language -y > "$out/install-language.out"
  dump pm_php s3
  drush pm:uninstall language -y > "$out/uninstall-language.out"
  dump pm_php s4
  drush pm:install nonexistent_mod -y > "$out/refused-missing.out" || true
  mkdir -p "$here/pm"
  delta s0 s1 "$here/pm/install-menu_ui.json"
  delta s1 s2 "$here/pm/uninstall-menu_ui.json"
  delta s2 s3 "$here/pm/install-language.json"
  delta s3 s4 "$here/pm/uninstall-language.json"
  tr -s ' \n' ' ' < "$out/refused-content.out" | sed 's/.*line [0-9]*: //; s/ *\x1b.*//' > "$here/pm/refused-content.txt"
  tr -s ' \n' ' ' < "$out/refused-missing.out" | sed 's/.*line [0-9]*: //; s/ *\x1b.*//' > "$here/pm/refused-missing.txt"
  echo "goldens written to $here/pm (raw dumps: $out)"
  exit 0
fi

bin="$mode"
port="$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')"
export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$port/pm_rust"
export RUPAL_HASH_SALT=pm-rust-scratch-salt RUST_BACKTRACE=0 RUST_LIB_BACKTRACE=0
"$here/db.sh" reset pm_rust
"$bin" site:install minimal --drupal-defaults --db-url "$RUPAL_DATABASE_URL" --site-name Rupal --site-mail admin@example.com \
  --account-name admin --account-pass admin --account-mail admin@example.com > /dev/null
dump pm_rust s0
"$bin" pm:install menu_ui -y > "$out/install-menu_ui.out"
dump pm_rust s1
# A custom menu link: the entity row and its menu_tree row
# (MenuLinkContent::postSave()), as PHP's php:eval above creates them.
"$bin" sql:query "INSERT INTO {menu_link_content} (id, revision_id, bundle, uuid, langcode) VALUES (1, 1, 'menu_link_content', 'f0000000-0000-0000-0000-000000000001', 'en')" > /dev/null
"$bin" sql:query "INSERT INTO {menu_tree} (menu_name, id, parent, route_name, route_param_key, url, title, description, class, options, provider, enabled, discovered, expanded, weight, metadata, has_children, depth, p1, form_class) SELECT 'main', 'menu_link_content:x', '', '<front>', '', '', 'X', '', 'x', '', 'menu_link_content', 1, 0, 0, 0, '', 0, 1, 0, 'x'" > /dev/null
refused=0
"$bin" pm:uninstall menu_ui menu_link_content link -y > "$out/refused-content.out" 2>&1 || refused=1
"$bin" sql:query "DELETE FROM {menu_link_content}" > /dev/null
"$bin" sql:query "DELETE FROM {menu_tree} WHERE id = 'menu_link_content:x'" > /dev/null
"$bin" pm:uninstall menu_ui menu_link_content link -y > "$out/uninstall-menu_ui.out"
dump pm_rust s2
"$bin" pm:install language -y > "$out/install-language.out"
dump pm_rust s3
"$bin" pm:uninstall language -y > "$out/uninstall-language.out"
dump pm_rust s4
missing=0
"$bin" pm:install nonexistent_mod -y > "$out/refused-missing.out" 2>&1 || missing=1
delta s0 s1 "$out/install-menu_ui.json"
delta s1 s2 "$out/uninstall-menu_ui.json"
delta s2 s3 "$out/install-language.json"
delta s3 s4 "$out/uninstall-language.json"
fail=0
for f in "${steps[@]}"; do
  echo "== $f"
  python3 "$here/pm_delta.py" compare "$here/pm/$f.json" "$out/$f.json" | grep -v '^runtime' || fail=1
done
want="$(cat "$here/pm/refused-content.txt")"
got="$(sed -n 's/^Error: //p' "$out/refused-content.out")"
echo "== refused (content): exit $refused"
[ "$refused" = 1 ] && [ "$got" = "$want" ] && echo "message equal" || { echo "PHP:   $want"; echo "Rupal: $got"; fail=1; }
want="$(cat "$here/pm/refused-missing.txt")"
got="$(sed -n 's/^Error: //p' "$out/refused-missing.out")"
echo "== refused (missing module): exit $missing"
[ "$missing" = 1 ] && [ "$got" = "$want" ] && echo "message equal" || { echo "PHP:   $want"; echo "Rupal: $got"; fail=1; }
echo "raw dumps and outputs: $out"
exit $fail
