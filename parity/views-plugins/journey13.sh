#!/bin/bash
# The Views UI journey of the forms of the
# edit page that answered 501 before (EditDetails, ReorderDisplays, Analyze,
# RearrangeFilter with filter groups, ConfigHandlerExtra, ConfigHandlerGroup),
# "Expose sort", grouped filters, the relationship forms and the
# multiple-value settings of a field, through the no-JS Views UI: the same
# steps on PHP (Claro, database `<site>`) and on Rupal (`rupal_admin`,
# database `<site>_rupal`, a copy taken before the journey: pages.sh setup);
# the tempstore and config rows after each step compared
# (`../journeys/views-ui/rows.py cmp`, the UUID masked), then the tag
# autocomplete JSON and the saved view's pages (`journey13_pages.py`, after a
# restart of the Rupal server).
#
#   JOURNEY_HOST=<site> journey13.sh <php base> <rupal base> <out dir>
#
# Steps on the new view `vp_journey13` (a table of content):
#   1 the wizard: all content, a page at /vp-journey13 (table of fields)
#   2 Edit view name/description: label, description, tags
#   3 "Add Block", then Reorder displays: the block before the page
#   4 Analyze view, "Ok" (nothing changes)
#   5 "Add and configure filter criteria": Title (contains "a"), ID (>= 1);
#     And/Or Rearrange: "Create new filter group" (the form cache)
#   6 Rearrange filters: ID in group 2 (OR), AND between the groups (the grouped
#     title filter of step 11 then decides the rows), Apply
#   7 "Add and configure filter criteria": Has taxonomy term (the extra
#     settings form first: dropdown with hierarchy)
#   8 Rearrange filters: the term filter removed
#   9 "Add and configure relationships": the author (required), the terms
#     of the node (vocabulary tags); "Add and configure fields": the
#     author's name through the author relationship
#  10 the sort on Authored on exposed ("Expose sort", label), the exposed
#     form's sort settings (sort label, ascending/descending)
#  11 the title filter exposed, then grouped ("Grouped filters", three group items, a
#     default group)
#  12 the field Tags (`field_tags`): multiple values settings (display all
#     values in the same row, 2 values, separator " | ")
#  13 Use aggregation on the block display only (override), the aggregation
#     type of the title field (count) and of the sort (max) there
#  14 Save
# Scratch sites only.
set -u
J=$(cd "$(dirname "$0")/../journeys/views-ui" && pwd)
H=$(cd "$(dirname "$0")" && pwd)
V=vp_journey13
PHP=$1
RUPAL=$2
OUT=$3
E=/admin/structure/views/view/$V/edit
N=/admin/structure/views/nojs
: "${JOURNEY_HOST:?set JOURNEY_HOST to the scratch site}"
DB=${JOURNEY_HOST//-/_}
STEPS=${STEPS:-14}
rm -rf "$OUT"
mkdir -p "$OUT"
WIZ='{"label": "VP journey 13", "id": "vp_journey13", "show[type]": "all",
  "page[title]": "VP journey 13", "page[path]": "vp-journey13",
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
    step 2 nojs $N/edit-details/$V/page_1 Apply "label=VP journey 13 renamed" \
        "description=The journey of revision 13" "tag=Default, Journey13, journal"
    dump 2
    step 3 edit $E/page_1 "Add Block"
    step 3 nojs $N/reorder-displays/$V/page_1 Apply "displays[block_1][weight]=-1" \
        "displays[page_1][weight]=2"
    dump 3
    step 4 nojs $N/analyze/$V/page_1 Ok
    dump 4
    add 5 filter "filter criteria" node_field_data.title
    step 5 nojs $N/handler/$V/page_1/filter/title Apply "options[operator]=contains" \
        "options[value]=a"
    add 5 filter "filter criteria" node_field_data.nid
    step 5 nojs $N/handler/$V/page_1/filter/nid Apply "options[operator]=>=" \
        "options[value][value]=1"
    step 5 nojs $N/rearrange-filter/$V/page_1 "Create new filter group"
    dump 5
    step 6 nojs $N/rearrange-filter/$V/page_1 Apply "filters[nid][group]=2" \
        "filter_groups[groups][2]=OR" "filter_groups[operator]=AND"
    dump 6
    [ "$STEPS" -ge 7 ] || return
    add 7 filter "filter criteria" taxonomy_index.tid
    step 7 nojs $N/handler-extra/$V/page_1/filter/tid Apply "options[type]=select" \
        "options[hierarchy]=1"
    dump 7
    step 8 nojs $N/rearrange-filter/$V/page_1 Apply "filters[tid][removed]=1"
    dump 8
    [ "$STEPS" -ge 9 ] || return
    add 9 relationship relationships node_field_data.uid
    step 9 nojs $N/handler/$V/page_1/relationship/uid Apply "options[required]=1"
    add 9 relationship relationships node_field_data.term_node_tid
    step 9 nojs $N/handler/$V/page_1/relationship/term_node_tid Apply \
        "options[vids][tags]=tags" "options[admin_label]=Terms"
    add 9 field fields users_field_data.name
    step 9 nojs $N/handler/$V/page_1/field/name Apply "options[relationship]=uid" \
        "options[label]=Author"
    dump 9
    [ "$STEPS" -ge 10 ] || return
    step 10 nojs $N/handler/$V/page_1/sort/created "Expose sort"
    step 10 nojs $N/handler/$V/page_1/sort/created Apply "options[expose][label]=Date"
    step 10 nojs $N/display/$V/page_1/exposed_form_options Apply \
        "exposed_form_options[exposed_sorts_label]=Order by" \
        "exposed_form_options[expose_sort_order]=1" \
        "exposed_form_options[sort_asc_label]=Old first" \
        "exposed_form_options[sort_desc_label]=New first"
    dump 10
    [ "$STEPS" -ge 11 ] || return
    step 11 nojs $N/handler/$V/page_1/filter/title "Expose filter"
    step 11 nojs $N/handler/$V/page_1/filter/title "Grouped filters"
    step 11 nojs $N/handler/$V/page_1/filter/title Apply \
        "options[group_info][label]=Title has" "options[group_info][identifier]=th" \
        "options[group_info][default_group]=1" \
        "options[group_info][group_items][1][title]=An a" \
        "options[group_info][group_items][1][operator]=contains" \
        "options[group_info][group_items][1][value]=a" \
        "options[group_info][group_items][2][title]=Starts with T" \
        "options[group_info][group_items][2][operator]=starts" \
        "options[group_info][group_items][2][value]=T" \
        "options[group_info][group_items][3][title]=Has an e" \
        "options[group_info][group_items][3][operator]=contains" \
        "options[group_info][group_items][3][value]=e"
    dump 11
    [ "$STEPS" -ge 12 ] || return
    add 12 field fields node__field_tags.field_tags
    step 12 nojs $N/handler/$V/page_1/field/field_tags Apply "options[group_rows]=1" \
        "options[delta_limit]=2" "options[separator]= | "
    dump 12
    [ "$STEPS" -ge 13 ] || return
    step 13 nojs $N/display/$V/block_1/group_by Apply "group_by=1" "override[dropdown]=block_1"
    step 13 nojs $N/handler-group/$V/block_1/field/title Apply "options[group_type]=count"
    step 13 nojs $N/handler-group/$V/block_1/sort/created Apply "options[group_type]=max"
    dump 13
    step 14 edit $E/page_1 Save
    dump 14
}

