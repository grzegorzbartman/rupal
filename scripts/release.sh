#!/usr/bin/env bash
# Make a Rupal release on this machine (docs/guides/release.md).
#
#   scripts/release.sh <version> [--dry-run] [--skip-check] [--image] [--type "<release type>"]...
#
# <version>: MAJOR.MINOR.PATCH with an optional -alphaN, -betaN or -rcN (no "-dev", no "+...":
# Drupal's ExtensionVersion and the update module must read it).
#
# Steps: clean tree, version bump (workspace.package.version, Cargo.lock and
# examples/contrib/Cargo.lock), CHANGELOG.md ([Unreleased] becomes [<version>] - <date>),
# scripts/check.sh, release binary (cargo profile `dist`, host target), tarball, SHA256SUMS, the
# Rupal release feed entry (written and read back by the update module: example `release_feed`),
# then one local commit "release: v<version>".
#
# It never pushes, tags or publishes. It prints the commands that a person runs.
#
# --dry-run     do every step, then restore Cargo.toml, the two lockfiles and CHANGELOG.md; no commit.
# --skip-check  skip scripts/check.sh (only with --dry-run).
# --image       also build the container image rupal:<version> from the binary (local only).
# --type        a release type of the feed entry: "New features" (default), "Bug fixes",
#               "Security update"; repeat for more than one.
#
# Environment: CARGO_TARGET_DIR (default target), RUPAL_DIST_DIR (default dist),
# RUPAL_RELEASE_REPO_URL (the GitHub repository URL; default: from `git remote get-url origin`).
# The release binary is the default build (no `drupal-themes` feature).
set -euo pipefail
cd "$(dirname "$0")/.."
root=$(pwd)

die() { echo "release.sh: $*" >&2; exit 1; }

version=""
dry_run=0
skip_check=0
image=0
types=()
while [ $# -gt 0 ]; do
  case "$1" in
    --dry-run) dry_run=1 ;;
    --skip-check) skip_check=1 ;;
    --image) image=1 ;;
    --type) [ $# -ge 2 ] || die "--type needs a value"; types+=("$2"); shift ;;
    -h|--help) sed -n '2,25p' "$0"; exit 0 ;;
    -*) die "unknown option $1" ;;
    *) [ -z "$version" ] || die "one version only"; version="$1" ;;
  esac
  shift
