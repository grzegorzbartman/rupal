#!/usr/bin/env bash
# Run all checks before a commit. Exit code != 0 if any check fails.
# Usage: scripts/check.sh [--standalone] [cargo package args, for example: -p rupal-twig]
#
# Oracle tests (crates/rupal-test-support, docs/guides/independence.md section 10)
# compare Rupal with the Drupal 12.0.0-rc1 source or the PHP reference site.
# - Default: when a Drupal source is found (RUPAL_DRUPAL_ROOT, or tmp/drupal in the repository
#   or a folder above it, as for agent worktrees), it is exported and RUPAL_ORACLE=require makes a
#   test that cannot find it fail instead of skipping. Reference-site tests run when their
#   variables are set.
# - --standalone: the tests run in scripts/without-drupal.sh (no tmp/drupal, no reference
#   docroot, loopback network only, RUPAL_* unset, RUPAL_ORACLE=off). Every non-oracle test
#   must pass there (Rupal builds and tests without Drupal files).
# Both modes print the number of oracle tests that skipped.
#
# Two builds: the default feature set (the `rupal` binary and the release
# build: no code that reads Drupal files) and `--features drupal-themes` (the legacy Drupal-theme
# path that the parity scripts use). clippy and the tests run for both; `--standalone` runs the
# default build only. A `-p <crate>` scope runs the feature pass only when every named package
# has the feature. RUPAL_CHECK_TRIM=1 deletes the test executables of the default pass before the
# feature pass (disk: the two passes share CARGO_TARGET_DIR).
set -euo pipefail
cd "$(dirname "$0")/.."
standalone=0
if [ "${1:-}" = --standalone ]; then
  standalone=1
  shift
fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}"
# Incremental builds used 13 GB in target/. Off by default.
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
scope=("$@"); [ ${#scope[@]} -eq 0 ] && scope=(--workspace)

skip_log="$(mktemp "${TMPDIR:-/tmp}/rupal-oracle-skips.XXXXXX")"
trap 'rm -f "$skip_log"' EXIT
export RUPAL_ORACLE_SKIP_LOG="$skip_log"
if [ "$standalone" = 0 ] && [ -z "${RUPAL_DRUPAL_ROOT:-}" ]; then
  d="$(pwd)"
  while :; do
    if [ -f "$d/tmp/drupal/core/lib/Drupal.php" ]; then
      export RUPAL_DRUPAL_ROOT="$d/tmp/drupal"
      break
    fi
    [ "$d" = / ] && break
    d="$(dirname "$d")"
  done
fi
if [ "$standalone" = 0 ] && [ -n "${RUPAL_DRUPAL_ROOT:-}" ]; then
  export RUPAL_ORACLE="${RUPAL_ORACLE:-require}"
fi

# Whether the feature pass applies to the scope: the workspace, or packages that all have the
# feature.
feature_pass=1
if [ "$standalone" = 1 ]; then
  feature_pass=0
elif [ "${scope[0]}" != --workspace ]; then
  prev=""
  for a in "${scope[@]}"; do
    if [ "$prev" = -p ] || [ "$prev" = --package ]; then
      manifest=$(cargo pkgid -q "$a" 2>/dev/null | sed -E 's#^(path\+)?file://##; s/[#@].*$//')
      grep -qs '^drupal-themes' "$manifest/Cargo.toml" || feature_pass=0
    fi
    prev="$a"
  done
fi

# Unresolved merge conflict markers in tracked text files (CHANGELOG.md
# carried them on main after a merge).
if markers=$(git grep -nIE '^(<<<<<<< |>>>>>>> |=======$)' -- . ':!*.png'); then
  echo "check.sh: merge conflict markers:" >&2
  echo "$markers" >&2
  exit 1
fi

cargo fmt --all --check
echo "check.sh: default build (no drupal-themes feature)"
cargo clippy "${scope[@]}" --all-targets -- -D warnings
if [ "$standalone" = 1 ]; then
  cargo fetch --locked
  scripts/without-drupal.sh cargo test "${scope[@]}"
else
  echo "check.sh: Drupal source: ${RUPAL_DRUPAL_ROOT:-none (oracle tests skip)}; RUPAL_ORACLE=${RUPAL_ORACLE:-auto}"
  cargo test "${scope[@]}"
fi
if [ "$feature_pass" = 1 ]; then
  if [ "${RUPAL_CHECK_TRIM:-0}" = 1 ]; then
    find "$CARGO_TARGET_DIR/debug/deps" -maxdepth 1 -type f -perm -u+x ! -name '*.so' -delete
  fi
  echo "check.sh: feature build (--features drupal-themes)"
  cargo clippy "${scope[@]}" --all-targets --features drupal-themes -- -D warnings
  cargo test "${scope[@]}" --features drupal-themes
else
  echo "check.sh: feature build (--features drupal-themes) skipped for this scope"
fi
# One line per skip; a test that skips several inputs counts once.
skipped=$(cut -f1-3 "$skip_log" | sort -u | wc -l)
by_kind=$(cut -f1-3 "$skip_log" | sort -u | cut -f1 | sort | uniq -c | awk '{printf "%s%s %s", sep, $1, $2; sep=", "}')
echo "check.sh: oracle tests skipped: $skipped${by_kind:+ ($by_kind)}"
if [ -n "${RUPAL_ORACLE_SKIPS_OUT:-}" ]; then
  sort -u "$skip_log" > "$RUPAL_ORACLE_SKIPS_OUT"
fi
# Same check as the CI job "deny". Skipped if cargo-deny is not installed.
if command -v cargo-deny >/dev/null; then
  cargo deny --log-level error check advisories bans sources
else
  echo "check.sh: cargo-deny not installed: deny check skipped (install: cargo install cargo-deny --locked)"
fi
echo "check.sh: all checks passed"
