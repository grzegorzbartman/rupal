#!/usr/bin/env bash
# Live swap proof: `rupal serve` keeps running while
# `rupal pm:install` / `pm:uninstall` run in another process; the new routes
# answer (and the removed ones are gone) without a restart.
#
#   pm_live.sh <rupal binary> [port]
#
# Needs a Rupal-installed minimal site in the scratch database pm_rust
# (pm_parity.sh leaves one) and RUPAL_DRUPAL_ROOT.
set -euo pipefail
bin="${1:?usage: pm_live.sh <rupal binary> [port]}"
port="${2:-8361}"
dbport="$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')"
export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$dbport/pm_rust"
export RUPAL_HASH_SALT=pm-rust-scratch-salt RUST_BACKTRACE=0 RUST_LIB_BACKTRACE=0
work="$(mktemp -d)"
"$bin" serve --site-root /home/dev/rupal-ref/web --listen "127.0.0.1:$port" --debug-login \
  > "$work/serve.log" 2>&1 &
pid=$!
trap 'kill $pid 2>/dev/null || true; rm -rf "$work"' EXIT
url="http://127.0.0.1:$port"
for _ in $(seq 1 100); do curl -s --noproxy '*' -o /dev/null "$url/" && break; sleep 0.1; done
code() { curl -s --noproxy '*' -b "$work/jar" -c "$work/jar" -o /dev/null -w '%{http_code}' "$url$1"; }
wait_for() { # path, code: poll until the swap is visible (at most 5 s)
  for _ in $(seq 1 50); do [ "$(code "$1")" = "$2" ] && return 0; sleep 0.1; done; return 1
}
code "/_rupal/debug/login?name=admin" > /dev/null
fail=0
check() { # label, path, expected
  local got; got="$(code "$2")"
  if [ "$got" = "$3" ]; then echo "ok   $1: $2 -> $got"; else echo "FAIL $1: $2 -> $got (want $3)"; fail=1; fi
}
check before /admin/structure/menu 404
check before /admin/config/regional/language 404
t0=$(date +%s%N)
"$bin" pm:install menu_ui -y > /dev/null 2>&1
wait_for /admin/structure/menu 200 || true
echo "     swap visible $(( ($(date +%s%N) - t0) / 1000000 )) ms after pm:install started"
check "after pm:install menu_ui" /admin/structure/menu 200
check "after pm:install menu_ui" /admin/structure/menu/manage/admin 200
"$bin" pm:install language -y > /dev/null 2>&1
wait_for /admin/config/regional/language 200 || true
check "after pm:install language" /admin/config/regional/language 200
"$bin" pm:uninstall language -y > /dev/null 2>&1
"$bin" pm:uninstall menu_ui menu_link_content link -y > /dev/null 2>&1
wait_for /admin/structure/menu 404 || true
check "after pm:uninstall" /admin/structure/menu 404
check "after pm:uninstall" /admin/config/regional/language 404
if kill -0 "$pid" 2>/dev/null; then echo "ok   rupal serve still running (pid $pid, never restarted)"; else echo "FAIL rupal serve died"; fail=1; fi
grep 'core.extension changed' "$work/serve.log" | sed 's/^/     /'
exit $fail
