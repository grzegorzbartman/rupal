#!/bin/bash
# The new display journey: a new page
# display of `content` built only through the Views UI, the same steps on
# PHP and on Rupal against one scratch site, the tempstore row after each
# step and the config row after Save compared byte for byte (rows.py), the
# AJAX responses with compare_ajax.py.
#
#   display_journey.sh <php base> <rupal base> <out dir> [db]
#
# Steps on `content`:
#   1 "Add Page" (page_2)
#   2 path admin/content/journey (no JS)
#   3 title, overridden for page_2 (AJAX)
#   4 add the field "Content: ID" to page_2 only (no JS: "Add and configure
#     fields" overrides the fields and redirects to the handler form, which
#     is not opened; the AJAX variant builds that stacked form, still 501)
#   5 pager "mini" for page_2 only, then its options: 2 items (AJAX chain)
#   6 Save
# The exposed filters of the default display (title, type, status,
# langcode) are inherited by page_2.
# PHP's side is reset after its run (config row written back, tempstore
# row deleted, `drush cr` by the caller); Rupal's saved view stays, so both
# sites can serve /admin/content/journey for the full-page check
# (parity/scenarios-html-views-ui-journey). `display_journey.sh restore
# <out dir> [db]` writes the config row of before the journey back.
# Scratch site only: JOURNEY_HOST must name it.
set -u
J=$(cd "$(dirname "$0")" && pwd)
V=content
if [ "$1" = restore ]; then
    python3 "$J/rows.py" restore "${3:-vu3_scratch}" $V "$2/php-0"
    python3 "$J/rows.py" clear "${3:-vu3_scratch}" $V
    exit 0
fi
PHP=$1
RUPAL=$2
OUT=$3
DB=${4:-vu3_scratch}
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
    step 1 edit $E/page_1 "Add Page"
    step 2 nojs $N/display/$V/page_2/path Apply "path=admin/content/journey"
    step 3 submit $N/display/$V/page_2/title Apply "override[dropdown]=page_2" "title=Journey"
    step 4 nojs $N/add-handler/$V/page_2/field "Add and configure fields" \
        "override[dropdown]=page_2" "name[node_field_data.nid]=node_field_data.nid"
    step 5 chain $N/display/$V/page_2/pager Apply "override[dropdown]=page_2" "pager[type]=mini" \
        -- Apply "pager_options[items_per_page]=2"
    step 6 edit $E/page_2 Save
}

side php "$PHP"
python3 "$J/rows.py" restore "$DB" $V "$OUT/php-0"
python3 "$J/rows.py" clear "$DB" $V
side rupal "$RUPAL"
python3 "$J/rows.py" clear "$DB" $V
bad=0
for n in 1 2 3 4 5 6; do
    echo "== step $n"
    python3 "$J/rows.py" cmp "$OUT/php-$n" "$OUT/rupal-$n" || bad=1
    if ls "$OUT/php/$n"/*.json >/dev/null 2>&1; then
        python3 -I "$J/compare_ajax.py" "$OUT/php/$n" "$OUT/rupal/$n" | grep "commands equal" || bad=1
    else
        grep -o '"location": "[^"]*"' "$OUT/php-$n.log" "$OUT/rupal-$n.log" | sed 's/.*-\([0-9]\)\.log:/\1 /'
    fi
done
exit $bad
