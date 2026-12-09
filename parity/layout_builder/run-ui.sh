#!/usr/bin/env bash
# Layout Builder UI journey: PHP and Rupal each run
# parity/layout_builder/ui_journey.py on the lb2-scratch site from the same database state
# (restored between the runs and at the end), then the layout rows of nodes, the node
# revisions and the article view display are compared. New component UUIDs are random on
# both sides: each UUID that is not in the start state is masked as U<n>, numbered in
# order of appearance; the `updated` time of tempstore rows is masked. Run as root from the repository root with Rupal serving
# lb2_scratch on $RUPAL_URL (Host lb2-scratch).
#   parity/layout_builder/run-ui.sh <start dump inside the db container> [out dir] [step ...]
# The start dump: parity/layout_builder/setup-ui.php, Layout Builder enabled on the
# article display with "allow_custom" (Manage display, PHP), one GET of the defaults
# layout page (the sample entity of the tempstore), its section storage row deleted.
set -euo pipefail
cd "$(dirname "$0")/../.."
start="$1"
out="${2:-/tmp/lb-ui-journey}"
shift 2 || shift $#
rm -rf "$out/pages"
mkdir -p "$out"
web_port=$(docker port ddev-rupal-ref-web 80/tcp | head -1 | sed 's/.*://')
php_url="${PHP_URL:-http://127.0.0.1:$web_port}"
rupal_url="${RUPAL_URL:-http://127.0.0.1:8391}"
db=lb2_scratch
mysql() { docker exec -i ddev-rupal-ref-db mysql -uroot -proot "$@" 2> /dev/null; }
rows() {
  mysql -N "$db" -e "
    SELECT 'layout', entity_id, revision_id, delta, HEX(layout_builder__layout_section) FROM node__layout_builder__layout ORDER BY entity_id, delta;
    SELECT 'layout_revision', entity_id, revision_id, delta, HEX(layout_builder__layout_section) FROM node_revision__layout_builder__layout ORDER BY revision_id, delta;
    SELECT 'node_revision', nid, vid, revision_uid, revision_log, revision_default FROM node_revision ORDER BY vid;
    SELECT 'node_field_revision', nid, vid, title, status FROM node_field_revision ORDER BY vid;
    SELECT 'node', nid, vid FROM node ORDER BY nid;
    SELECT 'config', name, HEX(data) FROM config WHERE name = 'core.entity_view_display.node.article.default';
    SELECT 'tempstore', collection, name, HEX(value) FROM key_value_expire WHERE collection LIKE 'tempstore.shared.layout_builder.section_storage.%' ORDER BY collection, name;"
}
empty_caches() {
  local t
  for t in $(mysql -N "$db" -e "SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name LIKE 'cache%' AND table_name <> 'cachetags'"); do
    mysql "$db" -e "DELETE FROM $t"
  done
}
restore() { docker exec ddev-rupal-ref-db sh -c "mysql -uroot -proot $db < $start" 2> /dev/null; }
trap restore EXIT
restore
rows > "$out/before.raw"
empty_caches
JOURNEY_HOST=lb2-scratch python3 -I parity/layout_builder/ui_journey.py "$php_url" php "$out/pages" "$@" > "$out/php.log"
rows > "$out/php.raw"
restore
empty_caches
JOURNEY_HOST=lb2-scratch python3 -I parity/layout_builder/ui_journey.py "$rupal_url" rupal "$out/pages" "$@" > "$out/rupal.log"
rows > "$out/rupal.raw"
python3 -I parity/layout_builder/mask_rows.py "$out/before.raw" "$out/php.raw" > "$out/php.tsv"
python3 -I parity/layout_builder/mask_rows.py "$out/before.raw" "$out/rupal.raw" > "$out/rupal.tsv"
if diff "$out/php.tsv" "$out/rupal.tsv" > "$out/diff.txt"; then
  echo "journey rows equal ($(wc -l < "$out/php.tsv") rows)"
else
  echo "journey rows differ: $out/diff.txt"
fi
