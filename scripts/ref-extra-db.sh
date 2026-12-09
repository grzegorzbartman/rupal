#!/usr/bin/env bash
# Make an extra PHP reference site with another database. Run as root after scripts/env-up.sh.
# Usage: scripts/ref-extra-db.sh <postgres:18|mariadb:10.11|mysql:8.0> [profile=standard]
# The site name is rupal-ref-<type>, for example http://rupal-ref-postgres.ddev.site
# Install uses reference/install.php. Drush works too: su - dev -c "cd ~/rupal-ref-<type> && ddev drush status"
set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
DB="${1:?database type:version}"
PROFILE="${2:-standard}"
TYPE="${DB%%:*}"
NAME="rupal-ref-$TYPE"
SRC=/home/dev/rupal-ref
DST="/home/dev/$NAME"

if [ ! -f "$DST/web/core/lib/Drupal.php" ]; then
  mkdir -p "$DST"
  # Copy the code base only. Each site has its own settings.php and files.
  # No rsync in the container: use tar with excludes.
  tar -C "$SRC" --exclude='./web/sites/default/files' --exclude='./web/sites/default/settings.php' \
    --exclude='./.ddev' -cf - . | tar -C "$DST" -xf -
fi
mkdir -p "$DST/.ddev"
sed -e "s/^name: .*/name: $NAME/" "$REPO/reference/ddev-config.yaml" > "$DST/.ddev/config.yaml"
python3 - "$DST/.ddev/config.yaml" "$TYPE" "${DB#*:}" <<'PY'
import sys, re
p, t, v = sys.argv[1:]
s = open(p).read()
s = re.sub(r"database:\n    type: .*\n    version: .*\n", f"database:\n    type: {t}\n    version: \"{v}\"\n", s)
open(p, "w").write(s)
PY
cp "$REPO/reference/ddev-extra/docker-compose.rupal.yaml" "$DST/.ddev/"
# drush.yml holds a MySQL-only client option.
case "$TYPE" in
  mysql|mariadb) mkdir -p "$DST/drush" && cp "$REPO/reference/drush.yml" "$DST/drush/drush.yml" ;;
  *) rm -f "$DST/drush/drush.yml" ;;
esac
grep -q "$NAME.ddev.site" /etc/hosts || echo "127.0.0.1 $NAME.ddev.site" >> /etc/hosts
chown -R dev:dev "$DST"
su - dev -c "cd $DST && RUPAL_REPO=$REPO ddev start -y" | tail -1
# Fresh install.
su - dev -c "cd $DST && chmod u+w web/sites/default 2>/dev/null; rm -f web/sites/default/settings.php"
su - dev -c "cd $DST && ddev exec php /mnt/rupal/reference/install.php $PROFILE $TYPE"
echo "GET /user/login -> $(curl -s --noproxy '*' -o /dev/null -w '%{http_code}' "http://$NAME.ddev.site/user/login")"
