#!/usr/bin/env bash
# Rupal vs PHP Drupal response times (skill
# benchmark-checklist). Both servers must already run on copies of the same database;
# Setup: a scratch site, OPcache on, a release build.
#
# Usage: PHP_URL=http://127.0.0.1:<web port> RUPAL_URL=http://127.0.0.1:<port> HOST=<site host> \
#        scripts/bench-rupal-vs-php.sh <out.tsv> [runs=3] [duration=8s] ["1 8" connections]
# Env: SCENARIOS (default: all below), NODE (default /node/27), TERM_PATH (default /taxonomy/term/1),
#      ADMIN_USER/ADMIN_PASS (admin/admin).
#
# Each run: one warm-up request and one check request (status, bytes, <title>, X-Drupal-Cache,
# X-Drupal-Dynamic-Cache), then wrk with scripts/bench-rupal-vs-php.lua (status per request,
# min/max body bytes, p50/p95/p99). Sides alternate inside each run (PHP, Rupal).
set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:?out.tsv}"; RUNS="${2:-3}"; DUR="${3:-8s}"; CONNS="${4:-1 8}"
: "${PHP_URL:?}" "${RUPAL_URL:?}" "${HOST:?}"
NODE="${NODE:-/node/27}"; TERM_PATH="${TERM_PATH:-/taxonomy/term/1}"
LUA="$REPO/scripts/bench-rupal-vs-php.lua"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
NOPROXY=(env -u http_proxy -u https_proxy -u HTTP_PROXY -u HTTPS_PROXY)

login() { # $1 base URL -> prints "name=value" of the session cookie
  local jar="$TMP/jar.$RANDOM" fb
  fb=$(curl -s --noproxy '*' -H "Host: $HOST" -c "$jar" -b "$jar" "$1/user/login" \
    | grep -o 'name="form_build_id" value="[^"]*"' | head -1 | sed 's/.*value="//; s/"$//')
  curl -s --noproxy '*' -H "Host: $HOST" -c "$jar" -b "$jar" -o /dev/null -X POST "$1/user/login" \
    --data-urlencode "name=${ADMIN_USER:-admin}" --data-urlencode "pass=${ADMIN_PASS:-admin}" \
    --data-urlencode "form_build_id=$fb" --data-urlencode "form_id=user_login_form" --data-urlencode "op=Log in"
  awk '$6 ~ /^S?SESS/ {print $6"="$7}' "$jar" | head -1
}

PHP_COOKIE=$(login "$PHP_URL"); RUPAL_COOKIE=$(login "$RUPAL_URL")
[ -n "$PHP_COOKIE" ] && [ -n "$RUPAL_COOKIE" ] || { echo "login failed (php '$PHP_COOKIE', rupal '$RUPAL_COOKIE')" >&2; exit 1; }
echo "sessions: php ${PHP_COOKIE%%=*}, rupal ${RUPAL_COOKIE%%=*}" >&2

# name|path|auth|bust
ALL="anon_cached_front|/|anon|0
anon_cached_node|$NODE|anon|0
anon_cached_frontview|/node|anon|0
anon_cached_term|$TERM_PATH|anon|0
anon_uncached_front|/|anon|1
anon_uncached_node|$NODE|anon|1
anon_uncached_frontview|/node|anon|1
anon_uncached_term|$TERM_PATH|anon|1
auth_front|/|admin|0
auth_node|$NODE|admin|0
auth_frontview|/node|admin|0
auth_term|$TERM_PATH|admin|0
auth_admin_content|/admin/content|admin|0"

check() { # side base cookie path bust -> "status bytes title pc dpc"
  local hdr="$TMP/h" body="$TMP/b" url="$2$4" code
  [ "$5" = 1 ] && url="$url?nocache=check$RANDOM$RANDOM"
  curl -s --noproxy '*' -H "Host: $HOST" ${3:+-H "Cookie: $3"} -o /dev/null "$url" || true
  [ "$5" = 1 ] && url="$2$4?nocache=check$RANDOM$RANDOM"
  code=$(curl -s --noproxy '*' -H "Host: $HOST" ${3:+-H "Cookie: $3"} -D "$hdr" -o "$body" -w '%{http_code}' "$url")
  local pc dpc title
  pc=$(awk -F': ' 'tolower($1)=="x-drupal-cache" {gsub(/\r/,"",$2); print $2}' "$hdr" | tr ' ' '_')
  dpc=$(awk -F': ' 'tolower($1)=="x-drupal-dynamic-cache" {gsub(/\r/,"",$2); print $2}' "$hdr" | tr ' ' '_')
  title=$(grep -o '<title>[^<|]*' "$body" | head -1 | sed 's/<title>//; s/ *$//' | tr ' \t' '__')
  echo "$code $(wc -c < "$body") ${title:--} ${pc:--} ${dpc:--}"
}

[ -s "$OUT" ] || printf 'scenario\tconns\trun\tside\treqs\trps\tp50_ms\tp95_ms\tp99_ms\tok\tnon200\tsockerr\tminbytes\tmaxbytes\tcheck_status\tcheck_bytes\ttitle\tx_drupal_cache\tx_drupal_dynamic_cache\tload1\tcargo\n' > "$OUT"
for line in ${SCENARIOS:-$(echo "$ALL" | cut -d'|' -f1)}; do
  IFS='|' read -r name path auth bust <<< "$(echo "$ALL" | grep "^$line|")"
  for run in $(seq 1 "$RUNS"); do
    for c in $CONNS; do
      t=2; [ "$c" -lt 2 ] && t=1
      for side in php rupal; do
        if [ "$side" = php ]; then base=$PHP_URL; ck=$PHP_COOKIE; else base=$RUPAL_URL; ck=$RUPAL_COOKIE; fi
        [ "$auth" = admin ] || ck=""
        chk=$(check "$side" "$base" "$ck" "$path" "$bust")
        res=$(BUST=$bust "${NOPROXY[@]}" wrk -t"$t" -c"$c" -d"$DUR" -H "Host: $HOST" ${ck:+-H "Cookie: $ck"} -s "$LUA" "$base$path" | grep '^RESULT' || echo "RESULT failed")
        vals=$(echo "$res" | sed 's/RESULT //; s/[a-z0-9_]*=//g' | awk '{print $1"\t"$3"\t"$4"\t"$5"\t"$6"\t"$7"\t"$8"\t"$9"\t"$10"\t"$11}')
        printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$name" "$c" "$run" "$side" "$vals" "$(echo "$chk" | tr ' ' '\t')" \
          "$(cut -d' ' -f1 /proc/loadavg)" "$(pgrep -x cargo >/dev/null && echo yes || echo no)" | tee -a "$OUT"
      done
    done
  done
done
