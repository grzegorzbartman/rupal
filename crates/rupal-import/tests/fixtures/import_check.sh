#!/usr/bin/env bash
# Acceptance check of `rupal import:php-site` (docs/guides/import.md) on copies of the reference site's MySQL database.
# Never writes to the site's own database `db`: scratch names start with imp_.
#
#   import_check.sh copy                 db -> imp_orig (pristine) and imp_copy
#   import_check.sh import <rupal bin>   dry-run report, then the import on imp_copy
#   import_check.sh data                 no data loss: imp_orig vs imp_copy
#   import_check.sh php-boot <rupal bin> <mode>   PHP Drupal on imp_boot (site sites/imp-boot):
#                                        mode `as-is`: a copy of imp_copy; `keep-php-format`: imp_orig
#                                        imported with --keep-php-format
#   import_check.sh serve <rupal bin> <listen>   rupal serve on imp_copy (foreground)
#   import_check.sh drop                 drop imp_orig, imp_copy, imp_boot and sites/imp-boot
#
# Parity of the imported copy: start `serve`, then
#   RUPAL_URL=http://<listen> RUPAL_DB=imp_copy scripts/parity-html.sh
#   RUPAL_URL=http://<listen> RUPAL_DB=imp_copy scripts/parity-html-admin.sh
set -euo pipefail
out="${IMP_OUT:-/tmp/rupal-import-check}"
ref=/home/dev/rupal-ref
mkdir -p "$out"
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -N "$@" 2> /dev/null; }
clone() { # clone <from> <to>
  case "$2" in imp_*) ;; *) echo "refusing database $2: scratch names start with imp_" >&2; exit 1 ;; esac
  sql -e "DROP DATABASE IF EXISTS $2; CREATE DATABASE $2"
  docker exec ddev-rupal-ref-db sh -c "mysqldump -uroot -proot --single-transaction $1 2> /dev/null | mysql -uroot -proot $2 2> /dev/null"
}
port() { docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://'; }
salt() { grep -o "hash_salt'\] = '[^']*'" "$ref/web/sites/default/settings.ddev.php" | sed "s/.*= '//; s/'$//"; }
rupal() { # rupal <bin> <db> <args...>
  local bin="$1" db="$2"
  shift 2
  RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$(port)/$db" RUPAL_HASH_SALT="$(salt)" \
    "$bin" --settings "$ref/web/sites/default/settings.php" "$@"
}

case "${1:-}" in
  copy)
    clone db imp_orig
    clone imp_orig imp_copy
    echo "copied db -> imp_orig, imp_copy ($(sql -e "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = 'imp_copy'") tables)"
    ;;
  import)
    rupal "$2" imp_copy import:php-site --dry-run --report "$out/dry-run.json" || true
    rupal "$2" imp_copy import:php-site --dry-run --report "$out/dry-run.md" > /dev/null || true
    rupal "$2" imp_copy import:php-site --yes --report "$out/import.json"
    ;;
  data)
    # Every table the import keeps: CHECKSUM TABLE equal. key_value: every row
    # outside the converted collection byte-equal; state: the same names.
    python3 -I - "$out/dry-run.json" << 'PY'
import json, subprocess, sys
report = json.load(open(sys.argv[1]))
def sql(q):
    r = subprocess.run(["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-N", "-e", q],
                       capture_output=True, text=True, check=True)
    return r.stdout.strip()
kept = [t["name"] for t in report["tables"] if t["action"] == "keep" and t["name"] != "key_value"]
bad = []
for t in kept:
    a = sql(f"CHECKSUM TABLE imp_orig.`{t}`").split("\t")[-1]
    b = sql(f"CHECKSUM TABLE imp_copy.`{t}`").split("\t")[-1]
    if a != b:
        bad.append(t)
print(f"kept tables: {len(kept) - len(bad)}/{len(kept)} CHECKSUM TABLE equal" + (f"; differ: {bad}" if bad else ""))
conv = [c["collection"] for c in report["collections"] if c["table"] == "key_value" and c["action"] == "convert_to_json"]
notin = ",".join("'" + c + "'" for c in conv) or "''"
q = ("SELECT COUNT(*) FROM imp_orig.key_value o JOIN imp_copy.key_value c USING (collection, name) "
     f"WHERE o.collection NOT IN ({notin}) AND o.value = c.value")
same = int(sql(q))
total = int(sql(f"SELECT COUNT(*) FROM imp_orig.key_value WHERE collection NOT IN ({notin})"))
print(f"key_value outside {conv}: {same}/{total} rows byte-equal")
for c in conv:
    a = sql(f"SELECT GROUP_CONCAT(name ORDER BY name) FROM imp_orig.key_value WHERE collection = '{c}'")
    b = sql(f"SELECT GROUP_CONCAT(name ORDER BY name) FROM imp_copy.key_value WHERE collection = '{c}'")
    print(f"key_value/{c}: same names: {a == b}")
dropped = [(t["name"], t["affected"]) for t in report["tables"] if t["action"] != "keep" and t["affected"]]
print("emptied or deleted (runtime):", ", ".join(f"{n} {k}" for n, k in dropped))
sys.exit(1 if bad or same != total else 0)
PY
    ;;
  php-boot)
    mode="${3:-as-is}"
    if [ "$mode" = keep-php-format ]; then
      clone imp_orig imp_boot
      rupal "$2" imp_boot import:php-site --yes --keep-php-format | grep '^ \['
    else
      clone imp_copy imp_boot
    fi
    site="$ref/web/sites/imp-boot"
    mkdir -p "$site/files"
    cat > "$site/settings.php" << PHP
<?php
// Scratch site of the rupal-import boot check: PHP Drupal on a copy of
// the database after \`rupal import:php-site\`. Database imp_boot, own files directory.
\$databases['default']['default'] = ['database' => 'imp_boot', 'username' => 'root', 'password' => 'root', 'prefix' => '', 'host' => 'db', 'port' => '3306', 'isolation_level' => 'READ COMMITTED', 'driver' => 'mysql', 'namespace' => 'Drupal\\\\mysql\\\\Driver\\\\Database\\\\mysql', 'autoload' => 'core/modules/mysql/src/Driver/Database/mysql/'];
\$settings['hash_salt'] = '$(salt)';
\$settings['config_sync_directory'] = 'sites/imp-boot/files/sync';
\$settings['file_public_path'] = 'sites/imp-boot/files';
PHP
    chown -R dev:dev "$site"
    drush() { docker exec -u "$(id -u dev)" -w /var/www/html ddev-rupal-ref-web vendor/bin/drush --uri=http://imp-boot "$@"; }
    drush status --fields=bootstrap 2>&1 | tail -3
    drush cr 2>&1 | tail -1 || true
    for p in / /node/1 /user/login; do
      docker exec ddev-rupal-ref-web curl -s -o /dev/null -w "php on imp_boot ($mode): GET $p -> %{http_code}\n" -H 'Host: imp-boot' "http://localhost$p"
    done
    ;;
  serve)
    exec env RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$(port)/imp_copy" RUPAL_HASH_SALT="$(salt)" \
      "$2" --settings "$ref/web/sites/default/settings.php" serve --site-root "$ref/web" --listen "$3"
    ;;
  drop)
    sql -e "DROP DATABASE IF EXISTS imp_orig; DROP DATABASE IF EXISTS imp_copy; DROP DATABASE IF EXISTS imp_boot"
    rm -rf "$ref/web/sites/imp-boot"
    echo "dropped imp_orig, imp_copy, imp_boot"
    ;;
  *)
    sed -n '2,20p' "$0"
    exit 1
    ;;
esac
