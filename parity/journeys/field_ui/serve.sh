#!/usr/bin/env bash
# Starts `rupal serve` on the reference database for the Field UI journey
# (docs/guides/modules/field_ui.md). Usage: serve.sh <target dir> <port>
# Run as root; stop with `pkill -f "<target dir>/debug/rupal"`.
set -euo pipefail
target=${1:?target dir}
listen_port=${2:?port}
port=$(su - dev -c "cd ~/rupal-ref && ddev describe -j" | python3 -c 'import json,sys; print(json.load(sys.stdin)["raw"]["dbinfo"]["published_port"])')
RUPAL_HASH_SALT=$(sed -n "s/^\$settings\['hash_salt'\] = '\(.*\)';$/\1/p" /home/dev/rupal-ref/web/sites/default/settings.ddev.php)
export RUPAL_HASH_SALT
RUPAL_DATABASE_URL="mysql://db:db@127.0.0.1:$port/db" exec "$target/debug/rupal" \
  --settings /home/dev/rupal-ref/web/sites/default/settings.php \
  serve --site-root /home/dev/rupal-ref/web --listen "127.0.0.1:$listen_port"
