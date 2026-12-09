#!/usr/bin/env bash
# Round 2 acceptance of `rupal import:php-site` (docs/guides/import.md):
# scratch sites on the DDEV reference projects, never the shared database `db`.
#
#   import_sites.sh install <std|pg|sqlite|minimal|umami>
#                                                    drush site:install (+ import_setup.php content,
#                                                    file_public_path/file_private_path)
#   import_sites.sh copy <kind>                      database -> imp2_<kind>_orig and imp2_<kind>_copy
#   import_sites.sh import <kind> [args]             rupal import:php-site on the copy (dry-run report
#                                                    $OUT/<kind>-dry.json, then --yes --copy-files $OUT/<kind>-root)
#   import_sites.sh data <kind>                      no data loss: kept tables and key_value rows, orig vs copy
#   import_sites.sh verify <kind>                    zero data loss (phase 10 exit): `rupal import:verify`, every
#                                                    row of every table of the original classified equal /
#                                                    converted (lossless, checked per row) / emptied (rule) /
#                                                    lost, every file by SHA-256 and every file_managed URI
#                                                    ($OUT/<kind>-verify.{json,md}); exit 1 on a loss
#   import_sites.sh defleaves <kind>                 the installed definitions without Rupal's reader
#                                                    (definition_leaves.py, MySQL kinds): every scalar of
#                                                    each PHP row is in its JSON row
#   import_sites.sh cex <kind>                       config export: drush config:export of the PHP site vs
#                                                    rupal config:export of the imported copy; only the
#                                                    theme step's files may differ
#   import_sites.sh parity <kind> <scenarios> <port> PHP (Host: imp2-<kind>) vs rupal serve on the copy
#   import_sites.sh phpboot <kind> <path...>         PHP Drupal on a copy of the imported database
#                                                    (KEEP_PHP_FORMAT=1: imported with --keep-php-format)
#                                                    (site imp2-<kind>-boot, MySQL kinds): status codes
#                                                    of the paths before and after `drush cr`, and of
#                                                    the original PHP site
#   import_sites.sh standalone <kind> <port> <list> the imported copy served by Rupal's
#                                                    themes inside scripts/without-drupal.sh (site files only,
#                                                    no PHP code), crawled by standalone_crawl.js with the
#                                                    paths of <list> (standalone-<kind>.txt; AXE_CORE=<axe.min.js>)
#   import_sites.sh drop                             drop every imp2 database, site and output
#
# Kinds: std (standard, MySQL), pg (standard, rupal-ref-postgres, PostgreSQL), sqlite (standard,
# SQLite), minimal (minimal, MySQL), umami (demo_umami, MySQL; multilingual: en, es).
# Binaries: $CARGO_TARGET_DIR/debug/{rupal,rupal-parity}.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
target="${CARGO_TARGET_DIR:-$here/../../../../target}"
bin="$target/debug/rupal"
out="${OUT:-/tmp/rupal-import-sites}"
mkdir -p "$out"
kind="${2:-}"
case "$kind" in
  pg) project=/home/dev/rupal-ref-postgres web=ddev-rupal-ref-postgres-web db=pgsql ;;
  sqlite) project=/home/dev/rupal-ref web=ddev-rupal-ref-web db=sqlite ;;
  *) project=/home/dev/rupal-ref web=ddev-rupal-ref-web db=mysql ;;
