#!/usr/bin/env bash
# Reinstall the PHP reference site. Run as root after scripts/env-up.sh.
# WARNING: this wipes the site database and files.
# Usage: scripts/ref-install.sh [profile=standard] [mysql|sqlite]
# Env: RUPAL_REF_DIR (default /home/dev/rupal-ref) selects the DDEV project,
#      RUPAL_ADMIN_PASS (default admin).
# Uses `drush site:install`. Falls back to reference/install.php
# when Drush is not installed in the project.
set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
PROFILE="${1:-standard}"
DRIVER="${2:-mysql}"
REF="${RUPAL_REF_DIR:-/home/dev/rupal-ref}"
PASS="${RUPAL_ADMIN_PASS:-admin}"
NAME="$(sed -n 's/^name: *//p' "$REF/.ddev/config.yaml")"
run() { su - dev -c "cd $REF && $*"; }

case "$DRIVER" in
  mysql) DB_URL='mysql://db:db@db:3306/db' ;;
  sqlite) DB_URL='sqlite://sites/default/files/.ht.sqlite' ;;
  *) echo "Unknown driver: $DRIVER (use mysql or sqlite)" >&2; exit 1 ;;
esac

# Remove the old site: settings.php, files, database. Without settings.php the
# installer starts from default.settings.php and writes $databases for DB_URL
# (the DDEV-generated settings.php would force MySQL through settings.ddev.php).
run "chmod u+w web/sites/default web/sites/default/settings.php 2>/dev/null || true"
run "rm -f web/sites/default/settings.php"
run "rm -rf web/sites/default/files/* web/sites/default/files/.ht.sqlite* web/sites/default/files/.sqlite*"
run "ddev mysql -uroot -proot -e 'DROP DATABASE IF EXISTS db; CREATE DATABASE db; GRANT ALL ON db.* TO \"db\"@\"%\";'"

# reference/drush.yml makes Drush's MariaDB client skip the TLS check of the MySQL
# server. The sqlite3 client rejects that option, so use the file only for MySQL.
if [ "$DRIVER" = mysql ]; then
  install -o dev -g dev -D -m 0644 "$REPO/reference/drush.yml" "$REF/drush/drush.yml"
else
  rm -f "$REF/drush/drush.yml"
fi

if run "ddev drush --version" >/dev/null 2>&1; then
  run "ddev drush site:install $PROFILE --db-url=$DB_URL --site-name=RupalRef \
    --site-mail=drupal@example.com --account-name=admin --account-mail=admin@example.com \
    --account-pass=$PASS -y \
    install_configure_form.enable_update_status_module=NULL \
    install_configure_form.enable_update_status_emails=NULL"
else
  echo "Drush is not installed in $REF; using reference/install.php" >&2
  run "ddev exec env RUPAL_ADMIN_PASS=$PASS php /mnt/rupal/reference/install.php $PROFILE $DRIVER"
fi
code=$(curl -s --noproxy '*' -o /dev/null -w '%{http_code}' "http://$NAME.ddev.site/user/login")
echo "GET http://$NAME.ddev.site/user/login -> $code"
