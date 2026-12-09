#!/bin/bash
# The Playwright journeys of the phase 13 exit (docs/guides/independence.md
# section 11, "Journeys"), each a user task through Rupal's own UI, on fresh
# SQLite scratch sites: `standard` (scripts/rupal-ui/site.sh) and
# `demo_umami` (scripts/rupal-ui/demo-site.sh). Meant to run inside
# scripts/without-drupal.sh with the default build:
#
#   AXE_CORE=<axe.min.js> scripts/without-drupal.sh \
#     scripts/rupal-ui/journeys.sh <rupal binary> <work dir> <port> [journey ...]
#
# A journey name limits the run (for example `image-styles`); a journey in
# BLOCKED (it stops at a product gap) runs only when named. Each site is
# installed into <work dir>/<profile> (deleted first) with a config sync
# directory <work dir>/<profile>/sync, served on <port>, and stopped at the
# end. Every journey's output goes to <work dir>/<journey>.log; the runner
# prints each journey's last line ("<name>: n/n steps passed, axe
# violations N") and "journeys: n/n passed". Exit status 1 when one fails.
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
BIN=$(cd "$(dirname "${1:?rupal binary}")" && pwd)/$(basename "$1")
W=${2:?work dir}
PORT=${3:?port}
shift 3
only=("$@")
mkdir -p "$W"
W=$(cd "$W" && pwd)

# Journeys per site, in run order (a later journey relies on nothing an
# earlier one wrote; each cleans up what it can).
STANDARD=(image-styles display-modes config-sync help config-forms layout-builder)
DEMO=(workflows language media locale-media content-language)
# Journeys that stop at a product gap: run only when named.
declare -A BLOCKED=(
  [layout-builder]="the defaults layout page needs Layout Builder's sample entity (501), and \"Use Layout Builder\" on Manage display answers 501"
)

wanted() {
  if [ ${#only[@]} -eq 0 ]; then
    if [ -n "${BLOCKED[$1]:-}" ]; then
      summary+=("not run $1: blocked: ${BLOCKED[$1]}")
      return 1
    fi
    return 0
  fi
  local x
  for x in "${only[@]}"; do [ "$x" = "$1" ] && return 0; done
  return 1
}

passed=0
total=0
summary=()
run_site() {
  local profile=$1
  shift
  local list=() j
  for j in "$@"; do wanted "$j" && list+=("$j"); done
  [ ${#list[@]} -gt 0 ] || return 0
  local S="$W/$profile"
  if [ "$profile" = demo_umami ]; then
    "$here/demo-site.sh" "$S" "$BIN" >/dev/null || { echo "install $profile failed"; return 1; }
  else
    RUPAL_UI_PROFILE=$profile "$here/site.sh" "$S" "$BIN" >/dev/null || { echo "install $profile failed"; return 1; }
  fi
  mkdir -p "$S/sync"
  # The sync directory of the config sync journey (a top-level key: before
  # the [databases] table).
  sed -i "1i config_sync_directory = \"$S/sync\"" "$S/settings.toml"
  if [ "$profile" = demo_umami ]; then
    "$here/demo-site.sh" "$S" --serve "$PORT" "$BIN" || return 1
  else
    "$here/site.sh" "$S" --serve "$PORT" "$BIN" || return 1
  fi
  for j in "${list[@]}"; do
    local script="$here/$j-journey.js"
    total=$((total + 1))
    node "$script" --url "http://127.0.0.1:$PORT" --rupal "$BIN" --settings "$S/settings.toml" > "$W/$j.log" 2>&1
    local rc=$?
    local last
    last=$(grep -E 'passed' "$W/$j.log" | tail -1)
    if [ $rc -eq 0 ]; then
      passed=$((passed + 1))
      summary+=("pass $profile $j: $last")
    else
      summary+=("FAIL $profile $j: ${last:-$(tail -1 "$W/$j.log")}")
      grep -E '^FAIL|^     ' "$W/$j.log" | head -20 | sed 's/^/    /'
    fi
    echo "${summary[-1]}"
  done
  local pid
  pid=$(cat "$S/serve.pid")
  kill "$pid" 2>/dev/null
  for _ in $(seq 1 40); do kill -0 "$pid" 2>/dev/null || break; sleep 0.25; done
  grep -iE 'panicked' "$S/serve.log" | head -5
}

run_site standard "${STANDARD[@]}"
run_site demo_umami "${DEMO[@]}"
echo
printf '%s\n' "${summary[@]}"
echo "journeys: $passed/$total passed"
[ "$passed" -eq "$total" ]
