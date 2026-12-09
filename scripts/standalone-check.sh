#!/usr/bin/env bash
# Standalone check (docs/guides/independence.md section 10).
#
#   scripts/standalone-check.sh [--in-place] [--no-tests] [--strict] [--keep]
#
# Proves what Rupal does without any Drupal file. Steps:
#  1. source  : copy the tracked files of this checkout (with uncommitted changes, without
#               tmp/, target*/) into a fresh directory; check that it holds no Drupal root.
#               --in-place: use this checkout instead (faster, reuses the build).
#  2. fetch   : `cargo fetch --locked` (the only network access: the cargo registry).
#  3. test    : `cargo test --workspace --no-fail-fast` in scripts/without-drupal.sh (no
#               tmp/drupal, no reference docroot, loopback only, RUPAL_ORACLE=off): passed,
#               failed, ignored, oracle tests skipped.
#  4. build   : `cargo build -p rupal-cli --bin rupal`, offline.
#  5. for minimal and standard: `rupal site:install <profile>` into SQLite in a new site
#     directory, without Drupal files; then `rupal serve` (no --site-root) and the HTTP steps of
#     scripts/standalone-smoke.py (login page, form login, admin pages, node add/save for
#     standard, logout), all in one without-drupal namespace. The install gives the Rupal
#     themes (rupal_front default, rupal_admin admin) and, for standard, the article and page
#     content types; no theme or content type step.
#     Until phase 13 is done the install fails without Drupal files. Then, unless --strict, the
#     site is installed WITH the Drupal source (outside the namespace; the row says
#     "fallback") so that the serve steps still show what the server needs.
# Each step prints `<step> <PASS|FAIL> <detail>`; a FAIL detail names the Drupal file kind it
# needs (the kinds of docs/guides/independence.md) when the error names one.
# Output: $work/results.tsv (also printed as a table). Exit 1 if a step failed.
#
# Environment: CARGO_TARGET_DIR (default <work>/target, or this checkout's target-standalone with
# --in-place), STANDALONE_WORK (default a new temporary directory), STANDALONE_PORT (default
# 18089). Disk: debug info is off (CARGO_PROFILE_*_DEBUG=0); --keep keeps the work directory.
set -uo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
in_place=0; tests=1; strict=0; keep=0
for a in "$@"; do
  case "$a" in
    --in-place) in_place=1 ;;
    --no-tests) tests=0 ;;
    --strict) strict=1 ;;
    --keep) keep=1 ;;
    *) echo "usage: scripts/standalone-check.sh [--in-place] [--no-tests] [--strict] [--keep]" >&2; exit 2 ;;
  esac
done
work="${STANDALONE_WORK:-$(mktemp -d "${TMPDIR:-/tmp}/rupal-standalone.XXXXXX")}"
mkdir -p "$work"
work="$(cd "$work" && pwd)"
results="$work/results.tsv"
: > "$results"
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
# One error line, not a backtrace, in the step details.
export RUST_BACKTRACE=0
port="${STANDALONE_PORT:-18089}"
# A Drupal source outside the namespace (for the fallback install only).
drupal_src="${RUPAL_DRUPAL_ROOT:-}"
if [ -z "$drupal_src" ]; then
  d="$repo"
  while :; do
    [ -f "$d/tmp/drupal/core/lib/Drupal.php" ] && { drupal_src="$d/tmp/drupal"; break; }
    [ "$d" = / ] && break
    d="$(dirname "$d")"
  done
fi
cleanup() {
  [ -n "${server_pid:-}" ] && kill "$server_pid" 2>/dev/null
  if [ "$keep" = 0 ] && [ -z "${STANDALONE_WORK:-}" ]; then
    rm -rf "$work"
  else
    echo "standalone-check: work directory kept: $work"
  fi
}
trap cleanup EXIT

