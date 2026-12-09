#!/bin/bash
# The views plugins journey: a view made
# with the wizard, then the new handlers added and configured through the
# no-JS Views UI forms, the same steps on PHP (Claro, database `vp_scratch`)
# and on Rupal (Rupal's admin theme `rupal_admin`, database `vp_rupal`, a
# copy of `vp_scratch` taken before the journey, see README.md); the
# tempstore and config rows after each step compared byte for byte
# (`../journeys/views-ui/rows.py cmp`, the UUID masked).
#
#   journey.sh <php base> <rupal base> <out dir>
#
# Steps on the new view `vp_journey`:
#   1 the wizard: all content, a page at /vp-journey (fields), newest first
#   2 "Add and configure filter criteria": Content: Authored on
#   3 its options: ">=" an offset "-1 year" (the `date` filter)
#   4 "Add and configure sort criteria": Global: Random, Apply (`random`)
#   5 the wizard's "Authored on" sort: granularity "day" (`date`)
#   6 "Add and configure filter criteria": Content: ID, "between" 2 and 12
#     (the `numeric` filter)
#   7 "Add and configure header": Global: Result summary, Apply (`result`)
#   8 Save
# Scratch sites only: JOURNEY_HOST must name the site; PHP_DB and
# RUPAL_DB name other databases than vp_scratch and vp_rupal.
set -u
J=$(cd "$(dirname "$0")/../journeys/views-ui" && pwd)
V=vp_journey
PHP=$1
RUPAL=$2
OUT=$3
E=/admin/structure/views/view/$V/edit
N=/admin/structure/views/nojs
: "${JOURNEY_HOST:?set JOURNEY_HOST to the scratch site}"
rm -rf "$OUT"
mkdir -p "$OUT"
WIZ='{"label": "VP journey", "id": "vp_journey", "show[type]": "all",
  "page[title]": "VP journey", "page[path]": "vp-journey",
  "page[style][style_plugin]": "default", "page[style][row_plugin]": "fields"}'

side() {
    local name=$1 base=$2 db=$3
    python3 "$J/rows.py" drop "$db" $V
    # PHP keeps a deleted view in its caches: rebuild them.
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
    step 3 nojs $N/handler/$V/page_1/filter/created Apply "options[operator]=>=" \
        "options[value][type]=offset" "options[value][value]=-1 year"
    dump 3
    step 4 nojs $N/add-handler/$V/page_1/sort "Add and configure sort criteria" \
        "name[views.random]=views.random"
    step 4 nojs $N/handler/$V/page_1/sort/random Apply
    dump 4
    step 5 nojs $N/handler/$V/page_1/sort/created Apply "options[granularity]=day"
    dump 5
    step 6 nojs $N/add-handler/$V/page_1/filter "Add and configure filter criteria" \
        "name[node_field_data.nid]=node_field_data.nid"
    step 6 nojs $N/handler/$V/page_1/filter/nid Apply "options[operator]=between" \
        "options[value][min]=2" "options[value][max]=12"
    dump 6
    step 7 nojs $N/add-handler/$V/page_1/header "Add and configure header" \
        "name[views.result]=views.result"
    step 7 nojs $N/handler/$V/page_1/header/result Apply
    dump 7
    step 8 edit $E/page_1 Save
    dump 8
}

side php "$PHP" "${PHP_DB:-vp_scratch}"
side rupal "$RUPAL" "${RUPAL_DB:-vp_rupal}"
bad=0
for n in 1 2 3 4 5 6 7 8; do
    echo "== step $n"
    MASK_UUID=1 python3 "$J/rows.py" cmp "$OUT/php-$n" "$OUT/rupal-$n" || bad=1
done
exit $bad
