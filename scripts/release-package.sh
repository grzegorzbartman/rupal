#!/usr/bin/env bash
# Package one release binary: <out>/rupal-<version>-<target>.tar.gz with
# rupal, README.md and CHANGELOG.md, reproducible (sorted names, fixed owner and mtime, gzip -n).
# Used by scripts/release.sh and .github/workflows/release.yml.
#
#   scripts/release-package.sh <binary> <version> <target> <out dir> <unix time>
set -euo pipefail
cd "$(dirname "$0")/.."
bin="${1:?binary}"; version="${2:?version}"; target="${3:?target}"; out="${4:?out dir}"; when="${5:?unix time}"
name="rupal-$version-$target"
mkdir -p "$out"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/$name"
install -m 0755 "$bin" "$stage/$name/rupal"
install -m 0644 README.md CHANGELOG.md "$stage/$name/"
touch -d "@$when" "$stage/$name" "$stage/$name"/*
tar --sort=name --mtime="@$when" --owner=0 --group=0 --numeric-owner \
  -C "$stage" -cf - "$name" | gzip -n -9 > "$out/$name.tar.gz"
echo "$out/$name.tar.gz"