side php "$PHP" "$DB"
side rupal "$RUPAL" "${DB}_rupal"
bad=0
for f in "$OUT"/php-*.config; do
    n=${f##*/php-}
    n=${n%.config}
    echo "== step $n"
    # The raw comparison; the tempstore verdict is the masked one below.
    MASK_UUID=1 python3 "$J/rows.py" cmp "$OUT/php-$n" "$OUT/rupal-$n" | tee "$OUT/cmp-$n.txt"
    grep -q "^config: DIFFER" "$OUT/cmp-$n.txt" && bad=1
done
# PHP stores the option defaults and the expose and group labels of the
# views data as TranslatableMarkup objects; Rupal stores the strings (PHP
# reads both): the tempstore rows again with that mask.
echo "== tempstore rows with the TranslatableMarkup mask"
python3 "$H/tempstore_cmp.py" "$OUT" | tee "$OUT/tempstore-masked.txt"
grep -q DIFFER "$OUT/tempstore-masked.txt" && bad=1
# Rupal builds view routes at boot: PAGES=1 runs the page checks here (a
# rerun, when the server already knows the view's route); else run
# journey13_pages.py after restarting the server (README).
if [ "${PAGES:-0}" = 1 ]; then
    python3 "$H/journey13_pages.py" "$PHP" "$RUPAL" "$OUT" || bad=1
fi
exit $bad
