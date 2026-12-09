#!/bin/bash
# Resets the Rupal copy from the base snapshot, enables the Rupal themes on it
# and (re)starts `rupal serve`.
#   RUPAL_BIN=<rupal binary> [SITE=r17-php BASE=r17_base DB=r17_rust PORT=8132] reset-rust.sh
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
B=${RUPAL_BIN:?the rupal binary}
SITE=${SITE:-r17-php}
BASE=${BASE:-r17_base}
DB=${DB:-r17_rust}
PORT=${PORT:-8132}
ST=/home/dev/rupal-ref/web/sites/$SITE/settings.php
export RUPAL_DATABASE_URL=mysql://root:root@127.0.0.1:26203/$DB
if [ -f "$D/rust-serve.pid" ]; then kill "$(cat "$D/rust-serve.pid")" 2>/dev/null || true; fi
su - dev -c "cd ~/rupal-ref && ddev exec 'mariadb -hdb -uroot -proot --skip-ssl -e \"DROP DATABASE IF EXISTS $DB; CREATE DATABASE $DB;\" && mariadb-dump -hdb -uroot -proot --skip-ssl $BASE | mariadb -hdb -uroot -proot --skip-ssl $DB'"
"$B" --settings "$ST" theme:enable rupal_admin --admin > /dev/null 2>&1
"$B" --settings "$ST" theme:enable rupal_front --default > /dev/null 2>&1
nohup "$B" --settings "$ST" serve --listen 127.0.0.1:$PORT > "$D/rust-serve.log" 2>&1 &
echo $! > "$D/rust-serve.pid"
for _ in $(seq 1 30); do
  if curl -s -o /dev/null --noproxy '*' http://127.0.0.1:$PORT/robots.txt; then echo "rupal serve on $PORT"; exit 0; fi
  sleep 1
done
echo "serve did not start"; tail -5 "$D/rust-serve.log"; exit 1
