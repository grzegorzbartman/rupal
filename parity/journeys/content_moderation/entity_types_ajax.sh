#!/bin/bash
# The AJAX Save/Cancel of the workflow entity types form on one side.
# usage: entity_types_ajax.sh <php|rust> <base url>   (HOST=<scratch site>, OUT=<dir>)
# Setup: a scratch site with content_moderation and the node types article, blog,
# page; copy entity_types_reset.php to ~/rupal-ref (remove it at the end). Run php, then
# rust (on the same database), then compare <side>_{save,cancel,save2}.json
# (update_build_id masked) and <side>_cfg_*.yml.
set -e
D=${OUT:-/tmp/entity-types-ajax}; mkdir -p $D; HERE=$(cd "$(dirname "$0")" && pwd)
side=$1 base=$2
test -d /home/dev/rupal-ref/web/sites/${HOST:-bwf-scratch}
drush() { su - dev -c "cd ~/rupal-ref && ddev $*"; }
clear() { drush "drush --uri=http://${HOST:-bwf-scratch} sql:query \"TRUNCATE cache_page; TRUNCATE cache_dynamic_page_cache; TRUNCATE cache_render\""; }
drush "exec -s web 'cd /var/www/html && vendor/bin/drush --uri=http://${HOST:-bwf-scratch} php:script entity_types_reset.php'"
clear
SITE_DIR=/home/dev/rupal-ref/web/sites/${HOST:-bwf-scratch} python3 -I $HERE/entity_types_ajax.py "$base" ${HOST:-bwf-scratch} $D/${side}_save.json article,page Save node
drush "drush --uri=http://${HOST:-bwf-scratch} cget workflows.workflow.editorial" | grep -v uuid > $D/${side}_cfg_save.yml
clear
SITE_DIR=/home/dev/rupal-ref/web/sites/${HOST:-bwf-scratch} python3 -I $HERE/entity_types_ajax.py "$base" ${HOST:-bwf-scratch} $D/${side}_cancel.json blog Cancel node
drush "drush --uri=http://${HOST:-bwf-scratch} cget workflows.workflow.editorial" | grep -v uuid > $D/${side}_cfg_cancel.yml
clear
SITE_DIR=/home/dev/rupal-ref/web/sites/${HOST:-bwf-scratch} python3 -I $HERE/entity_types_ajax.py "$base" ${HOST:-bwf-scratch} $D/${side}_save2.json page,blog Save node
drush "drush --uri=http://${HOST:-bwf-scratch} cget workflows.workflow.editorial" | grep -v uuid > $D/${side}_cfg_save2.yml
echo done $side
