#!/usr/bin/env bash
# The page check on the views plugins
# scratch site (scratch.sh up first; never the shared `db`):
#
#   pages.sh setup <rupal>      save the views of pages_views.php on the PHP
#                               site, copy its database to <db>_rupal, put
#                               the copy on Rupal's themes
#   pages.sh serve <rupal> <port>   serve the copy (default build)
#   pages.sh compare <port>     the row values of PHP's and Rupal's pages
#                               (pages_compare.py)
#   pages.sh down               drop the copy
#
# VP_SITE (default vp-scratch) names the scratch site.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
S="${VP_SITE:-vp-scratch}"
DB="${S//-/_}"
COPY="${DB}_rupal"
ref=/home/dev/rupal-ref
port="$(docker port ddev-rupal-ref-db 3306/tcp | head -1 | sed 's/.*://')"
url="mysql://root:root@127.0.0.1:$port/$COPY"
settings="$ref/web/sites/$S/settings.php"
case "${1:?setup|serve|compare|down}" in
  setup)
    rupal="${2:?rupal binary}"
    docker cp "$here/pages_views.php" ddev-rupal-ref-web:/tmp/pages_views.php
    docker cp "$here/views.view.rupal_v11.yml" ddev-rupal-ref-web:/tmp/views.view.rupal_v11.yml
    docker cp "$here/views.view.rupal_v11_users.yml" ddev-rupal-ref-web:/tmp/views.view.rupal_v11_users.yml
    docker exec -u "$(id -u dev)" -w /var/www/html ddev-rupal-ref-web \
      vendor/bin/drush --uri="http://$S" php:script /tmp/pages_views.php
    docker exec ddev-rupal-ref-db mysql -uroot -proot -e "DROP DATABASE IF EXISTS $COPY; CREATE DATABASE $COPY"
    docker exec ddev-rupal-ref-db sh -c "mysqldump -uroot -proot $DB | mysql -uroot -proot $COPY"
    RUPAL_DATABASE_URL="$url" "$rupal" --settings "$settings" theme:enable rupal_front --default
    RUPAL_DATABASE_URL="$url" "$rupal" --settings "$settings" theme:enable rupal_admin --admin
    ;;
  serve)
    rupal="${2:?rupal binary}"
    RUPAL_DATABASE_URL="$url" exec "$rupal" --settings "$settings" serve --listen "127.0.0.1:${3:?port}"
    ;;
  compare)
    web="$(docker port ddev-rupal-ref-web 80/tcp | head -1 | sed 's/.*://')"
    python3 "$here/pages_compare.py" "http://127.0.0.1:$web" "$S" "http://127.0.0.1:${2:?port}"
    ;;
  down)
    docker exec ddev-rupal-ref-db mysql -uroot -proot -e "DROP DATABASE IF EXISTS $COPY"
    ;;
esac
