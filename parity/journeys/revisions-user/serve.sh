#!/usr/bin/env bash
# Rupal (the `drupal-themes` build) serving the scratch database of
# scratch.sh: `serve.sh <rupal binary> <port>` (foreground).
set -euo pipefail
S="${RU_SITE:-ru-scratch}"
DB="${S//-/_}"
ref=/home/dev/rupal-ref
port_db="$(su - dev -c "cd $ref && ddev describe -j" 2>/dev/null | python3 -c 'import json,sys; print(json.load(sys.stdin)["raw"]["dbinfo"]["published_port"])')"
salt="$(sed -n "s/^\$settings\['hash_salt'\] = '\(.*\)';/\1/p" "$ref/web/sites/$S/settings.php" | tail -1)"
exec env RUPAL_HASH_SALT="$salt" RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$port_db/$DB" \
  "${1:?rupal binary}" --settings "$ref/web/sites/$S/settings.php" \
  serve --site-root "$ref/web" --listen "127.0.0.1:${2:?port}"