done
[ -n "$version" ] || die "usage: scripts/release.sh <version> [--dry-run] [--skip-check] [--image] [--type T]"
[ ${#types[@]} -gt 0 ] || types=("New features")
if [ "$skip_check" = 1 ] && [ "$dry_run" = 0 ]; then
  die "--skip-check is only allowed with --dry-run: a release runs scripts/check.sh"
fi

# 1. The version (the same grammar as rupal_kernel::version::version_kind, Release kind).
re='^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-(alpha|beta|rc)[1-9][0-9]*)?$'
if ! [[ "$version" =~ $re ]]; then
  die "\`$version\` is not a release version: use MAJOR.MINOR.PATCH or MAJOR.MINOR.PATCH-alphaN|-betaN|-rcN.
Drupal's ExtensionVersion (the update module) cannot read \"-dev.1\", \"+meta\" or other forms."
fi
current=$(python3 -c 'import tomllib,sys; print(tomllib.load(open("Cargo.toml","rb"))["workspace"]["package"]["version"])')
drupal_core=$(python3 -c 'import tomllib,sys; print(tomllib.load(open("Cargo.toml","rb"))["workspace"]["metadata"]["rupal"]["drupal-core"])')
[ "$version" != "$current" ] || die "the workspace version is already $version"
git rev-parse -q --verify "refs/tags/v$version" >/dev/null && die "tag v$version exists"

# 2. A clean tree (no changes, no untracked files).
if [ -n "$(git status --porcelain)" ]; then
  git status --short | head -20 >&2
  die "the working tree is not clean"
fi
branch=$(git branch --show-current)
head_sha=$(git rev-parse --short HEAD)

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}"
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
dist_root="${RUPAL_DIST_DIR:-dist}"
out="$dist_root/v$version"
host=$(rustc -vV | sed -n 's/^host: //p')
date_unix=$(date -u +%s)
date_day=$(date -u -d "@$date_unix" +%Y-%m-%d)

repo_url="${RUPAL_RELEASE_REPO_URL:-}"
if [ -z "$repo_url" ]; then
  remote=$(git remote get-url origin 2>/dev/null || true)
  # https://github.com/<owner>/<repo>(.git), git@github.com:<owner>/<repo>.git, or a proxy URL
  # that ends in /<owner>/<repo>.
  path=$(printf '%s' "$remote" | sed -E 's#\.git$##; s#^git@github\.com:#/#; s#^[a-z]+://[^/]+##')
  owner_repo=$(printf '%s' "$path" | awk -F/ 'NF>=2 {print $(NF-1) "/" $NF}')
  [ -n "$owner_repo" ] || die "set RUPAL_RELEASE_REPO_URL (no origin remote)"
  repo_url="https://github.com/$owner_repo"
fi

echo "release.sh: Rupal $current -> $version (Drupal core $drupal_core), branch $branch at $head_sha"
[ "$dry_run" = 1 ] && echo "release.sh: DRY RUN: files are restored at the end, nothing is committed"
if [ ! -f LICENSE ]; then
  echo "release.sh: WARNING: no LICENSE file: decision (license) is open. Do not distribute the" >&2
  echo "            binaries or the image is accepted." >&2
fi

# Files that the release changes; --dry-run restores them on exit.
changed=(Cargo.toml Cargo.lock CHANGELOG.md examples/contrib/Cargo.lock)
backup=$(mktemp -d)
for f in "${changed[@]}"; do [ -f "$f" ] && cp "$f" "$backup/$(echo "$f" | tr / _)"; done
restore() {
  for f in "${changed[@]}"; do
    b="$backup/$(echo "$f" | tr / _)"
    [ -f "$b" ] && cp "$b" "$f"
  done
  rm -rf "$backup"
}
if [ "$dry_run" = 1 ]; then
  trap 'restore; echo "release.sh: dry run: Cargo.toml, lockfiles and CHANGELOG.md restored"' EXIT
else
  trap 'rm -rf "$backup"' EXIT
fi

# 3. Version bump: workspace.package.version, then the lockfiles (workspace members are path
#    packages: cargo rewrites their versions without the network). fuzz/Cargo.lock is left
#    alone: it is not built in CI and is re-resolved by the next fuzz run.
python3 - "$version" <<'PY'
import re, sys
version = sys.argv[1]
text = open("Cargo.toml").read()
start = text.index("[workspace.package]")
end = text.find("\n[", start + 1)
section = text[start:end]
new, n = re.subn(r'(?m)^version = "[^"]*"$', f'version = "{version}"', section, count=1)
if n != 1:
    sys.exit("release.sh: no version line in [workspace.package]")
open("Cargo.toml", "w").write(text[:start] + new + text[end:])
PY
cargo update --workspace --offline --quiet
cargo metadata --offline --format-version 1 --manifest-path examples/contrib/Cargo.toml >/dev/null
echo "release.sh: version bumped"

# 4. CHANGELOG.md: the [Unreleased] section becomes the release section.
python3 - "$version" "$date_day" "$drupal_core" <<'PY'
import re, sys
version, day, core = sys.argv[1:4]
text = open("CHANGELOG.md").read()
m = re.search(r"(?m)^## \[Unreleased\]\n", text)
if not m:
    sys.exit("release.sh: CHANGELOG.md has no '## [Unreleased]' section")
nxt = re.search(r"(?m)^## \[", text[m.end():])
body_end = m.end() + nxt.start() if nxt else len(text)
body = text[m.end():body_end].strip("\n")
if not [l for l in body.splitlines() if l.strip() and not l.startswith("### ")]:
    sys.exit("release.sh: the [Unreleased] section of CHANGELOG.md is empty: write the changes first")
section = (f"## [Unreleased]\n\n## [{version}] - {day}\n\n"
           f"Implements Drupal core {core}.\n\n{body}\n\n")
open("CHANGELOG.md", "w").write(text[:m.start()] + section + text[body_end:].lstrip("\n"))
PY
echo "release.sh: CHANGELOG.md updated"
git --no-pager diff --stat

# 5. All checks (the exit status of check.sh decides).
if [ "$skip_check" = 1 ]; then
  echo "release.sh: scripts/check.sh SKIPPED (--skip-check)"
else
  scripts/check.sh
fi

# 6. Release binary (profile dist = release without symbols) and its smoke test.
cargo build --locked --profile dist -p rupal-cli --bin rupal
cargo build --locked --profile dist -p rupal-module-update --example release_feed
bin="$CARGO_TARGET_DIR/dist/rupal"
got=$("$bin" --version)
want="rupal $version (Drupal core $drupal_core)"
[ "$got" = "$want" ] || die "rupal --version printed \`$got\`, expected \`$want\`"
echo "release.sh: $got"

# 7. Tarball (reproducible: sorted names, fixed owner and mtime, gzip -n) and checksums.
rm -rf "$out"
mkdir -p "$out"
name="rupal-$version-$host"
scripts/release-package.sh "$bin" "$version" "$host" "$out" "$date_unix" >/dev/null
(cd "$out" && sha256sum -- *.tar.gz > SHA256SUMS && sha256sum -c --quiet SHA256SUMS)
echo "release.sh: $out/$name.tar.gz"
cat "$out/SHA256SUMS"

# 8. The release feed entry, read back by the update module.
type_args=()
for t in "${types[@]}"; do type_args+=(--type "$t"); done
"$CARGO_TARGET_DIR/dist/examples/release_feed" entry \
  --version "$version" --date "$date_unix" \
  --release-link "$repo_url/releases/tag/v$version" \
  --link "$repo_url" \
  --file "$repo_url/releases/download/v$version/$name.tar.gz=$out/$name.tar.gz" \
  "${type_args[@]}" \
  --out-dir "$out/release-history"

# 9. Optional local image (the Dockerfile's prebuilt-binary path, as in release.yml). The image
#    holds no Drupal files, and the release build reads none.
if [ "$image" = 1 ]; then
  arch=$(docker version --format '{{.Server.Arch}}')
  mkdir -p "$out/image/linux-$arch"
  cp "$bin" "$out/image/linux-$arch/rupal"
  DOCKER_BUILDKIT=1 docker build -f docker/Dockerfile \
    --build-arg BIN_STAGE=bin-prebuilt \
    --build-context "dist=$out/image" \
    --label "org.opencontainers.image.version=$version" \
    -t "rupal:$version" .
  scripts/release-image-smoke.sh "rupal:$version" "$want"
  echo "release.sh: local image rupal:$version (remove it with: docker image rm rupal:$version)"
fi

# 10. Commit (not in a dry run) and the commands for a person.
if [ "$dry_run" = 1 ]; then
  echo
  echo "release.sh: dry run done. Artifacts: $out (not committed; dist/ is ignored by git)."
  exit 0
fi
git add Cargo.toml Cargo.lock CHANGELOG.md examples/contrib/Cargo.lock
git commit -q -m "release: v$version" -m "Rupal $version, Drupal core $drupal_core (scripts/release.sh)."
echo
echo "release.sh: committed $(git rev-parse --short HEAD) \"release: v$version\" on $branch."
echo "Artifacts: $out (binary tarball for $host, SHA256SUMS, release-history/)."
echo
echo "Next steps for a person (nothing was pushed or tagged):"
echo "  git show --stat HEAD"
echo "  git tag -a v$version -m \"Rupal $version\""
echo "  git push origin $branch"
echo "  git push origin v$version   # starts .github/workflows/release.yml: binaries, image, DRAFT release"
echo "Then review the draft release, add $out/release-history/rupal-release-$version.xml on top of"
echo "<releases> of the published feed (<feed>/rupal/current), and publish the draft by hand."
