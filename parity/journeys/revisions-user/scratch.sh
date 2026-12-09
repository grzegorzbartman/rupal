#!/usr/bin/env bash
# The scratch site of the revision and user cancel journeys: `standard` in its own database with
# rupal_parity (fixed clock), automated_cron and update uninstalled (no cron
# rows between steps), the comment_base recipe, the content of setup.php and a
# dump of the baseline that `restore` loads before each side of the journey.
#
#   scratch.sh up        create it (drops an existing one), write the baseline
#   scratch.sh restore   load the baseline dump
#   scratch.sh down      drop the database, the site folder and the dump
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
S="${RU_SITE:-ru-scratch}"
DB="${S//-/_}"
ref=/home/dev/rupal-ref
dump="${RU_DUMP:-/tmp/$DB-baseline.sql}"
drush() { su - dev -c "cd $ref && ddev drush --uri=http://$S $*"; }
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -e "$1" 2>/dev/null; }
case "${1:?up|restore|down}" in
  up)
    sql "DROP DATABASE IF EXISTS $DB"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S"
    su - dev -c "cd $ref && ddev drush site:install standard -y --sites-subdir=$S \
      --db-url=mysql://root:root@db/$DB --db-su=root --db-su-pw=root \
      --account-name=admin --account-pass=admin --account-mail=admin@example.com \
      --site-name=Rupal --site-mail=admin@example.com" > /dev/null 2>&1
    drush pm:install rupal_parity -y
    drush pm:uninstall automated_cron update -y
    # Comments on articles (the comment module's cancel hooks).
    drush recipe core/recipes/comment_base
    # The fixed clock of rupal_parity (revision dates, cancel link times).
    chmod u+w "$ref/web/sites/$S" "$ref/web/sites/$S/settings.php"
    echo "\$settings['rupal_parity_clock'] = 1767225600;" >> "$ref/web/sites/$S/settings.php"
    mkdir -p "$ref/rupal-spikes/revisions-user"
    cp "$here/setup.php" "$ref/rupal-spikes/revisions-user/setup.php"
    chown -R dev:dev "$ref/rupal-spikes/revisions-user"
    drush php:script rupal-spikes/revisions-user/setup.php
    chmod u+w "$ref/web/sites/$S" "$ref/web/sites/$S/settings.php"
    echo "\$settings['file_public_path'] = 'sites/$S/files';" >> "$ref/web/sites/$S/settings.php"
    drush cr
    docker exec ddev-rupal-ref-db mysqldump -uroot -proot --single-transaction "$DB" > "$dump" 2>/dev/null
    ;;
  restore)
    sql "DROP DATABASE IF EXISTS $DB; CREATE DATABASE $DB"
    docker exec -i ddev-rupal-ref-db mysql -uroot -proot "$DB" < "$dump" 2>/dev/null
    ;;
  down)
    sql "DROP DATABASE IF EXISTS $DB"
    chmod -R u+w "$ref/web/sites/$S" 2>/dev/null || true
    rm -rf "$ref/web/sites/$S" "$ref/rupal-spikes/revisions-user" "$dump"
    ;;
esac
