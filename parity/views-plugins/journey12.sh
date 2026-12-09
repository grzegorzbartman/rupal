#!/bin/bash
# The Views UI journey of the options
# forms of the field plugins of revision 11 and of the many-to-one
# arguments, through the no-JS Views UI, the same steps on PHP (Claro,
# database `<site>`) and on Rupal (`rupal_admin`, database `<site>_rupal`, a
# copy taken before the journey: pages.sh setup); the tempstore and config
# rows after each step compared (`../journeys/views-ui/rows.py cmp`, the
# UUID masked).
#
#   JOURNEY_HOST=<site> journey12.sh <php base> <rupal base> <out dir>
#
# Steps on the new view `vp_journey12` (a table of content):
#   1 the wizard: all content, a page at /vp-journey12 (table of fields)
#   2 "Add and configure fields": Link to Content (`entity_link`), Apply
#     with its text, "Output the URL as text" off, absolute on
#   3 Global: View result counter (`counter`), start at 5
#   4 Global: Custom text (`custom`), a rewrite with the title token
#   5 Link to edit Content and Link to delete Content (`entity_link_edit`,
#     `entity_link_delete`), their texts
#   6 Global: Dropbutton (`dropbutton`) of the edit and delete links, no
#     destination
#   7 Operations links (`entity_operations`), with the destination
#   8 "Add and configure contextual filters": Has taxonomy term ID
#     (`taxonomy_index_tid`): multiple values, reduce duplicates, the
#     summary when absent
#   9 Save
# Scratch sites only.
set -u
J=$(cd "$(dirname "$0")/../journeys/views-ui" && pwd)
V=vp_journey12
PHP=$1
RUPAL=$2
OUT=$3
E=/admin/structure/views/view/$V/edit
N=/admin/structure/views/nojs
: "${JOURNEY_HOST:?set JOURNEY_HOST to the scratch site}"
DB=${JOURNEY_HOST//-/_}
rm -rf "$OUT"
mkdir -p "$OUT"
WIZ='{"label": "VP journey 12", "id": "vp_journey12", "show[type]": "all",
  "page[title]": "VP journey 12", "page[path]": "vp-journey12",
  "page[style][style_plugin]": "table", "page[style][row_plugin]": "fields"}'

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
    add() {
        step "$1" nojs $N/add-handler/$V/page_1/"$2" "Add and configure ${3}" "name[$4]=$4"
    }
    dump() { python3 "$J/rows.py" dump "$db" $V "$OUT/$name-$1" >/dev/null; }
    WIZ=$WIZ python3 "$J/wizard.py" "$base" "$OUT/$name/1" >"$OUT/$name-1.log" 2>&1 ||
        echo "$name step 1 failed: $(tail -1 "$OUT/$name-1.log")"
    dump 1
    add 2 field fields node.view_node
    step 2 nojs $N/handler/$V/page_1/field/view_node Apply "options[text]=Read it" \
        "options[output_url_as_text]=" "options[absolute]=1"
    dump 2
    add 3 field fields views.counter
    step 3 nojs $N/handler/$V/page_1/field/counter Apply "options[counter_start]=5" \
        "options[label]=Row"
    dump 3
    add 4 field fields views.nothing
    step 4 nojs $N/handler/$V/page_1/field/nothing Apply \
        "options[alter][text]=<em>{{ title }}</em> ({{ counter }})" "options[hide_alter_empty]=1"
    dump 4
    add 5 field fields node.edit_node
    step 5 nojs $N/handler/$V/page_1/field/edit_node Apply "options[text]=Change"
    add 5 field fields node.delete_node
    step 5 nojs $N/handler/$V/page_1/field/delete_node Apply "options[text]=Remove" \
        "options[exclude]=1"
    dump 5
    add 6 field fields views.dropbutton
    step 6 nojs $N/handler/$V/page_1/field/dropbutton Apply \
        "options[fields][edit_node]=edit_node" "options[fields][delete_node]=delete_node" \
        "options[destination]="
    dump 6
    add 7 field fields node.operations
    step 7 nojs $N/handler/$V/page_1/field/operations Apply "options[destination]=1"
    dump 7
    add 8 argument "contextual filters" taxonomy_index.tid
    step 8 nojs $N/handler/$V/page_1/argument/tid Apply "options[break_phrase]=1" \
        "options[reduce_duplicates]=1" "options[default_action]=summary" \
        "options[summary][format]=default_summary"
    dump 8
    step 9 edit $E/page_1 Save
    dump 9
}

side php "$PHP" "$DB"
side rupal "$RUPAL" "${DB}_rupal"
bad=0
for n in 1 2 3 4 5 6 7 8 9; do
    echo "== step $n"
    MASK_UUID=1 python3 "$J/rows.py" cmp "$OUT/php-$n" "$OUT/rupal-$n" || bad=1
done
exit $bad
