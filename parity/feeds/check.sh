#!/usr/bin/env bash
# Byte parity of the views feeds (XML, not HTML: the HTML harness parses and
# normalizes bodies). Guide: docs/guides/modules/views.md.
#
# Rupal gets the request with `Host: rupal-ref.ddev.site`, so the absolute URLs
# (channel link, item links, `guid`, the descriptions' root-relative URLs made
# absolute by RssResponseRelativeUrlFilter) name the same host as PHP's.
# Start `rupal serve` first (scripts/parity-html.sh says how), then:
#   RUPAL_URL=http://127.0.0.1:8088 parity/feeds/check.sh [paths...]
# Afterwards delete Rupal's cache rows: the script does it.
set -euo pipefail
php_url="${PHP_URL:-http://rupal-ref.ddev.site}"
rupal_url="${RUPAL_URL:-http://127.0.0.1:8088}"
host="${php_url#http://}"
paths=("$@")
[ ${#paths[@]} -eq 0 ] && paths=(/taxonomy/term/1/feed /taxonomy/term/2/feed /taxonomy/term/3/feed)
out=$(mktemp -d)
cleanup() {
  for t in cache_page cache_render cache_dynamic_page_cache; do
    su - dev -c "cd ~/rupal-ref && ddev mysql -e \"DELETE FROM $t WHERE serialized = 2\"" > /dev/null || true
  done
  rm -rf "$out"
}
trap cleanup EXIT
status=0
for p in "${paths[@]}"; do
  curl --noproxy '*' -s -D "$out/php.h" "$php_url$p" > "$out/php.xml"
  curl --noproxy '*' -s -H "Host: $host" -D "$out/rupal.h" "$rupal_url$p" > "$out/rupal.xml"
  php_type=$(grep -i '^content-type:' "$out/php.h" | tr -d '\r' | cut -d' ' -f2-)
  rupal_type=$(grep -i '^content-type:' "$out/rupal.h" | tr -d '\r' | cut -d' ' -f2-)
  if cmp -s "$out/php.xml" "$out/rupal.xml" && [ "$php_type" = "$rupal_type" ]; then
    echo "$p: byte-equal ($(wc -c < "$out/php.xml") bytes, $php_type)"
  else
    echo "$p: DIFFERENT (content type PHP '$php_type', Rupal '$rupal_type')"
    diff "$out/php.xml" "$out/rupal.xml" | head -20 || true
    status=1
  fi
done
exit $status