esac
# IMP_PREFIX=<name>: another site and database name (agents that share the reference project).
prefix="${IMP_PREFIX:-imp2}"
site="$prefix-$kind"
name="${prefix//-/_}_$kind"
sqlite_file="$project/web/$site/files/.ht.sqlite" # drush drops "sites/"
my() { docker exec ddev-rupal-ref-db mysql -uroot -proot -N "$@" 2> /dev/null; }
pg() { local d="$1"; shift; docker exec ddev-rupal-ref-postgres-db psql -U db -d "$d" "$@"; }
drush() { docker exec -u "$(id -u dev)" -w /var/www/html "$web" vendor/bin/drush --uri="http://$site" "$@"; }
url_of() { # url_of <database>
  case "$db" in
    mysql) echo "mysql://root:root@127.0.0.1:$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')/$1" ;;
    pgsql) echo "pgsql://db:db@127.0.0.1:$(docker port ddev-rupal-ref-postgres-db 5432 | head -1 | sed 's/.*://')/$1" ;;
    sqlite) echo "sqlite://$out/$1.sqlite" ;;
  esac
}
rupal() { # rupal <database> <args...>
  local d="$1"
  shift
  RUPAL_DATABASE_URL="$(url_of "$d")" "$bin" --settings "$project/web/sites/$site/settings.php" "$@"
}
empty_caches() { # empty_caches <database or sqlite file>: cache bins, never cachetags
  case "$db" in
    mysql)
      for t in $(my "$1" -e "SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name LIKE 'cache%' AND table_name <> 'cachetags'"); do
        my "$1" -e "DELETE FROM $t"
      done ;;
    pgsql)
      for t in $(pg "$1" -Atc "SELECT tablename FROM pg_tables WHERE schemaname = 'public' AND tablename LIKE 'cache%' AND tablename <> 'cachetags'"); do
        pg "$1" -qc "DELETE FROM $t"
      done ;;
    sqlite)
      python3 -I -c "
import sqlite3, sys
c = sqlite3.connect(sys.argv[1])
for (t,) in c.execute(\"SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE 'cache%' AND name <> 'cachetags'\").fetchall():
    c.execute(f'DELETE FROM \"{t}\"')
c.commit()" "$1" ;;
  esac
}

case "${1:-}" in
  install)
    profile=standard
    [ "$kind" = umami ] && profile=demo_umami
    [ "$kind" = minimal ] && profile=minimal
    case "$db" in
      mysql) dburl="mysql://root:root@db/$name" ;;
      pgsql) dburl="pgsql://db:db@db/$name" ;;
      sqlite) dburl="sqlite://sites/$site/files/.ht.sqlite" ;;
    esac
    docker exec -u "$(id -u dev)" -w /var/www/html "$web" vendor/bin/drush -y site:install "$profile" \
      --sites-subdir="$site" --db-url="$dburl" --db-su=root --db-su-pw=root \
      --account-name=admin --account-pass=admin --site-name="$site" 2>&1 | tail -1
    dir="$project/web/sites/$site"
    chmod u+w "$dir/settings.php"
    echo "\$settings['file_public_path'] = 'sites/$site/files';" >> "$dir/settings.php"
    case "$kind" in
      umami) ;;
      minimal) cp "$here/import_setup_minimal.php" "$dir/" ;;
      *)
        echo "\$settings['file_private_path'] = 'sites/$site/private';" >> "$dir/settings.php"
        mkdir -p "$dir/private"
        cp "$here/import_setup.php" "$here/import_setup_private.php" "$here/import_setup_front.php" "$dir/" ;;
    esac
    chown -R dev:dev "$dir"
    drush cr > /dev/null 2>&1
    case "$kind" in
      umami)
        # A login with a password that PHP hashed (the demo's users have random ones).
        drush user:create editor --mail=editor@example.com --password=editor > /dev/null 2>&1
        drush user:role:add editor editor > /dev/null 2>&1 ;;
      minimal) drush php:script "web/sites/$site/import_setup_minimal.php" ;;
      *)
        drush php:script "web/sites/$site/import_setup.php"
        drush php:script "web/sites/$site/import_setup_private.php"
        # comments, menu links, a placed content block, a custom logo, front /node.
        drush php:script "web/sites/$site/import_setup_front.php" ;;
    esac
    ;;
  copy)
    case "$db" in
      mysql)
        for d in "${name}_orig" "${name}_copy"; do
          my -e "DROP DATABASE IF EXISTS $d; CREATE DATABASE $d"
          docker exec ddev-rupal-ref-db sh -c "mysqldump -uroot -proot --single-transaction $name 2> /dev/null | mysql -uroot -proot $d 2> /dev/null"
        done ;;
      pgsql)
        for d in "${name}_orig" "${name}_copy"; do
          pg postgres -qc "DROP DATABASE IF EXISTS $d" -c "CREATE DATABASE $d"
          docker exec ddev-rupal-ref-postgres-db sh -c "pg_dump -U db $name | psql -q -U db $d > /dev/null"
          pg postgres -qc "ALTER DATABASE $d SET bytea_output = 'escape'"
        done ;;
      sqlite)
        # The PHP site runs SQLite in WAL mode: an online backup, not cp.
        python3 -I -c "
