#!/usr/bin/env bash
# Layout Builder journeys: PHP and Rupal each run the journey on
# node 1 of the lb-scratch site from the same database state (a dump is restored between
# the runs and at the end), then the layout rows, the block_content revision rows and
# inline_block_usage are compared. Run as root from the repository root with Rupal serving
# lb_scratch on $RUPAL_URL (see parity/layout_builder/run.sh).
#   parity/layout_builder/run-journey.sh [edit|delete] [out dir]
# edit: journey_edit.py (a new node revision). delete: journey_delete.py; before the dump
# the inline block's usage row gets `layout_entity_id = 1`, as the Layout Builder UI writes
# it (the API-made row of setup.php has NULL: the node had no ID in presave).
set -euo pipefail
cd "$(dirname "$0")/../.."
journey="${1:-edit}"
out="${2:-/tmp/lb-journey-$journey}"
mkdir -p "$out"
web_port=$(docker port ddev-rupal-ref-web 80/tcp | head -1 | sed 's/.*://')
php_url="${PHP_URL:-http://127.0.0.1:$web_port}"
rupal_url="${RUPAL_URL:-http://127.0.0.1:8381}"
db=lb_scratch
mysql() { docker exec -i ddev-rupal-ref-db mysql -uroot -proot "$@" 2> /dev/null; }
rows() {
  mysql -N "$db" -e "
    SELECT 'layout', entity_id, revision_id, delta, HEX(layout_builder__layout_section) FROM node__layout_builder__layout ORDER BY revision_id, delta;
    SELECT 'layout_revision', entity_id, revision_id, delta, HEX(layout_builder__layout_section) FROM node_revision__layout_builder__layout ORDER BY revision_id, delta;
    SELECT 'block_content', id, revision_id, uuid FROM block_content ORDER BY id;
    SELECT 'block_content_revision', id, revision_id, revision_log FROM block_content_revision ORDER BY revision_id;
    SELECT 'block_content_field_revision', id, revision_id, info FROM block_content_field_revision ORDER BY revision_id;
    SELECT 'block_content_revision__body', entity_id, revision_id, body_value FROM block_content_revision__body ORDER BY revision_id;
    SELECT 'inline_block_usage', block_content_id, layout_entity_type, layout_entity_id FROM inline_block_usage ORDER BY block_content_id;
    SELECT 'node_field_revision', nid, vid, title FROM node_field_revision ORDER BY vid;"
}
empty_caches() {
  local t
  for t in $(mysql -N "$db" -e "SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name LIKE 'cache%' AND table_name <> 'cachetags'"); do
    mysql "$db" -e "DELETE FROM $t"
  done
}
if [ "$journey" = delete ]; then
  mysql "$db" -e "UPDATE inline_block_usage SET layout_entity_id = '1' WHERE layout_entity_type = 'node' AND layout_entity_id IS NULL"
fi
docker exec ddev-rupal-ref-db sh -c "mysqldump -uroot -proot $db > /tmp/lb-journey-before.sql" 2> /dev/null
restore() { docker exec ddev-rupal-ref-db sh -c "mysql -uroot -proot $db < /tmp/lb-journey-before.sql" 2> /dev/null; }
trap 'restore; if [ "$journey" = delete ]; then mysql "$db" -e "UPDATE inline_block_usage SET layout_entity_id = NULL WHERE layout_entity_id = '"'"'1'"'"'"; fi' EXIT
rows > "$out/before.tsv"
empty_caches
JOURNEY_HOST=lb-scratch python3 -I "parity/layout_builder/journey_$journey.py" "$php_url"
rows > "$out/php.tsv"
restore
empty_caches
JOURNEY_HOST=lb-scratch python3 -I "parity/layout_builder/journey_$journey.py" "$rupal_url"
rows > "$out/rupal.tsv"
if diff "$out/php.tsv" "$out/rupal.tsv" > "$out/diff.txt"; then
  echo "journey rows equal ($(wc -l < "$out/php.tsv") rows)"
else
  echo "journey rows differ: $out/diff.txt"
fi