# The Drupal file kind that an error text names (docs/guides/independence.md section 1).
kind_of() {
  local t="$1" k=()
  # Extension discovery scans `core/{modules,themes,profiles}` for `*.info.yml`; the serve
  # boot check names "core modules of the docroot".
  if [[ "$t" =~ \.info\.yml ]] || [[ "$t" =~ core/(modules|themes|profiles):\  ]] \
    || [[ "$t" =~ modules\ of\ the\ docroot ]]; then
    k+=(info)
  fi
  [[ "$t" =~ \.routing\.yml ]] && k+=(routing)
  [[ "$t" =~ links\.(menu|task|action|contextual) ]] && k+=(links)
  [[ "$t" =~ \.libraries\.yml ]] && k+=(libraries)
  [[ "$t" =~ \.permissions\.yml ]] && k+=(permissions)
  [[ "$t" =~ \.services\.yml ]] && k+=(services)
  [[ "$t" =~ \.breakpoints\.yml ]] && k+=(breakpoints)
  [[ "$t" =~ \.(html\.)?twig ]] && k+=(twig)
  [[ "$t" =~ config/(schema|install|optional) ]] && k+=(config-dir)
  [[ "$t" =~ core/(modules|themes|profiles|misc|assets|lib|help_topics) ]] && k+=(core-path)
  [[ "$t" =~ tmp/drupal|docroot|[Dd]rupal\ root ]] && k+=(docroot)
  local IFS=,
  [ ${#k[@]} -gt 0 ] && echo " [needs: ${k[*]}]"
}
# The first error line of a log (anyhow prints `Error: ...`), else its last lines.
error_of() {
  grep -m1 -E '^Error: ' "$1" || grep -v '^without-drupal:' "$1" | tail -3
}
record() { # step status detail
  local detail="${3//$'\t'/ }"
  detail="${detail//$'\n'/ }"
  [ "$2" = FAIL ] && detail="$detail$(kind_of "$detail")"
  printf '%s\t%s\t%s\n' "$1" "$2" "${detail:0:400}" | tee -a "$results"
}
# The copy's own without-drupal.sh; it also hides the tmp/drupal above this checkout.
without() { RUPAL_WITHOUT_DRUPAL_ALSO="$repo" "$src/scripts/without-drupal.sh" "$@"; }

# 1. Source.
if [ "$in_place" = 1 ]; then
  src="$repo"
  export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$repo/target-standalone}"
  record source PASS "in place: $src"
else
  src="$work/src"
  mkdir -p "$src"
  (cd "$repo" && git ls-files -z --cached --others --exclude-standard \
    | grep -zvE '^(tmp|target[^/]*)/' \
    | xargs -0 -I{} sh -c '[ -e "$1" ] && printf "%s\0" "$1"' _ {} \
    | tar --null -T - -cf -) | tar -xf - -C "$src"
  export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$work/target}"
  roots=$(find "$src" -path '*/core/lib/Drupal.php' | wc -l)
  files=$(find "$src" -type f | wc -l)
  if [ "$roots" = 0 ]; then
    record source PASS "$files files copied to $src, 0 Drupal roots"
  else
    record source FAIL "$roots Drupal roots (core/lib/Drupal.php) in the copy"
  fi
fi
cd "$src" || exit 1

# 2. Fetch (network: the cargo registry only).
if cargo fetch --locked >"$work/fetch.log" 2>&1; then
  record fetch PASS "cargo fetch --locked"
else
  record fetch FAIL "$(tail -3 "$work/fetch.log")"
fi

# 3. Tests without Drupal files.
if [ "$tests" = 1 ]; then
  skips="$work/oracle-skips.tsv"
  : > "$skips"
  RUPAL_ORACLE_SKIP_LOG="$skips" without cargo test --workspace --no-fail-fast >"$work/test.log" 2>&1
  code=$?
  read -r passed failed ignored < <(grep -E '^test result:' "$work/test.log" \
    | sed -E 's/.* ([0-9]+) passed; ([0-9]+) failed; ([0-9]+) ignored.*/\1 \2 \3/' \
    | awk '{p+=$1; f+=$2; i+=$3} END {print p+0, f+0, i+0}')
  skipped=$(cut -f1-3 "$skips" | sort -u | wc -l)
  failing=$(grep -E '^test .* \.\.\. FAILED$|^    [A-Za-z_:0-9]+$' "$work/test.log" | grep -E 'FAILED' | sed -E 's/^test (.*) \.\.\. FAILED$/\1/' | sort -u | tr '\n' ' ')
  build_err=$(grep -E '^error(\[|:)' "$work/test.log" | head -3 | tr '\n' ' ')
  if [ "$code" = 0 ]; then
    record test PASS "$passed passed, $failed failed, $ignored ignored; oracle tests skipped: $skipped"
  else
    record test FAIL "exit $code: $passed passed, $failed failed, $ignored ignored; oracle tests skipped: $skipped; failing: ${failing:-?} ${build_err}"
  fi
else
  record test SKIP "--no-tests"
fi

# 4. The binary, offline.
if without cargo build -p rupal-cli --bin rupal >"$work/build.log" 2>&1; then
  record build PASS "$CARGO_TARGET_DIR/debug/rupal"
else
  record build FAIL "$(grep -E '^error' "$work/build.log" | head -3)"
