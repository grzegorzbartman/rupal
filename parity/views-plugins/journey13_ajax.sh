#!/bin/bash
# The AJAX variants of the forms after
# journey13.sh (the view `vp_journey13` saved on both sides): each dialog
# opened (and the edit details form submitted) as `Drupal.ajax` sends it
# (`../journeys/views-ui/ajax.py`); the AJAX command names of PHP's and
# Rupal's responses compared in order. The dialog HTML is not compared
# (Claro against Rupal's own templates), and the asset commands
# (`settings`, `add_css`, `add_js`: Drupal's libraries and drupalSettings,
# which a page of Rupal's themes does not use) are masked. The tempstore
# rows the submit writes are cleared at the end.
#
#   JOURNEY_HOST=<site> journey13_ajax.sh <php base> <rupal base> <out dir>
set -u
J=$(cd "$(dirname "$0")/../journeys/views-ui" && pwd)
V=vp_journey13
PHP=$1
RUPAL=$2
OUT=$3
N=/admin/structure/views/nojs
: "${JOURNEY_HOST:?set JOURNEY_HOST to the scratch site}"
DB=${JOURNEY_HOST//-/_}
rm -rf "$OUT"
mkdir -p "$OUT"
CASES=(
    "analyze open $N/analyze/$V/page_1"
    "reorder open $N/reorder-displays/$V/page_1"
    "rearrange-filter open $N/rearrange-filter/$V/page_1"
    "handler-extra open $N/handler-extra/$V/page_1/field/title"
    "handler-group open $N/handler-group/$V/block_1/field/title"
    "sort-exposed open $N/handler/$V/page_1/sort/created"
    "filter-grouped open $N/handler/$V/page_1/filter/title"
    "relationship open $N/handler/$V/page_1/relationship/term_node_tid"
    "field-multiple open $N/handler/$V/page_1/field/field_tags"
    "edit-details submit $N/edit-details/$V/page_1 Apply label=VP journey 13 AJAX"
)
bad=0
n=0
for c in "${CASES[@]}"; do
    read -r name mode path rest <<<"$c"
    for side in php rupal; do
        base=$PHP
        [ "$side" = rupal ] && base=$RUPAL
        if [ -n "${rest:-}" ]; then
            op=${rest%% *}
            kv=${rest#* }
            python3 "$J/ajax.py" "$base" "$OUT/$side/$name" "$mode" "$path" "$op" "$kv" \
                >"$OUT/$side-$name.log" 2>&1
        else
            python3 "$J/ajax.py" "$base" "$OUT/$side/$name" "$mode" "$path" \
                >"$OUT/$side-$name.log" 2>&1
        fi
    done
    python3 "$J/rows.py" clear "$DB" $V
    python3 "$J/rows.py" clear "${DB}_rupal" $V
    n=$((n + 1))
    mask='s/"\(settings\|add_css\|add_js\)", //g'
    a=$(grep -o '"commands": \[[^]]*\]' "$OUT/php-$name.log" | sed "$mask")
    b=$(grep -o '"commands": \[[^]]*\]' "$OUT/rupal-$name.log" | sed "$mask")
    if [ -n "$a" ] && [ "$a" = "$b" ]; then
        echo "$name: equal ${a//$'\n'/ | }"
    else
        bad=$((bad + 1))
        echo "$name: DIFFER"
        echo "  php   ${a//$'\n'/ | }"
        echo "  rupal ${b//$'\n'/ | }"
    fi
done
echo "journey13 ajax: $((n - bad))/$n command lists equal"
exit $((bad > 0))
