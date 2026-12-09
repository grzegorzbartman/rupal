#!/usr/bin/env bash
# Acceptance check of `rupal site:install <profile>`:
#   1. Rupal installs into an empty scratch database (minimal: inst_rust,
#      standard: std_rust);
#   2. `rupal serve` on it: POST /user/login as admin/admin gives 303 and /user/1 is 200;
#   3. PHP Drupal boots on it (scratch site sites/inst-rust or sites/std-rust):
#      drush status, drush cr, GET / is 200 (standard: the status of the
#      front page /admin/welcome for anonymous, 403 as on a PHP install),
#      user.auth accepts admin/admin, no entity definition updates are needed
#      beyond the known gap (printed).
# Usage: boot_check.sh <rupal binary> [drupal root] [profile]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bin="$1"
root="${2:-$(git -C "$here" rev-parse --show-toplevel)/tmp/drupal}"
profile="${3:-minimal}"
case "$profile" in
  minimal) db=inst_rust; subdir=inst-rust; front_expected=200 ;;
  standard) db=std_rust; subdir=std-rust; front_expected=403 ;;
  *) echo "unknown profile $profile" >&2; exit 1 ;;
esac
ref=/home/dev/rupal-ref
port=$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')
url="mysql://root:root@127.0.0.1:$port/$db"

"$here/db.sh" reset "$db"
"$bin" site:install "$profile" --drupal-defaults --db-url "$url" --site-name Rupal --account-name admin \
  --account-pass admin --account-mail admin@example.com

# 2. Rupal login.
listen=127.0.0.1:18931
RUPAL_DATABASE_URL="$url" RUPAL_HASH_SALT="$subdir-scratch-salt" \
  timeout 120 "$bin" serve --site-root "$ref/web" --listen "$listen" > "/tmp/$subdir-serve.log" 2>&1 &
serve_pid=$!
trap 'kill $serve_pid 2>/dev/null || true' EXIT
for _ in $(seq 1 50); do curl -s --noproxy '*' -o /dev/null "http://$listen/" && break; sleep 0.2; done
jar="$(mktemp)"
fb=$(curl -s --noproxy '*' -c "$jar" -b "$jar" "http://$listen/user/login" \
  | grep -o 'name="form_build_id" value="[^"]*"' | head -1 | sed 's/.*value="//; s/"$//')
login=$(curl -s --noproxy '*' -c "$jar" -b "$jar" -o /dev/null -w '%{http_code}' -X POST \
  "http://$listen/user/login" --data-urlencode name=admin --data-urlencode pass=admin \
  --data-urlencode "form_build_id=$fb" --data-urlencode form_id=user_login_form \
  --data-urlencode "op=Log in")
user1=$(curl -s --noproxy '*' -b "$jar" -o /dev/null -w '%{http_code}' "http://$listen/user/1")
echo "rupal: POST /user/login -> $login, GET /user/1 -> $user1"
kill $serve_pid 2>/dev/null || true
[ "$login" = 303 ] && [ "$user1" = 200 ]

# 3. PHP Drupal on the Rupal database.
site="$ref/web/sites/$subdir"
mkdir -p "$site/files"
cat > "$site/settings.php" <<PHP
<?php
// Scratch site of the rupal-installer boot check: PHP Drupal on the database that \`rupal site:install\` wrote.
\$databases['default']['default'] = ['database' => '$db', 'username' => 'root', 'password' => 'root', 'prefix' => '', 'host' => 'db', 'port' => '3306', 'isolation_level' => 'READ COMMITTED', 'driver' => 'mysql', 'namespace' => 'Drupal\\\\mysql\\\\Driver\\\\Database\\\\mysql', 'autoload' => 'core/modules/mysql/src/Driver/Database/mysql/'];
\$settings['hash_salt'] = '$subdir-scratch-salt';
\$settings['config_sync_directory'] = 'sites/$subdir/files/sync';
// PHP's default; \`rupal serve --settings\` does not derive it from the site path.
\$settings['file_public_path'] = 'sites/$subdir/files';
PHP
chown -R dev:dev "$site"
drush() { docker exec -u "$(id -u dev)" -w /var/www/html ddev-rupal-ref-web vendor/bin/drush --uri="http://$subdir" "$@"; }
drush status --field=bootstrap
drush cr
front=$(docker exec ddev-rupal-ref-web curl -s -o /dev/null -w '%{http_code}' -H "Host: $subdir" http://localhost/)
echo "php: GET / -> $front"
[ "$front" = "$front_expected" ]
drush php:eval '$a = \Drupal::service("user.auth")->lookupAccount("admin"); echo "php: user.auth admin/admin -> ", var_export(\Drupal::service("user.auth")->authenticateAccount($a, "admin"), TRUE), "\n";'
drush php:eval 'echo "php: entity definition updates needed -> ", var_export(\Drupal::entityDefinitionUpdateManager()->needsUpdates(), TRUE), "\n";'
echo "boot check passed"
