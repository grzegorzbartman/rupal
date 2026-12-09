#!/usr/bin/env bash
# `rupal serve` (the drupal-themes build) on the copy `fui_rupal` of the
# scratch site (scratch.sh copy). Usage: serve.sh <rupal binary> <port>
# Stop with `pkill -f "<rupal binary> .*serve.*<port>"`.
set -euo pipefail
bin=${1:?rupal binary}
listen_port=${2:?port}
S="${FUI_SITE:-fui-scratch}"
COPY="${FUI_COPY:-fui_rupal}"
site=/home/dev/rupal-ref/web/sites/$S
port=$(su - dev -c "cd ~/rupal-ref && ddev describe -j" 2>/dev/null | python3 -c 'import json,sys; print(json.load(sys.stdin)["raw"]["dbinfo"]["published_port"])')
RUPAL_HASH_SALT=$(sed -n "s/^\$settings\['hash_salt'\] = '\(.*\)';$/\1/p" "$site/settings.php")
export RUPAL_HASH_SALT
RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$port/$COPY" exec "$bin" \
  --settings "$site/settings.php" \
  serve --site-root /home/dev/rupal-ref/web --listen "127.0.0.1:$listen_port"
