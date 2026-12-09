#!/usr/bin/env bash
# Snapshots of the locale scratch database.
#   parity/locale/db.sh save <file.sql>     dump the whole database
#   parity/locale/db.sh restore <file.sql>  load a dump (drops every table first)
#   parity/locale/db.sh rows <out.txt>      the rows that an import writes, sorted:
#       locales_source, locales_target, locales_location, the language
#       collections of `config`, the locale state keys and the watchdog
#       rows of the `locale` channel (without wid and timestamp)
set -euo pipefail
db="${LOC_DB:-loc_scratch}"
c=ddev-rupal-ref-db
my() { docker exec -i "$c" mysql -uroot -proot "$@" 2> /dev/null; }
case "$1" in
  save) docker exec "$c" mysqldump -uroot -proot --skip-dump-date "$db" 2> /dev/null > "$2" ;;
  restore)
    my -e "DROP DATABASE IF EXISTS $db; CREATE DATABASE $db"
    my "$db" < "$2"
    ;;
  rows)
    {
      echo "## locales_source"
      my -N "$db" -e "SELECT lid, HEX(source), context, version FROM locales_source ORDER BY lid"
      echo "## locales_target"
      my -N "$db" -e "SELECT lid, HEX(translation), language, customized FROM locales_target ORDER BY lid, language"
      echo "## locales_location"
      my -N "$db" -e "SELECT lid, sid, type, name, version FROM locales_location ORDER BY lid"
      echo "## config (language collections)"
      my -N "$db" -e "SELECT collection, name, HEX(data) FROM config WHERE collection LIKE 'language.%' ORDER BY collection, name"
      echo "## state"
      my -N "$db" -e "SELECT name, HEX(value) FROM key_value WHERE collection = 'state' AND (name LIKE 'locale.%' OR name = 'system.javascript_parsed') ORDER BY name"
      echo "## locale_file"
      my -N "$db" -e "SELECT * FROM locale_file ORDER BY project, langcode"
      echo "## watchdog (locale)"
      my -N "$db" -e "SELECT uid, type, HEX(message), HEX(variables), severity, link, location, referer, hostname FROM watchdog WHERE type = 'locale' ORDER BY wid"
    } > "$2"
    ;;
esac
