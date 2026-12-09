#!/usr/bin/env bash
# The workspaces read alterations parity:
# PHP's entity query SQL and IDs, path alias lookups and the main menu tree in
# Live and in the `stage` workspace on a scratch site.
# Never on `db`.
#
#   query_parity.sh up        scratch site wsq-scratch (views_parity.sh up:
#                             articles 1-3, 2 edited and 4 new in stage), then
#                             query_setup.php (aliases, main menu links)
#   query_parity.sh golden    PHP's matrix ->
#                             crates/rupal-entity/tests/fixtures/workspaces_query/golden.json
#   query_parity.sh down      drop the scratch site
#
# Rust side: RUPAL_WSQ_MYSQL_URL=mysql://root:root@127.0.0.1:<db port>/wsq_scratch
# cargo test -p rupal-entity --test workspaces_query (and -p rupal-menu,
# -p rupal-page for the menu tree and the aliases on the database).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../../.." && pwd)"
export WS_SITE="${WS_SITE:-wsq-scratch}"
S="$WS_SITE"
ref=/home/dev/rupal-ref
spikes="$ref/rupal-spikes/workspaces-query"
fixtures="$repo/crates/rupal-entity/tests/fixtures/workspaces_query"
drush() { su - dev -c "cd $ref && ddev drush --uri=http://$S $*"; }
copy() {
  mkdir -p "$spikes"
  cp "$here/query_setup.php" "$here/query_matrix.php" "$fixtures/cases.json" "$spikes/"
  chown -R dev:dev "$spikes"
}
case "${1:?up|golden|down}" in
  up)
    "$here/views_parity.sh" up
    copy
    drush php:script rupal-spikes/workspaces-query/query_setup.php
    drush cr
    ;;
  golden)
    copy
    drush php:script rupal-spikes/workspaces-query/query_matrix.php > "$fixtures/golden.json"
    echo "wrote crates/rupal-entity/tests/fixtures/workspaces_query/golden.json"
    ;;
  down)
    "$here/views_parity.sh" down
    rm -rf "$spikes"
    ;;
esac
