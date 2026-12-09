#!/bin/bash
# The Views UI journey of the options forms
# of the exposed `date`/`numeric` filters and of the argument plugins of
# revision 10, through the no-JS Views UI, the same steps on PHP (Claro,
# database `<site>`) and on Rupal (`rupal_admin`, database `<site>_rupal`, a
# copy taken before the journey: pages.sh setup); the tempstore and config
# rows after each step compared (`../journeys/views-ui/rows.py cmp`, the
# UUID masked).
#
#   JOURNEY_HOST=<site> journey11.sh <php base> <rupal base> <out dir>
#
# Steps on the new view `vp_journey11`:
#   1 the wizard: all content, a page at /vp-journey11 (fields)
#   2 "Add and configure filter criteria": Content: Authored on
#   3 its "Expose filter" button
#   4 Apply: operator "between", offsets, identifier, labels, placeholders
#   5 "Add and configure filter criteria": Content: ID, "Expose filter"
#   6 Apply: operator ">=", value 3, "Remember the last selection" off,
#     required, a placeholder
#   7 "Add and configure contextual filters": Content: Created year + month,
#     the summary with the default summary style, newest first
#   8 "Add and configure contextual filters": Content: Content type, the
#     unformatted summary style
#   9 "Add and configure contextual filters": Content: Title, glossary mode
#     with a limit of 1, transform dashes
#  10 Save
# Scratch sites only.
set -u
J=$(cd "$(dirname "$0")/../journeys/views-ui" && pwd)
V=vp_journey11
PHP=$1
RUPAL=$2
OUT=$3
E=/admin/structure/views/view/$V/edit
N=/admin/structure/views/nojs
: "${JOURNEY_HOST:?set JOURNEY_HOST to the scratch site}"
DB=${JOURNEY_HOST//-/_}
rm -rf "$OUT"
mkdir -p "$OUT"
WIZ='{"label": "VP journey 11", "id": "vp_journey11", "show[type]": "all",
  "page[title]": "VP journey 11", "page[path]": "vp-journey11",
  "page[style][style_plugin]": "default", "page[style][row_plugin]": "fields"}'

side() {
    local name=$1 base=$2 db=$3
    python3 "$J/rows.py" drop "$db" $V
    if [ "$name" = php ]; then
        su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://$JOURNEY_HOST cr" >/dev/null 2>&1
    fi
    step() {
        local n=$1
        shift
        python3 "$J/ajax.py" "$base" "$OUT/$name/$n" "$@" >>"$OUT/$name-$n.log" 2>&1 ||
            echo "$name step $n failed: $(tail -1 "$OUT/$name-$n.log")"
    }
    dump() { python3 "$J/rows.py" dump "$db" $V "$OUT/$name-$1" >/dev/null; }
    WIZ=$WIZ python3 "$J/wizard.py" "$base" "$OUT/$name/1" >"$OUT/$name-1.log" 2>&1 ||
        echo "$name step 1 failed: $(tail -1 "$OUT/$name-1.log")"
    dump 1
    step 2 nojs $N/add-handler/$V/page_1/filter "Add and configure filter criteria" \
        "name[node_field_data.created]=node_field_data.created"
    dump 2
    step 3 nojs $N/handler/$V/page_1/filter/created "Expose filter"
    dump 3
    step 4 nojs $N/handler/$V/page_1/filter/created Apply "options[operator]=between" \
        "options[value][type]=offset" "options[value][min]=-2 years" "options[value][max]=now" \
        "options[expose][label]=Posted" "options[expose][identifier]=posted" \
        "options[expose][min_label]=From" "options[expose][max_label]=To" \
        "options[expose][min_placeholder]=-1 year" "options[expose][max_placeholder]=now"
    dump 4
    step 5 nojs $N/add-handler/$V/page_1/filter "Add and configure filter criteria" \
        "name[node_field_data.nid]=node_field_data.nid"
    step 5 nojs $N/handler/$V/page_1/filter/nid "Expose filter"
    dump 5
    step 6 nojs $N/handler/$V/page_1/filter/nid Apply "options[operator]=>=" \
        "options[value][value]=3" "options[expose][required]=1" \
        "options[expose][placeholder]=At least"
    dump 6
    step 7 nojs $N/add-handler/$V/page_1/argument "Add and configure contextual filters" \
        "name[node_field_data.created_year_month]=node_field_data.created_year_month"
    step 7 nojs $N/handler/$V/page_1/argument/created_year_month Apply \
        "options[default_action]=summary" "options[summary][sort_order]=desc" \
        "options[summary][format]=default_summary"
    dump 7
    step 8 nojs $N/add-handler/$V/page_1/argument "Add and configure contextual filters" \
        "name[node_field_data.type]=node_field_data.type"
    step 8 nojs $N/handler/$V/page_1/argument/type Apply \
        "options[default_action]=summary" "options[summary][format]=unformatted_summary"
    dump 8
    step 9 nojs $N/add-handler/$V/page_1/argument "Add and configure contextual filters" \
        "name[node_field_data.title]=node_field_data.title"
    step 9 nojs $N/handler/$V/page_1/argument/title Apply \
        "options[glossary]=1" "options[limit]=1" "options[transform_dash]=1"
    dump 9
    step 10 edit $E/page_1 Save
    dump 10
}

side php "$PHP" "$DB"
side rupal "$RUPAL" "${DB}_rupal"
bad=0
for n in 1 2 3 4 5 6 7 8 9 10; do
    echo "== step $n"
    MASK_UUID=1 python3 "$J/rows.py" cmp "$OUT/php-$n" "$OUT/rupal-$n" || bad=1
done
exit $bad
