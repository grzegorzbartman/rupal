#!/bin/bash
# Resets both sides of the CKEditor 5 journey from the snapshot `ck5_base`
# (README): the PHP scratch site `ck5-php` (database `ck5_php`) and its copy
# `ck5_rust`, served by Rupal from the site folder `ck5-rust` (a copy of the
# PHP site's settings.php with its own public files), the Rupal themes
# enabled with `theme:enable`, `rupal serve` on $PORT.
#   RUPAL_BIN=<rupal binary> [PORT=8156] [SIDE=both|php|rust] reset.sh
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
B=${RUPAL_BIN:?the rupal binary}
PORT=${PORT:-8156}
SIDE=${SIDE:-both}
WEB=/home/dev/rupal-ref/web
db_copy() {
  su - dev -c "cd ~/rupal-ref && ddev exec 'mariadb -hdb -uroot -proot --skip-ssl -e \"DROP DATABASE IF EXISTS $2; CREATE DATABASE $2;\" && mariadb-dump -hdb -uroot -proot --skip-ssl $1 | mariadb -hdb -uroot -proot --skip-ssl $2'" > /dev/null 2>&1
}
files_reset() {
  # The uploaded inline images only.
  rm -rf "$WEB/sites/$1/files/inline-images" 2>/dev/null || true
}
if [ "$SIDE" != rust ]; then
  db_copy ck5_base ck5_php
  files_reset ck5-php
  su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://ck5-php cr" > /dev/null 2>&1
fi
[ "$SIDE" = php ] && exit 0
if ! grep -q "file_public_path'] = 'sites/ck5-rust/files'" "$WEB/sites/ck5-rust/settings.php" 2>/dev/null; then
  mkdir -p "$WEB/sites/ck5-rust/files"
  sed 's#sites/ck5-php/#sites/ck5-rust/#g' "$WEB/sites/ck5-php/settings.php" > "$WEB/sites/ck5-rust/settings.php"
  # Rupal's public files default to sites/default/files.
  echo "\$settings['file_public_path'] = 'sites/ck5-rust/files';" >> "$WEB/sites/ck5-rust/settings.php"
  chown -R dev:dev "$WEB/sites/ck5-rust"
  chmod 777 "$WEB/sites/ck5-rust/files"
fi
ST=$WEB/sites/ck5-rust/settings.php
export RUPAL_DATABASE_URL=mysql://root:root@127.0.0.1:26203/ck5_rust
if [ -f "$D/rust-serve.pid" ]; then kill "$(cat "$D/rust-serve.pid")" 2>/dev/null || true; sleep 1; fi
db_copy ck5_base ck5_rust
files_reset ck5-rust
"$B" --settings "$ST" theme:enable rupal_admin --admin > /dev/null 2>&1
"$B" --settings "$ST" theme:enable rupal_front --default > /dev/null 2>&1
nohup "$B" --settings "$ST" serve --site-root "$WEB" --listen 127.0.0.1:$PORT > "$D/rust-serve.log" 2>&1 &
echo $! > "$D/rust-serve.pid"
for _ in $(seq 1 60); do
  if curl -s -o /dev/null --noproxy '*' http://127.0.0.1:$PORT/robots.txt; then echo "rupal serve on $PORT"; exit 0; fi
  sleep 1
done
echo "serve did not start"; tail -5 "$D/rust-serve.log"; exit 1