fi
bin="$CARGO_TARGET_DIR/debug/rupal"
salt=$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')
pass=$(head -c 12 /dev/urandom | od -An -tx1 | tr -d ' \n')

# 5. Install, serve, HTTP steps for each profile.
for profile in minimal standard; do
  site="$work/site-$profile"
  rm -rf "$site"
  mkdir -p "$site"
  db="sqlite://$site/rupal.sqlite?mode=rwc"
  installed=0
  if [ -x "$bin" ]; then
    (cd "$site" && without env RUPAL_HASH_SALT="$salt" "$bin" site:install "$profile" \
      --db-url "$db" --account-pass "$pass" --site-name Rupal) >"$work/install-$profile.log" 2>&1
    code=$?
    if [ "$code" = 0 ]; then
      installed=1
      record "install $profile" PASS "$(tail -1 "$work/install-$profile.log")"
    else
      record "install $profile" FAIL "exit $code: $(error_of "$work/install-$profile.log")"
    fi
  else
    record "install $profile" FAIL "no binary"
  fi
  if [ "$installed" = 0 ] && [ "$strict" = 0 ] && [ -n "$drupal_src" ] && [ -x "$bin" ]; then
    rm -rf "$site"
    mkdir -p "$site"
    if (cd "$site" && env -u RUPAL_ORACLE RUPAL_HASH_SALT="$salt" "$bin" site:install "$profile" \
      --db-url "$db" --account-pass "$pass" --site-name Rupal \
      ) >"$work/install-$profile-fallback.log" 2>&1; then
      installed=2
      record "install $profile (fallback)" PASS "installed outside the namespace to test serve"
    else
      record "install $profile (fallback)" FAIL "$(error_of "$work/install-$profile-fallback.log")"
    fi
  fi
  if [ "$installed" = 0 ]; then
    record "serve $profile" FAIL "no installed site"
    continue
  fi
  # serve and the HTTP steps share one namespace (its loopback is private).
  (cd "$site" && without env RUPAL_HASH_SALT="$salt" RUPAL_DATABASE_URL="$db" \
    STANDALONE_BIN="$bin" STANDALONE_PORT="$port" STANDALONE_PROFILE="$profile" \
    STANDALONE_PASS="$pass" STANDALONE_SMOKE="$src/scripts/standalone-smoke.py" \
    STANDALONE_LOG="$work/serve-$profile.log" bash -c '
      "$STANDALONE_BIN" serve --listen "127.0.0.1:$STANDALONE_PORT" >"$STANDALONE_LOG" 2>&1 &
      pid=$!
      up=0
      for _ in $(seq 1 120); do
        if ! kill -0 "$pid" 2>/dev/null; then break; fi
        if curl -s -o /dev/null "http://127.0.0.1:$STANDALONE_PORT/robots.txt"; then up=1; break; fi
        sleep 1
      done
      if [ "$up" = 1 ]; then
        printf "serve\tPASS\tlistening on 127.0.0.1:%s\n" "$STANDALONE_PORT"
        python3 "$STANDALONE_SMOKE" "http://127.0.0.1:$STANDALONE_PORT" "$STANDALONE_PROFILE" "$STANDALONE_PASS"
      else
        err=$(grep -m1 -E "^Error: " "$STANDALONE_LOG" || tail -3 "$STANDALONE_LOG")
        printf "serve\tFAIL\t%s\n" "$(printf "%s" "$err" | tr "\n\t" "  ")"
      fi
      kill "$pid" 2>/dev/null
      wait "$pid" 2>/dev/null
      true
    ') >"$work/smoke-$profile.tsv" 2>"$work/smoke-$profile.err"
  suffix=""
  [ "$installed" = 2 ] && suffix=" (fallback site)"
  while IFS=$'\t' read -r step status detail; do
    [ -n "$step" ] || continue
    if [ "$status" = FAIL ]; then
      # Name the Drupal files the server log blames for this step, if any.
      detail="$detail$(kind_of "$(grep -E 'No such file|not found|failed to read|read .*: ' "$work/serve-$profile.log" | head -5 | tr '\n' ' ')" || true)"
    fi
    record "$profile: $step$suffix" "$status" "$detail"
  done < "$work/smoke-$profile.tsv"
done

echo
echo "standalone-check: results ($results)"
column -t -s $'\t' "$results" 2>/dev/null || cat "$results"
pass_n=$(awk -F'\t' '$2=="PASS"' "$results" | wc -l)
fail_n=$(awk -F'\t' '$2=="FAIL"' "$results" | wc -l)
echo "standalone-check: $pass_n passed, $fail_n failed"
[ "$fail_n" = 0 ]
