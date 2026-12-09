#!/usr/bin/env bash
# The workspaces views parity: PHP's SQL and
# rows of the `content` and `promoted_content` views in Live and in the
# `stage` workspace on a scratch site. Never on `db`.
#
#   views_parity.sh up        scratch site wsv-scratch (scratch.sh up), the
#                             articles of views_setup.php, promoted_content on
#   views_parity.sh golden    PHP's matrix -> modules/views/tests/fixtures/workspaces_matrix.json
#   views_parity.sh down      drop the scratch site
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../../.." && pwd)"
export WS_SITE="${WS_SITE:-wsv-scratch}"
S="$WS_SITE"
ref=/home/dev/rupal-ref
spikes="$ref/rupal-spikes/workspaces-views"
drush() { su - dev -c "cd $ref && ddev drush --uri=http://$S $*"; }
case "${1:?up|golden|down}" in
  up)
    "$here/scratch.sh" up
    mkdir -p "$spikes"
    cp "$here/views_setup.php" "$here/views_matrix.php" "$spikes/"
    cp "$repo/modules/views/tests/fixtures/views.view.rupal_fields.yml" "$spikes/"
    chown -R dev:dev "$spikes"
    drush php:script rupal-spikes/workspaces-views/views_setup.php
    drush views:enable promoted_content
    drush cr
    ;;
  golden)
    cp "$here/views_matrix.php" "$spikes/"
    cp "$repo/modules/views/tests/fixtures/views.view.rupal_fields.yml" "$spikes/"
    chown -R dev:dev "$spikes"
    drush php:script rupal-spikes/workspaces-views/views_matrix.php \
      > "$repo/modules/views/tests/fixtures/workspaces_matrix.json"
    echo "wrote modules/views/tests/fixtures/workspaces_matrix.json"
    ;;
  down)
    "$here/scratch.sh" down
    rm -rf "$spikes"
    ;;
esac
