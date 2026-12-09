#!/usr/bin/env bash
# Short fuzz run of every target (docs/guides/fuzzing.md).
# Not part of check.sh: it needs cargo-fuzz and takes minutes.
#
# Usage: scripts/fuzz-smoke.sh [target ...]
#   FUZZ_SECONDS  seconds per target (default 30)
#   FUZZ_JOBS     targets that run at the same time (default 1; one core each)
#
# cargo-fuzz needs nightly flags. The pinned stable toolchain accepts them with
# RUSTC_BOOTSTRAP=1 (no second toolchain to install). Exit code != 0 if a
# target found a crash, a timeout or an out-of-memory input; the input is in
# fuzz/artifacts/<target>/.
set -uo pipefail
cd "$(dirname "$0")/.."
# Absolute: cargo-fuzz runs cargo in fuzz/, the binaries are run from here.
export CARGO_TARGET_DIR="$(realpath -m "${CARGO_TARGET_DIR:-target}")"
export RUSTC_BOOTSTRAP=1
export CARGO_INCREMENTAL=0
seconds="${FUZZ_SECONDS:-30}"
jobs="${FUZZ_JOBS:-1}"

if ! command -v cargo-fuzz >/dev/null; then
  echo "fuzz-smoke: cargo-fuzz not installed (cargo install cargo-fuzz --locked)" >&2
  exit 2
fi

targets=("$@")
if [ ${#targets[@]} -eq 0 ]; then
  mapfile -t targets < <(cd fuzz && cargo fuzz list)
fi

# One build for all targets: release with debug assertions and overflow
# checks, no sanitizer (the code has no `unsafe`; panics, hangs and OOM are
# what the targets look for).
build=(-s none --codegen-units 16)
(cd fuzz && cargo fuzz build "${build[@]}") || exit 1
triple=$(rustc -vV | sed -n 's/^host: //p')
bin_dir="$CARGO_TARGET_DIR/$triple/release"

run_one() {
  local t="$1" corpus="fuzz/corpus/$1" log
  mkdir -p "$corpus"
  # Without a corpus from scripts/fuzz-seed.sh, start from the committed seeds.
  if [ -z "$(ls -A "$corpus")" ] && [ -d "fuzz/seeds/$t" ]; then
    cp fuzz/seeds/"$t"/* "$corpus"/
  fi
  log="fuzz/artifacts/$t.log"
  mkdir -p fuzz/artifacts
  # The binary itself, not `cargo fuzz run`: after a timeout cargo-fuzz
  # rebuilds the target to print the input with Debug and runs it again,
  # which hangs on the same input.
  mkdir -p "fuzz/artifacts/$t"
  "$bin_dir/$t" -artifact_prefix="fuzz/artifacts/$t/" \
    -max_total_time="$seconds" -timeout=10 -rss_limit_mb=2048 -max_len=65536 \
    -print_final_stats=1 "$corpus" >"$log" 2>&1
  local status=$?
  local runs
  runs=$(grep -oE "stat::number_of_executed_units: *[0-9]+" "$log" | grep -oE "[0-9]+$" | tail -1)
  if [ $status -eq 0 ]; then
    echo "fuzz-smoke: $t: ok (${runs:-?} executions in ${seconds}s)"
  else
    echo "fuzz-smoke: $t: FAILED (exit $status, see $log)"
    grep -E "panicked at|ERROR: libFuzzer|Test unit written" "$log" | head -5
  fi
  return $status
}

failed=0
running=0
pids=()
names=()
for t in "${targets[@]}"; do
  run_one "$t" &
  pids+=($!)
  names+=("$t")
  running=$((running + 1))
  if [ "$running" -ge "$jobs" ]; then
    wait "${pids[0]}" || failed=$((failed + 1))
    pids=("${pids[@]:1}")
    names=("${names[@]:1}")
    running=$((running - 1))
  fi
done
for p in "${pids[@]}"; do
  wait "$p" || failed=$((failed + 1))
done

if [ "$failed" -gt 0 ]; then
  echo "fuzz-smoke: $failed target(s) failed"
  exit 1
fi
echo "fuzz-smoke: all targets passed"
