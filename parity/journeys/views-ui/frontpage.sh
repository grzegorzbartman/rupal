#!/bin/bash
# The frontpage journey: the same Views UI
# steps on PHP and on Rupal against one scratch site, the tempstore row after
# each step and the config row after Save compared byte for byte (rows.py).
#
#   frontpage.sh <php base> <rupal base> <out dir> [db]
#
# Steps on `promoted_content` (Drupal 12's frontpage view):
#   1 add a field to page_1 (no JS: "Add and configure fields", the stack
#     keeps the handler form)
#   2 "Add Block" (block_1)
#   3 add a sort to block_1 and configure it (AJAX: add dialog, config dialog)
#   4 rearrange the sorts of block_1 (AJAX)
#   5 Save
# After each side the config row is written back and the tempstore row
# deleted. Scratch site only: JOURNEY_HOST must name it.
set -u
J=$(cd "$(dirname "$0")" && pwd)
PHP=$1
RUPAL=$2
OUT=$3
DB=${4:-vu2_scratch}
V=promoted_content
E=/admin/structure/views/view/$V/edit
N=/admin/structure/views/nojs
: "${JOURNEY_HOST:?set JOURNEY_HOST to the scratch site}"
rm -rf "$OUT"
mkdir -p "$OUT"

side() {
    local name=$1 base=$2
    python3 "$J/rows.py" clear "$DB" $V
    python3 "$J/rows.py" dump "$DB" $V "$OUT/$name-0" >/dev/null
    step() {
        local n=$1
        shift
        python3 "$J/ajax.py" "$base" "$OUT/$name/$n" "$@" >"$OUT/$name-$n.log" 2>&1 ||
            echo "$name step $n failed: $(tail -1 "$OUT/$name-$n.log")"
        python3 "$J/rows.py" dump "$DB" $V "$OUT/$name-$n" >/dev/null
    }
    step 1 nojs $N/add-handler/$V/page_1/field "Add and configure fields" \
        "name[node_field_data.title]=node_field_data.title"
    step 2 edit $E/page_1 "Add Block"
    step 3 chain $N/add-handler/$V/block_1/sort "Add and configure sort criteria" \
        "name[node_field_data.changed]=node_field_data.changed" -- Apply "options[order]=DESC"
    step 4 submit $N/rearrange/$V/block_1/sort Apply "fields[changed][weight]=-10"
    step 5 edit $E/block_1 Save
    python3 "$J/rows.py" restore "$DB" $V "$OUT/$name-0"
    python3 "$J/rows.py" clear "$DB" $V
}

side php "$PHP"
side rupal "$RUPAL"
bad=0
for n in 1 2 3 4 5; do
    echo "== step $n"
    python3 "$J/rows.py" cmp "$OUT/php-$n" "$OUT/rupal-$n" || bad=1
    if ls "$OUT/php/$n"/*.json >/dev/null 2>&1; then
        python3 -I "$J/compare_ajax.py" "$OUT/php/$n" "$OUT/rupal/$n" | grep "commands equal" || bad=1
    fi
done
exit $bad
