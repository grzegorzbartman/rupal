#!/bin/bash
# Resets both sides of the config import journey from the snapshot `cfg_base`
# (README): the PHP scratch site `cfg-php` (database `cfg_php`) and its copy
# `cfg_rust`, served by Rupal from the site folder `cfg-rust` (a copy of the
# PHP site's settings.php with its own public files and sync directory), the
# Rupal themes enabled with `theme:enable`, `rupal serve` on $PORT.
#   RUPAL_BIN=<rupal binary> [PORT=8153] [SIDE=both|php|rust] reset.sh
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
B=${RUPAL_BIN:?the rupal binary}
PORT=${PORT:-8153}
SIDE=${SIDE:-both}
WEB=/home/dev/rupal-ref/web
db_copy() {
  su - dev -c "cd ~/rupal-ref && ddev exec 'mariadb -hdb -uroot -proot --skip-ssl -e \"DROP DATABASE IF EXISTS $2; CREATE DATABASE $2;\" && mariadb-dump -hdb -uroot -proot --skip-ssl $1 | mariadb -hdb -uroot -proot --skip-ssl $2'" > /dev/null 2>&1
}
files_reset() {
  # The public files and the sync directory: only what the journey writes.
  local site=$1
  local sync
  sync=$(sed -n "s/^\$settings\['config_sync_directory'\] = '\(.*\)';/\1/p" "$WEB/sites/$site/settings.php")
  case "$sync" in sites/$site/files/config_*/sync) ;; *) echo "unexpected sync directory: $sync"; exit 1 ;; esac
  rm -rf "${WEB:?}/${sync:?}"/* "$WEB/sites/$site/files/cfgimp"* "$WEB/sites/$site/files/"*logo* "$WEB/sites/$site/files/"*favicon* 2>/dev/null || true
  mkdir -p "$WEB/$sync"
  chmod 777 "$WEB/$sync"
}
if [ "$SIDE" != rust ]; then
  db_copy cfg_base cfg_php
  files_reset cfg-php
  # temporary:// of PHP (the uploads' temporary managed files).
  su - dev -c "cd ~/rupal-ref && ddev exec 'rm -f /tmp/cfgimp*'" > /dev/null 2>&1
  su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://cfg-php cr" > /dev/null 2>&1
fi
[ "$SIDE" = php ] && exit 0
if ! grep -q "file_public_path'] = 'sites/cfg-rust/files'" "$WEB/sites/cfg-rust/settings.php" 2>/dev/null; then
  mkdir -p "$WEB/sites/cfg-rust/files"
  sed 's#sites/cfg-php/#sites/cfg-rust/#g' "$WEB/sites/cfg-php/settings.php" > "$WEB/sites/cfg-rust/settings.php"
  # Rupal's public files default to sites/default/files wherever the
  # settings.php is: the copy names its own folder.
  echo "\$settings['file_public_path'] = 'sites/cfg-rust/files';" >> "$WEB/sites/cfg-rust/settings.php"
  chown -R dev:dev "$WEB/sites/cfg-rust"
  chmod 777 "$WEB/sites/cfg-rust/files"
fi
ST=$WEB/sites/cfg-rust/settings.php
export RUPAL_DATABASE_URL=mysql://root:root@127.0.0.1:26203/cfg_rust
if [ -f "$D/rust-serve.pid" ]; then kill "$(cat "$D/rust-serve.pid")" 2>/dev/null || true; sleep 1; fi
db_copy cfg_base cfg_rust
files_reset cfg-rust
# temporary:// of Rupal (the system temp directory).
rm -f "${TMPDIR:-/tmp}"/cfgimp*
"$B" --settings "$ST" theme:enable rupal_admin --admin > /dev/null 2>&1
"$B" --settings "$ST" theme:enable rupal_front --default > /dev/null 2>&1
nohup "$B" --settings "$ST" serve --docroot "$WEB" --listen 127.0.0.1:$PORT > "$D/rust-serve.log" 2>&1 &
echo $! > "$D/rust-serve.pid"
for _ in $(seq 1 60); do
  if curl -s -o /dev/null --noproxy '*' http://127.0.0.1:$PORT/robots.txt; then echo "rupal serve on $PORT"; exit 0; fi
  sleep 1
done
echo "serve did not start"; tail -5 "$D/rust-serve.log"; exit 1
