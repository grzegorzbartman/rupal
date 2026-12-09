#!/bin/bash
# The build journey: a new view built only
# through the Views UI, the same steps on PHP and on Rupal against one
# scratch site, the tempstore row after each step and the config row after
# Save compared byte for byte (rows.py), the AJAX responses with
# compare_ajax.py.
#
#   build_journey.sh <php base> <rupal base> <out dir> [db]
#
# Steps on the new view `vu4_journey`:
#   1 the wizard: all content, a page at /vu4-journey with the table style
#     (saved by "Save and edit")
#   2 the title field: "Override the output of this field with custom text"
#     ("Title: {{ title }}")
#   3 "Add and configure fields": Content: ID, label "ID", rewritten
#     ("#{{ nid }}") in the stacked handler form (AJAX chain)
#   4 "Add and configure filter criteria": Content: Title, "Expose filter",
#     operator "contains", identifier `t` (AJAX chain)
#   5 "Add and configure contextual filters": Content: ID (AJAX chain)
#   6 "Add and configure header": Text (custom) (AJAX chain)
#   7 the table style options: the title column sortable
#   8 Save
# PHP's view is dropped after its run (rows.py drop); Rupal's saved view
# stays, so both sites serve /vu4-journey for the full-page check
# (parity/scenarios-html-views-ui-build, after `drush cr` on PHP and a
# Rupal restart). `build_journey.sh drop [db]` deletes the view at the end.
# Scratch site only: JOURNEY_HOST must name it.
set -u
J=$(cd "$(dirname "$0")" && pwd)
V=vu4_journey
if [ "$1" = drop ]; then
    python3 "$J/rows.py" drop "${2:-vu4_scratch}" $V
    exit 0
fi
PHP=$1
RUPAL=$2
OUT=$3
DB=${4:-vu4_scratch}
E=/admin/structure/views/view/$V/edit
N=/admin/structure/views/nojs
: "${JOURNEY_HOST:?set JOURNEY_HOST to the scratch site}"
rm -rf "$OUT"
mkdir -p "$OUT"
WIZ='{"label": "VU4 journey", "id": "vu4_journey", "show[type]": "all",
  "page[title]": "VU4 journey", "page[path]": "vu4-journey",
  "page[style][style_plugin]": "table", "page[style][row_plugin]": null}'

side() {
    local name=$1 base=$2
    python3 "$J/rows.py" drop "$DB" $V
    step() {
        local n=$1
        shift
        python3 "$J/ajax.py" "$base" "$OUT/$name/$n" "$@" >"$OUT/$name-$n.log" 2>&1 ||
            echo "$name step $n failed: $(tail -1 "$OUT/$name-$n.log")"
        python3 "$J/rows.py" dump "$DB" $V "$OUT/$name-$n" >/dev/null
    }
    WIZ=$WIZ python3 "$J/wizard.py" "$base" "$OUT/$name/1" >"$OUT/$name-1.log" 2>&1 ||
        echo "$name step 1 failed: $(tail -1 "$OUT/$name-1.log")"
    python3 "$J/rows.py" dump "$DB" $V "$OUT/$name-1" >/dev/null
    step 2 submit $N/handler/$V/page_1/field/title Apply \
        "options[alter][alter_text]=1" "options[alter][text]=Title: {{ title }}"
    step 3 chain $N/add-handler/$V/page_1/field "Add and configure fields" \
        "name[node_field_data.nid]=node_field_data.nid" \
        -- Apply "options[label]=ID" "options[alter][alter_text]=1" "options[alter][text]=#{{ nid }}"
    step 4 chain $N/add-handler/$V/page_1/filter "Add and configure filter criteria" \
        "name[node_field_data.title]=node_field_data.title" \
        -- "Expose filter" \
        -- Apply "options[operator]=contains" "options[expose][identifier]=t" \
        "options[expose][label]=Title contains"
    step 5 chain $N/add-handler/$V/page_1/argument "Add and configure contextual filters" \
        "name[node_field_data.nid]=node_field_data.nid" -- Apply
    step 6 chain $N/add-handler/$V/page_1/header "Add and configure header" \
        "name[views.area_text_custom]=views.area_text_custom" \
        -- Apply "options[content]=<p>VU4 journey header</p>"
    step 7 submit $N/display/$V/page_1/style_options Apply "style_options[info][title][sortable]=1"
    step 8 edit $E/page_1 Save
}

side php "$PHP"
python3 "$J/rows.py" drop "$DB" $V
side rupal "$RUPAL"
python3 "$J/rows.py" clear "$DB" $V
bad=0
for n in 1 2 3 4 5 6 7 8; do
    echo "== step $n"
    MASK_UUID=1 python3 "$J/rows.py" cmp "$OUT/php-$n" "$OUT/rupal-$n" || bad=1
    if ls "$OUT/php/$n"/*.json >/dev/null 2>&1; then
        python3 -I "$J/compare_ajax.py" "$OUT/php/$n" "$OUT/rupal/$n" | grep "commands equal" || bad=1
    fi
done
exit $bad
