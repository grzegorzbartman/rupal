#!/bin/bash
# The CKEditor 5 journey (README): both sides reset from `ck5_base`, the same
# steps on both, then the messages and the config dumps of every step.
#   RUPAL_BIN=<rupal binary> [PHP_URL=http://127.0.0.1:<web port>] [PORT=8156] [OUT=<dir>] run.sh [steps...]
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
: "${RUPAL_BIN:?the rupal binary}"
PHP_URL=${PHP_URL:-http://127.0.0.1:$(docker port ddev-rupal-ref-web 80/tcp | cut -d: -f2)}
PORT=${PORT:-8156}
OUT=${OUT:-$(mktemp -d)}
STEPS=("$@")
[ ${#STEPS[@]} -eq 0 ] && STEPS=(step_unchanged step_add_code_block step_code_block_languages step_headings step_list_reversed step_source_add step_source_redundant step_source_self_xss step_invalid_item step_empty_toolbar step_image_settings step_remove_blockquote step_image_off step_image_on step_full_html step_full_html_source step_image_upload)
mkdir -p "$OUT/php" "$OUT/rust"
SIDE=both PORT=$PORT RUPAL_BIN=$RUPAL_BIN bash "$D/reset.sh" > /dev/null
python3 -I "$D/journey.py" "$PHP_URL" ck5-php ck5_php "$OUT/php" "${STEPS[@]}" > "$OUT/php.out" 2>&1 || true
python3 -I "$D/journey.py" "http://127.0.0.1:$PORT" - ck5_rust "$OUT/rust" "${STEPS[@]}" > "$OUT/rust.out" 2>&1 || true
if diff "$OUT/php.out" "$OUT/rust.out" > "$OUT/messages.diff"; then
  echo "messages: equal ($(grep -c ' :: ' "$OUT/php.out") steps)"
else
  echo "messages: DIFFER ($OUT/messages.diff)"
fi
equal=0; differ=0
for f in "$OUT"/php/*.json; do
  name=$(basename "$f")
  if cmp -s "$f" "$OUT/rust/$name"; then equal=$((equal + 1)); else differ=$((differ + 1)); echo "config DIFFER after: ${name%.json}"; fi
done
echo "config dumps: $equal equal, $differ differ"
echo "output: $OUT"
