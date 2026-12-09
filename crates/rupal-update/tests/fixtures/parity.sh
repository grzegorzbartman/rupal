#!/usr/bin/env bash
# Update parity. Scratch databases only (names upd_*), DDEV MySQL.
#   parity.sh golden          PHP: drush site:install minimal into upd_php
#                             (--sites-subdir=upd-php), simulate.py, then write
#                             php_status.txt, php_status.json, php_updatedb.txt,
#                             php_rows_after.json (runs drush updatedb -y)
#   parity.sh rust <rupal>    Rupal: rupal site:install minimal into upd_rust,
#                             simulate.py; prints RUPAL_UPD_MYSQL for
#                             crates/rupal-cli/tests/update_parity.rs
#   parity.sh clean           drop upd_php, upd_rust and sites/upd-php
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ref=/home/dev/rupal-ref
port=$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')
drush() {
  docker exec -u "$(id -u dev)" -w /var/www/html ddev-rupal-ref-web vendor/bin/drush --uri=http://upd-php "$@"
}
case "$1" in
  golden)
    "$here/db.sh" reset upd_php
    su - dev -c "cd $ref && ddev drush site:install minimal -y --sites-subdir=upd-php \
      --db-url=mysql://root:root@db/upd_php --account-name=admin --account-pass=admin \
      --account-mail=admin@example.com --site-name=Rupal --site-mail=admin@example.com"
    python3 -I "$here/simulate.py" upd_php
    drush updatedb:status > "$here/php_status.txt"
    drush updatedb:status --format=json > "$here/php_status.json"
    drush updatedb -y > "$here/php_updatedb.txt" 2>&1
    python3 -I "$here/rows.py" upd_php > "$here/php_rows_after.json"
    ;;
  rust)
    "$here/db.sh" reset upd_rust
    "$2" site:install minimal --drupal-defaults --db-url "mysql://root:root@127.0.0.1:$port/upd_rust" \
      --site-name Rupal --account-pass admin >&2
    python3 -I "$here/simulate.py" upd_rust >&2
    echo "RUPAL_UPD_MYSQL=mysql://root:root@127.0.0.1:$port/upd_rust"
    ;;
  php-check)
    # PHP reads Rupal's bookkeeping rows: drush updatedb:status on upd_rust
    # after `rupal updatedb` must say "No database updates required".
    mkdir -p "$ref/web/sites/upd-rust"
    cat > "$ref/web/sites/upd-rust/settings.php" <<'EOF'
<?php
// Scratch site of crates/rupal-update/tests/fixtures/parity.sh php-check.
$databases['default']['default'] = [
  'database' => 'upd_rust', 'username' => 'root', 'password' => 'root',
  'host' => 'db', 'port' => 3306, 'driver' => 'mysql', 'prefix' => '',
  'namespace' => 'Drupal\\mysql\\Driver\\Database\\mysql',
  'autoload' => 'core/modules/mysql/src/Driver/Database/mysql/',
];
$settings['hash_salt'] = 'upd-rust-php-check';
$settings['config_sync_directory'] = '/tmp/upd-rust-sync';
EOF
    chown -R dev:dev "$ref/web/sites/upd-rust"
    docker exec -u "$(id -u dev)" -w /var/www/html ddev-rupal-ref-web vendor/bin/drush --uri=http://upd-rust updatedb:status
    rm -rf "$ref/web/sites/upd-rust"
    ;;
  clean)
    "$here/db.sh" drop upd_php
    "$here/db.sh" drop upd_rust
    rm -rf "$ref/web/sites/upd-php" "$ref/web/sites/upd-rust"
    ;;
  *) echo "unknown action $1" >&2; exit 1 ;;
esac
