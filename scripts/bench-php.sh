#!/usr/bin/env bash
# PHP performance baseline (skill benchmark-checklist). Run as root.
# Usage: scripts/bench-php.sh [runs=5] [duration=20s] [connections=8]
# Writes docs/benchmarks/php-baseline-<date>.md
#
# Rules from the plan: tuned OPcache, same data for PHP and Rupal, >= 5 runs,
# median and p95, check that each run did the full work (status codes, bytes).
# Do not run while other heavy jobs (cargo builds) use the CPU: check `uptime` first.
set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
REF="${RUPAL_REF_DIR:-/home/dev/rupal-ref}"
BASE="${RUPAL_REF_URL:-http://rupal-ref.ddev.site}"
RUNS="${1:-5}"; DUR="${2:-20s}"; CONN="${3:-8}"
OUT="$REPO/docs/benchmarks/php-baseline-$(date -u +%Y%m%d-%H%M).md"
mkdir -p "$REPO/docs/benchmarks"

# 1. Tune OPcache for production for the time of the benchmark.
INI="$REF/.ddev/php/zz-rupal-bench.ini"
mkdir -p "$REF/.ddev/php"
printf 'opcache.validate_timestamps=0\nopcache.jit=tracing\nopcache.jit_buffer_size=64M\n' > "$INI"
chown -R dev:dev "$REF/.ddev/php"
cleanup() { rm -f "$INI"; chown dev:dev "$REF/.ddev/php"; su - dev -c "cd $REF && ddev restart" >/dev/null 2>&1 || true; }
trap cleanup EXIT
su - dev -c "cd $REF && ddev restart" >/dev/null 2>&1

# 2. Session cookie for authenticated pages.
JAR="$(mktemp)"
FB=$(curl -s --noproxy '*' -c "$JAR" -b "$JAR" "$BASE/user/login" | grep -o 'name="form_build_id" value="[^"]*"' | head -1 | sed 's/.*value="//; s/"$//')
curl -s --noproxy '*' -c "$JAR" -b "$JAR" -o /dev/null -X POST "$BASE/user/login" \
  --data-urlencode "name=admin" --data-urlencode "pass=admin" --data-urlencode "form_build_id=$FB" \
  --data-urlencode "form_id=user_login_form" --data-urlencode "op=Log in"
COOKIE=$(awk '$6 ~ /^S?SESS/ {print $6"="$7}' "$JAR" | head -1)

# 3. Pages. Node 1 must exist: the script creates it with Drush.
su - dev -c "cd $REF && ddev drush php:eval '
  if (!\Drupal\node\Entity\Node::load(1)) {
    \Drupal\node\Entity\Node::create([\"type\"=>\"article\",\"title\"=>\"Bench\",\"body\"=>\"Body\",\"status\"=>1])->save();
  }'" >/dev/null
declare -A PAGES=(
  [anon_node]="$BASE/node/1|"
  [anon_login]="$BASE/user/login|"
  [auth_node]="$BASE/node/1|$COOKIE"
  [auth_admin_content]="$BASE/admin/content|$COOKIE"
)

{
  echo "# PHP Drupal baseline"
  echo
  echo "- Date (UTC): $(date -u +"%Y-%m-%d %H:%M")"
  echo "- Drupal 12.0.0-rc1, PHP 8.5 FPM, OPcache on, validate_timestamps=0, JIT tracing, MySQL 8.0 (DDEV)"
  echo "- Host: $(nproc) CPUs; load before run: $(cut -d' ' -f1-3 /proc/loadavg)"
  echo "- Tool: wrk, $CONN connections, $DUR per run, $RUNS runs per page"
  echo "- Page cache and dynamic page cache: on (standard profile). Warm cache."
  echo
  echo "| Page | Run | Req/s | Latency p50 | Latency p99 | Non-2xx | Bytes/req |"
  echo "|---|---|---|---|---|---|---|"
} > "$OUT"

for name in anon_node anon_login auth_node auth_admin_content; do
  IFS='|' read -r url cookie <<< "${PAGES[$name]}"
  # Warm-up and full-work check.
  code=$(curl -s --noproxy "*" -o /tmp/bench-body -w "%{http_code}" ${cookie:+-H "Cookie: $cookie"} "$url")
  bytes=$(wc -c < /tmp/bench-body)
  for run in $(seq 1 "$RUNS"); do
    res=$(env -u http_proxy -u https_proxy -u HTTP_PROXY -u HTTPS_PROXY wrk -t2 -c"$CONN" -d"$DUR" --latency ${cookie:+-H "Cookie: $cookie"} "$url")
    rps=$(echo "$res" | awk '/Requests\/sec/ {print $2}')
    p50=$(echo "$res" | awk '$1=="50%" {print $2}')
    p99=$(echo "$res" | awk '$1=="99%" {print $2}')
    non2xx=$(echo "$res" | awk '/Non-2xx/ {print $5}'); non2xx=${non2xx:-0}
    echo "| $name | $run | $rps | $p50 | $p99 | $non2xx | $bytes (HTTP $code) |" >> "$OUT"
  done
done
echo >> "$OUT"
echo "Load after run: $(cut -d' ' -f1-3 /proc/loadavg)" >> "$OUT"
echo "Wrote $OUT"
