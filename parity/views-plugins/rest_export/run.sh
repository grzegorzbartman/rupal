#!/usr/bin/env bash
# REST export parity on the scratch site of
# scratch.sh: the anonymous requests of capture.py on PHP, then on
# `rupal serve` (RUPAL_URL, the drupal-themes build on the scratch
# settings), with the cache bins emptied before each side (not
# `cachetags`) and after Rupal's run.
#
#   run.sh <out dir>
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:?out dir}"
S="${VR_SITE:-vrest-scratch}"
DB="${S//-/_}"
web_port=$(docker port ddev-rupal-ref-web 80/tcp | head -1 | sed 's/.*://')
rupal_url="${RUPAL_URL:-http://127.0.0.1:8297}"
mkdir -p "$out"
empty_caches() {
  local t
  for t in $(docker exec ddev-rupal-ref-db mysql -uroot -proot -N "$DB" -e \
    "SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name LIKE 'cache%' AND table_name <> 'cachetags'" 2> /dev/null); do
    docker exec ddev-rupal-ref-db mysql -uroot -proot "$DB" -e "DELETE FROM $t" 2> /dev/null
  done
}
empty_caches
python3 -I "$here/capture.py" capture "http://127.0.0.1:$web_port" "$out/php.json" --host "$S"
empty_caches
python3 -I "$here/capture.py" capture "$rupal_url" "$out/rupal.json" --host "$S"
empty_caches
python3 -I "$here/capture.py" compare "$out/php.json" "$out/rupal.json"
