#!/bin/bash
# The config import journey (README): the language module's config of a PHP
# clone, both sides reset from `cfg_base`, the same steps on both, then the
# messages and compare.php.
#   RUPAL_BIN=<rupal binary> [PHP_URL=http://127.0.0.1:<web port>] [PORT=8153] [OUT=<dir>] run.sh [steps...]
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
: "${RUPAL_BIN:?the rupal binary}"
PHP_URL=${PHP_URL:-http://127.0.0.1:$(docker port ddev-rupal-ref-web 80/tcp | cut -d: -f2)}
PORT=${PORT:-8153}
OUT=${OUT:-$(mktemp -d)}
STEPS=("$@")
[ ${#STEPS[@]} -eq 0 ] && STEPS=(step_single step_full_other_site step_full_dependency_error step_full_language step_snapshot_warning step_logo_favicon step_ckeditor5)
WEB=/home/dev/rupal-ref/web
if [ ! -d "$OUT/lang" ]; then
  SIDE=php RUPAL_BIN=$RUPAL_BIN bash "$D/reset.sh"
  su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://cfg-php pm:install language -y && ddev drush --uri=http://cfg-php config:export -y --destination=/var/www/html/web/sites/cfg-php/files/cfgimp-lang" > "$OUT/lang.log" 2>&1
  mkdir -p "$OUT/lang"
  cp "$WEB"/sites/cfg-php/files/cfgimp-lang/language.*.yml "$OUT/lang/"
fi
SIDE=both PORT=$PORT RUPAL_BIN=$RUPAL_BIN bash "$D/reset.sh" > /dev/null
python3 "$D/journey.py" "$PHP_URL" cfg-php "$OUT" "${STEPS[@]}" > "$OUT/php.out" 2>&1 || true
python3 "$D/journey.py" "http://127.0.0.1:$PORT" - "$OUT" "${STEPS[@]}" > "$OUT/rust.out" 2>&1 || true
if diff "$OUT/php.out" "$OUT/rust.out" > "$OUT/messages.diff"; then
  echo "messages: equal ($(grep -c ' :: ' "$OUT/php.out") pages)"
else
  echo "messages: DIFFER ($OUT/messages.diff)"
fi
php "$D/compare.php" cfg_base cfg_php cfg_rust
echo "output: $OUT"