import sqlite3, sys
src = sqlite3.connect(sys.argv[1])
for n in ('orig', 'copy'):
    dst = sqlite3.connect(f'{sys.argv[2]}/{sys.argv[3]}_{n}.sqlite')
    src.backup(dst)
    dst.close()" "$sqlite_file" "$out" "$name" ;;
    esac
    echo "copied $name -> ${name}_orig, ${name}_copy"
    ;;
  import)
    shift 2
    rupal "${name}_copy" import:php-site --site-root "$project/web" --dry-run --report "$out/$kind-dry.json" "$@"
    rupal "${name}_copy" import:php-site --site-root "$project/web" --dry-run --report "$out/$kind-dry.md" "$@" > /dev/null
    rupal "${name}_copy" import:php-site --site-root "$project/web" --yes --report "$out/$kind-import.json" \
      --copy-files "$out/$kind-root" "$@"
    # The Drupal root for `rupal serve`: the copied files and the code of the PHP site, with
    # the root files (`index.php`: without it `/` is a directory without an index file, and
    # the web server rules answer a plain 403).
    for e in "$project"/web/* "$project"/web/.htaccess; do
      case "$(basename "$e")" in sites | imp2-* | "$prefix"-*) continue ;; esac
      ln -sfn "$e" "$out/$kind-root/$(basename "$e")"
    done
    ;;
  data)
    python3 -I - "$db" "$out/$kind-dry.json" "${name}_orig" "${name}_copy" "$out" << 'PY'
import hashlib, json, sqlite3, subprocess, sys
db, report, orig, copy, out = sys.argv[1], json.load(open(sys.argv[2])), sys.argv[3], sys.argv[4], sys.argv[5]
def mysql(q):
    return subprocess.run(["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-N", "-e", q],
                          capture_output=True, text=True, check=True).stdout.strip()
def pgsql(d, q):
    return subprocess.run(["docker", "exec", "ddev-rupal-ref-postgres-db", "psql", "-U", "db", "-d", d, "-Atc", q],
                          capture_output=True, text=True, check=True).stdout.strip()
def digest(d, t):
    if db == "mysql":
        return mysql(f"SELECT COUNT(*) FROM {d}.`{t}`") + ":" + mysql(f"CHECKSUM TABLE {d}.`{t}`").split("\t")[-1]
    if db == "pgsql":
        return pgsql(d, f"SELECT count(*) || ':' || coalesce(md5(string_agg(x::text, '|' ORDER BY x::text)), '') FROM \"{t}\" x")
    rows = sorted(repr(r) for r in sqlite3.connect(f"{out}/{d}.sqlite").execute(f'SELECT * FROM "{t}"'))
    return f"{len(rows)}:" + hashlib.sha256("|".join(rows).encode()).hexdigest()
# `config` is checked row by row below: the theme step changes three rows and adds blocks.
kept = [t["name"] for t in report["tables"] if t["action"] == "keep" and t["name"] not in ("key_value", "key_value_expire", "queue", "config")]
bad, rows = [], 0
for t in kept:
    a, b = digest(orig, t), digest(copy, t)
    rows += int(a.split(":")[0])
    if a != b:
        bad.append(t)
print(f"kept tables: {len(kept) - len(bad)}/{len(kept)} equal ({rows} rows)" + (f"; differ: {bad}" if bad else ""))
conv = [c["collection"] for c in report["collections"] if c["table"] == "key_value" and c["action"] != "keep"]
def kv(d, where):
    if db == "mysql":
        return mysql(f"SELECT COUNT(*), MD5(GROUP_CONCAT(CONCAT(collection, '/', name, '=', HEX(value)) ORDER BY collection, name SEPARATOR '|')) FROM {d}.key_value WHERE {where}")
    if db == "pgsql":
        return pgsql(d, f"SELECT count(*) || ' ' || coalesce(md5(string_agg(collection || '/' || name || '=' || encode(value, 'hex'), '|' ORDER BY collection, name)), '') FROM key_value WHERE {where}")
    r = sqlite3.connect(f"{out}/{d}.sqlite").execute(f"SELECT collection, name, value FROM key_value WHERE {where} ORDER BY collection, name").fetchall()
    return f"{len(r)} " + hashlib.sha256(repr(r).encode()).hexdigest()
notin = "collection NOT IN (" + (",".join(f"'{c}'" for c in conv) or "''") + ")"
if db == "mysql":
    mysql("SET SESSION group_concat_max_len = 1073741824")
a, b = kv(orig, notin), kv(copy, notin)
print(f"key_value outside {conv}: {a.split()[0]} rows, equal: {a == b}")
for c in conv:
    names = lambda d: kv(d, f"collection = '{c}'").split()[0]
    print(f"key_value/{c}: {names(orig)} rows before, {names(copy)} after")
# The state keys Rupal writes in PHP format stay byte-equal (rules::PHP_FORMAT_STATE_KEYS).
boot = "collection = 'state' AND name IN ('install_time', 'install_task', 'system.cron_key', 'asset.css_js_query_string', 'system.profile.files', 'system.maintenance_mode', 'node.node_access_needs_rebuild', 'system.cron_last', 'update.last_check', 'update.last_email_notification')"
ba, bb = kv(orig, boot), kv(copy, boot)
print(f"state keys kept in PHP format: {ba.split()[0]} rows, byte-equal: {ba == bb}")
# Queue items: the same items (name, item_id, expire, created); data converted where lossless.
def queue(d):
    cols = "name, item_id, expire, created"
    if db == "mysql":
        return mysql(f"SELECT COUNT(*), MD5(GROUP_CONCAT(CONCAT_WS('/', {cols}) ORDER BY item_id SEPARATOR '|')), SUM(LEFT(data, 1) IN ('{{', '[')) FROM {d}.queue")
    if db == "pgsql":
        return pgsql(d, f"SELECT count(*) || ' ' || coalesce(md5(string_agg(concat_ws('/', {cols}), '|' ORDER BY item_id)), '') || ' ' || count(*) FILTER (WHERE substr(encode(data, 'escape'), 1, 1) IN ('{{', '[')) FROM queue")
    r = sqlite3.connect(f"{out}/{d}.sqlite").execute(f"SELECT {cols}, data FROM queue ORDER BY item_id").fetchall()
    json_rows = sum(1 for x in r if (x[4].encode() if isinstance(x[4], str) else bytes(x[4] or b""))[:1] in (b"{", b"["))
    return f"{len(r)} " + hashlib.sha256(repr([x[:4] for x in r]).encode()).hexdigest() + f" {json_rows}"
has_queue = any(t["name"] == "queue" for t in report["tables"])
qa, qb = (queue(orig).split(), queue(copy).split()) if has_queue else (["0"], ["0"])
print(f"queue: {qa[0]} items, same items: {qa[:2] == qb[:2]}, JSON data before {qa[2] if len(qa) > 2 else 0}, after {qb[2] if len(qb) > 2 else 0}")
# Config: every row byte-equal except the three the theme step replaces; the added rows are
# Rupal theme blocks; the replaced values are in state `rupal_import.php_themes`; core.extension keeps
# every PHP module and theme.
import re
def config_rows(d):
    if db == "mysql":
        rows = [r.split("|") for r in mysql(f"SELECT CONCAT(collection, '|', name, '|', MD5(data)) FROM {d}.config").splitlines()]
        return {(r[0], r[1]): r[2] for r in rows}
    if db == "pgsql":
        rows = [r.split("|") for r in pgsql(d, "SELECT collection || '|' || name || '|' || md5(data) FROM config").splitlines()]
        return {(r[0], r[1]): r[2] for r in rows}
    rows = sqlite3.connect(f"{out}/{d}.sqlite").execute("SELECT collection, name, data FROM config").fetchall()
    return {(c, n): hashlib.md5(x if isinstance(x, bytes) else str(x).encode()).hexdigest() for c, n, x in rows}
def one(d, sql_mysql, sql_sqlite, args):
    if db == "mysql":
        return mysql(sql_mysql.format(d=d))
    if db == "pgsql":
        # PostgreSQL's bytea as UTF-8 text (convert_from), the statement with literal values.
        q = sql_sqlite.replace("SELECT data", "SELECT convert_from(data, 'UTF8')").replace("SELECT value", "SELECT convert_from(value, 'UTF8')")
        return pgsql(d, q.replace("?", "'" + args[0].replace("'", "''") + "'"))
    r = sqlite3.connect(f"{out}/{d}.sqlite").execute(sql_sqlite, args).fetchone()
    return (r[0].decode() if isinstance(r[0], bytes) else r[0]) if r else ""
def config_data(d, name):
    return one(d, "SELECT data FROM {d}.config WHERE collection = '' AND name = '" + name + "'",
               "SELECT data FROM config WHERE collection = '' AND name = ?", (name,))
def state(d, name):
    return one(d, "SELECT value FROM {d}.key_value WHERE collection = 'state' AND name = '" + name + "'",
               "SELECT value FROM key_value WHERE collection = 'state' AND name = ?", (name,))
def php_str(data, key):
    m = re.search(r's:%d:"%s";s:\d+:"([^"]*)";' % (len(key), re.escape(key)), data)
    return m.group(1) if m else None
replaced_names = {("", "core.extension"), ("", "system.theme"), ("", "system.theme.global")}
ca, cb = config_rows(orig), config_rows(copy)
others = [k for k in ca if k not in replaced_names]
differ = [k for k in others if ca[k] != cb.get(k)]
added = sorted(k for k in cb if k not in ca)
cbad = differ + [k for k in added if not (k[0] == "" and k[1].startswith("block.block.rupal_"))]
replaced = sorted(k[1] for k in replaced_names if k in ca and ca[k] != cb.get(k))
originals = json.loads(state(copy, "rupal_import.php_themes") or "{}")
if "system.theme" in replaced:
    t = originals.get("system.theme", {})
    theme_orig = config_data(orig, "system.theme")
    if (t.get("default"), t.get("admin")) != (php_str(theme_orig, "default"), php_str(theme_orig, "admin")):
        cbad.append(("state", "rupal_import.php_themes: system.theme"))
if "system.theme.global" in replaced and "system.theme.global" not in originals:
    cbad.append(("state", "rupal_import.php_themes: system.theme.global"))
entry = r's:\d+:"[a-z0-9_]+";i:-?\d+;'
ext_a, ext_b = config_data(orig, "core.extension"), config_data(copy, "core.extension")
entries = re.findall(entry, ext_a)
lost = [e for e in entries if e not in ext_b]
cbad += [("core.extension", e) for e in lost]
print(f"config: {len(others) - len(differ)}/{len(others)} rows byte-equal; replaced by the theme step: "
      f"{', '.join(replaced) or '-'} (originals in state rupal_import.php_themes: {', '.join(originals) or '-'}); "
      f"core.extension entries kept: {len(entries) - len(lost)}/{len(entries)}; added: {len(added)} rows "
      f"(block.block.rupal_*: {sum(1 for k in added if k[1].startswith('block.block.rupal_'))})"
      + (f"; differ: {cbad}" if cbad else ""))
sys.exit(1 if bad or cbad or a != b or ba != bb or qa[:2] != qb[:2] else 0)
PY
    ;;
  verify)
    # Run right after `import`: the copy must be as the import left it.
    rupal "${name}_copy" import:verify --original "$(url_of "${name}_orig")" --site-root "$project/web" \
      --files "$out/$kind-root" --report "$out/$kind-verify.json"
    rc=$?
    rupal "${name}_copy" import:verify --original "$(url_of "${name}_orig")" --site-root "$project/web" \
      --files "$out/$kind-root" --report "$out/$kind-verify.md" > /dev/null
    exit $rc
    ;;
  defleaves)
    [ "$db" = mysql ] || { echo "defleaves: MySQL kinds only"; exit 1; }
    python3 -I "$here/definition_leaves.py" "${name}_orig" "${name}_copy"
    ;;
  cex)
    rm -rf "$out/$kind-cex-php" "$out/$kind-cex-rupal"
    docker exec -u "$(id -u dev)" "$web" rm -rf "/tmp/$site-cex"
    drush config:export -y --destination="/tmp/$site-cex" > /dev/null 2>&1
    docker cp "$web:/tmp/$site-cex" "$out/$kind-cex-php" > /dev/null
    docker exec -u "$(id -u dev)" "$web" rm -rf "/tmp/$site-cex"
    rupal "${name}_copy" config:export --destination "$out/$kind-cex-rupal" | tail -1
    python3 -I - "$out/$kind-cex-php" "$out/$kind-cex-rupal" << 'PY'
import filecmp, os, sys
php, rupal = sys.argv[1], sys.argv[2]
def files(root):
    return {os.path.relpath(os.path.join(d, f), root) for d, _, fs in os.walk(root) for f in fs}
a, b = files(php), files(rupal)
# The theme step changes these and adds Rupal's blocks.
theme_step = {"core.extension.yml", "system.theme.yml", "system.theme.global.yml"}
equal = [f for f in sorted(a & b) if filecmp.cmp(os.path.join(php, f), os.path.join(rupal, f), shallow=False)]
differ = sorted((a & b) - set(equal))
only_php = sorted(a - b)
only_rupal = sorted(b - a)
bad = [f for f in differ if f not in theme_step] + only_php + [f for f in only_rupal if not f.startswith("block.block.rupal_")]
print(f"config export: PHP {len(a)} files, Rupal {len(b)}; {len(equal)}/{len(a)} byte-equal; "
      f"differ by the theme step: {', '.join(f for f in differ if f in theme_step) or '-'}; "
      f"added block.block.rupal_*: {sum(1 for f in only_rupal if f.startswith('block.block.rupal_'))}"
      + (f"; UNEXPECTED: {bad}" if bad else ""))
sys.exit(1 if bad else 0)
PY
    ;;
  parity)
    scen="$3" port="$4"
    webport=$(docker port "$web" 80/tcp | head -1 | sed 's/.*://')
    php_db="$name" rupal_db="${name}_copy"
    [ "$db" = sqlite ] && php_db="$sqlite_file" rupal_db="$out/${name}_copy.sqlite"
    rm -rf "$out/$kind-parity"
    mkdir -p "$out/$kind-parity"
    export RUPAL_PARITY_HOST="$site"
    empty_caches "$php_db"
    "$target/debug/rupal-parity" capture --base-url "http://127.0.0.1:$webport" --scenarios "$scen" \
      --out "$out/$kind-parity/php" > "$out/$kind-parity/php.log" 2>&1
    empty_caches "$rupal_db"
    # The binary itself in the background, not the `rupal` function: `$!` of a backgrounded
    # function is its subshell, and `kill` left the server running (the next run captured it).
    RUPAL_DATABASE_URL="$(url_of "${name}_copy")" "$bin" --settings "$project/web/sites/$site/settings.php" \
      serve --site-root "$out/$kind-root" --listen "127.0.0.1:$port" > "$out/$kind-parity/serve.log" 2>&1 &
    pid=$!
    # Another server on the port would be captured instead.
    sleep 1
    kill -0 "$pid" 2> /dev/null || { echo "rupal serve stopped:"; head -3 "$out/$kind-parity/serve.log"; exit 1; }
    # The readiness probe asks for a static file: a probe of `/` would warm Rupal's caches
    # before the capture (the dynamic page cache of the 403 sub-request).
    for _ in $(seq 1 120); do curl --noproxy "*" -s -o /dev/null "http://127.0.0.1:$port/core/misc/druplicon.png" && break; kill -0 "$pid" 2> /dev/null || { echo "rupal serve stopped:"; head -3 "$out/$kind-parity/serve.log"; exit 1; }; sleep 0.5; done
    "$target/debug/rupal-parity" capture --base-url "http://127.0.0.1:$port" --scenarios "$scen" \
      --out "$out/$kind-parity/rupal" > "$out/$kind-parity/rupal.log" 2>&1
    kill "$pid"
    wait "$pid" 2> /dev/null
    empty_caches "$rupal_db"
    empty_caches "$php_db"
    "$target/debug/rupal-parity" compare --stat "$out/$kind-parity/php" "$out/$kind-parity/rupal"
    ;;
  phpboot)
    [ "$db" = mysql ] || { echo "phpboot: MySQL kinds only"; exit 1; }
    shift 2
    boot="$site-boot"
    # KEEP_PHP_FORMAT=1: the pristine copy imported with --keep-php-format instead of the
    # default (one-way) import.
    from="${name}_copy"
    [ -n "${KEEP_PHP_FORMAT:-}" ] && from="${name}_orig"
    my -e "DROP DATABASE IF EXISTS ${name}_boot; CREATE DATABASE ${name}_boot"
    docker exec ddev-rupal-ref-db sh -c "mysqldump -uroot -proot --single-transaction $from 2> /dev/null | mysql -uroot -proot ${name}_boot 2> /dev/null"
    [ -n "${KEEP_PHP_FORMAT:-}" ] && rupal "${name}_boot" import:php-site --site-root "$project/web" --yes --keep-php-format | grep -v '^ \[OK\] rebuild'
    bdir="$project/web/sites/$boot"
    mkdir -p "$bdir"
    # The original site's settings on the boot database; files stay the original site's.
    sed "s/'database' => '$name'/'database' => '${name}_boot'/" "$project/web/sites/$site/settings.php" > "$bdir/settings.php"
    grep -q "${name}_boot" "$bdir/settings.php" || { echo "phpboot: database name not found in settings.php"; exit 1; }
    chown -R dev:dev "$bdir"
    code() { docker exec "$web" curl -s -o /dev/null -w "%{http_code}" -H "Host: $1" "http://localhost$2"; }
    bdrush() { docker exec -u "$(id -u dev)" -w /var/www/html "$web" vendor/bin/drush --uri="http://$boot" "$@"; }
    echo "drush status: $(bdrush status --field=bootstrap 2>&1 | tail -1)"
    for p in "$@"; do echo "before drush cr: GET $p -> $(code "$boot" "$p") (original $(code "$site" "$p"))"; done
    echo "drush cr: $(bdrush cr 2>&1 | tail -1)"
    for p in "$@"; do echo "after drush cr: GET $p -> $(code "$boot" "$p") (original $(code "$site" "$p"))"; done
    echo "PHP log of the boot site (watchdog, errors): $(my "${name}_boot" -e "SELECT COUNT(*) FROM watchdog WHERE severity <= 3")"
    my "${name}_boot" -e "SELECT type, LEFT(message, 160), LEFT(variables, 300) FROM watchdog WHERE severity <= 3 ORDER BY wid LIMIT 5"
    ;;
  standalone)
    # the imported copy on Rupal's themes without any Drupal file. The site
    # folder gets the site's settings.php and the --copy-files copy (no PHP code); then
    # `rupal serve --site-root <that folder>` and the crawl run inside scripts/without-drupal.sh
    # (no tmp/drupal, no reference docroot, loopback only). MySQL and PostgreSQL are reached
    # through a Unix socket bridge (db_bridge.py): the namespace has no route to the Docker port.
    port="$3" list="$4"
    sa="$out/$kind-standalone"
    rm -rf "$sa"
    mkdir -p "$sa/root" "$sa/crawl"
    cp "$project/web/sites/$site/settings.php" "$sa/settings.php"
    cp -a "$out/$kind-root/sites" "$sa/root/"
    sed "s#{site}#$site#g" "$list" > "$sa/paths.txt"
    rupal_db="${name}_copy"
    [ "$db" = sqlite ] && rupal_db="$out/${name}_copy.sqlite"
    empty_caches "$rupal_db"
    bridge=""
    # A short path: a Unix socket path has at most 107 bytes.
    sock="/tmp/rupal-$site.sock"
    case "$db" in
      mysql)
        python3 -I "$here/db_bridge.py" unix "$sock" "127.0.0.1:$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')" &
        bridge=$!
        dbport=3306
        dburl="mysql://root:root@127.0.0.1:3306/${name}_copy" ;;
      pgsql)
        python3 -I "$here/db_bridge.py" unix "$sock" "127.0.0.1:$(docker port ddev-rupal-ref-postgres-db 5432 | head -1 | sed 's/.*://')" &
        bridge=$!
        dbport=5432
        dburl="pgsql://db:db@127.0.0.1:5432/${name}_copy" ;;
      sqlite) dburl="sqlite://$out/${name}_copy.sqlite" ;;
    esac
    sleep 1
    SOCK="$sock" SA="$sa" BIN="$bin" PORT="$port" DBURL="$dburl" HERE="$here" DB="$db" DBPORT="${dbport:-}" \
      AXE="${AXE_CORE:-}" "$here/../../../../scripts/without-drupal.sh" bash -c '
      set -u
      bridge=""
      if [ -n "$DBPORT" ]; then
        python3 -I "$HERE/db_bridge.py" tcp "$DBPORT" "$SOCK" > /dev/null 2>&1 &
        bridge=$!
        sleep 1
      fi
      trap "[ -n \"\$bridge\" ] && kill \$bridge 2> /dev/null" EXIT
      RUPAL_DATABASE_URL="$DBURL" "$BIN" --settings "$SA/settings.php" serve --site-root "$SA/root" \
        --listen "127.0.0.1:$PORT" > "$SA/serve.log" 2>&1 &
      pid=$!
      for _ in $(seq 1 240); do
        curl --noproxy "*" -s -o /dev/null "http://127.0.0.1:$PORT/rupal/themes/rupal_base/css/base.css" && break
        kill -0 "$pid" 2> /dev/null || { echo "rupal serve stopped:"; head -5 "$SA/serve.log"; exit 1; }
        sleep 0.5
      done
      head -3 "$SA/serve.log"
      AXE_CORE="$AXE" node "$HERE/standalone_crawl.js" "http://127.0.0.1:$PORT" "$SA/paths.txt" "$SA/crawl"
      rc=$?
      kill "$pid"
      wait "$pid" 2> /dev/null
      exit $rc'
    rc=$?
    [ -n "$bridge" ] && kill "$bridge"
    rm -f "$sock"
    empty_caches "$rupal_db"
    exit $rc
    ;;
  drop)
    p="${prefix//-/_}"
    for k in std minimal umami; do
      my -e "DROP DATABASE IF EXISTS ${p}_$k; DROP DATABASE IF EXISTS ${p}_${k}_orig; DROP DATABASE IF EXISTS ${p}_${k}_copy; DROP DATABASE IF EXISTS ${p}_${k}_boot"
      docker exec -u root ddev-rupal-ref-web rm -rf "/var/www/html/web/sites/$prefix-$k" "/var/www/html/web/sites/$prefix-$k-boot"
    done
    docker exec -u root ddev-rupal-ref-web rm -rf "/var/www/html/web/sites/$prefix-sqlite" "/var/www/html/web/$prefix-sqlite"
    for d in "${p}_pg" "${p}_pg_orig" "${p}_pg_copy"; do pg postgres -qc "DROP DATABASE IF EXISTS $d"; done
    docker exec -u root ddev-rupal-ref-postgres-web rm -rf "/var/www/html/web/sites/$prefix-pg"
    rm -rf "$out"
    echo "dropped the $prefix databases, sites and $out"
    ;;
  *)
    sed -n '2,/^# Binaries/p' "$0"
    exit 1
    ;;
esac
