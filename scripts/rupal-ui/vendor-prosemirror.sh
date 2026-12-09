#!/usr/bin/env bash
# Builds Rupal's ProseMirror bundle `themes/rupal_base/files/js/prosemirror.min.js`
# from the upstream npm releases. Every tarball is
# pinned by version and sha256; the bundle is one IIFE (`window.ProseMirror`)
# made by esbuild (pinned) and is byte-for-byte reproducible. Run it only to
# update the vendored editor; it needs the npm registry.
#
#   scripts/rupal-ui/vendor-prosemirror.sh            # rebuild into the theme
#   scripts/rupal-ui/vendor-prosemirror.sh --check    # rebuild into a temp dir, compare
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT_DIR="$ROOT/themes/rupal_base/files/js"
ESBUILD_VERSION="0.24.2"
REGISTRY="https://registry.npmjs.org"

# name version sha256-of-the-npm-tarball
PACKAGES="
prosemirror-model 1.25.13 d7cb62718cc012c2eeda679512d3f409220ab15a782fe8a61bd08c010e015a0f
prosemirror-state 1.4.4 ad3eb60bd6db8e74b2576dc0b7c2800d6def362e0e990c9fb108fc4b724ee651
prosemirror-view 1.44.0 1ca9ae90f4c955877e127e9eb724dadac9d2eca277d41ed088e5a2ddccb9425c
prosemirror-transform 1.12.7 f8ee05332904aed3f30d34b1f828617d95bcc45a98ff7471b3896ecd3c531aff
prosemirror-commands 1.7.2 7cca5b9379ff9f83d6bb54d69373e79715cad1f33d8b73d5cb604bc5e73e90d0
prosemirror-keymap 1.2.3 3131823ce73eaf3487cada22c85b76349da02c114dee3de696f4c1c3c645ca8c
prosemirror-history 1.5.2 2b1e6a5d0c052ffd4a61d1186c51b4a38737baa0dac266ee589724986a129baa
prosemirror-schema-list 1.6.1 a375c927b071640c53dbe6a568c4c8b89bf8eba4d29dd5777aa1221e17b4f055
orderedmap 2.1.1 9ad98abe6ac4156daef2232d7c1d2c8b3681545604c54f7f3754e791f12c168d
rope-sequence 1.3.4 2a483ee02e5a21b59b63a29bca162e6aa2cd8fafb474261040c3d8538a1f067c
w3c-keyname 2.2.8 05d21484026d1f2dd842c843181e391e66d60f1d5dff292d562c3f40302dab36
"

CHECK=0
[ "${1:-}" = "--check" ] && CHECK=1

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/node_modules"

LICENSES=""
while read -r name version sha; do
  [ -z "$name" ] && continue
  tgz="$WORK/$name-$version.tgz"
  curl -fsSL -o "$tgz" "$REGISTRY/$name/-/$name-$version.tgz"
  got="$(sha256sum "$tgz" | cut -c1-64)"
  if [ "$got" != "$sha" ]; then
    echo "sha256 mismatch for $name@$version: $got" >&2
    exit 1
  fi
  mkdir -p "$WORK/node_modules/$name"
  tar xzf "$tgz" -C "$WORK/node_modules/$name" --strip-components=1
  LICENSES="$LICENSES
--------------------------------------------------------------------------
$name $version (npm tarball sha256 $sha)
--------------------------------------------------------------------------
$(cat "$WORK/node_modules/$name/LICENSE")
"
done <<<"$PACKAGES"

cat >"$WORK/entry.js" <<'EOF'
export * as model from 'prosemirror-model';
export * as state from 'prosemirror-state';
export * as view from 'prosemirror-view';
export * as transform from 'prosemirror-transform';
export * as commands from 'prosemirror-commands';
export * as keymap from 'prosemirror-keymap';
export * as history from 'prosemirror-history';
export * as schemaList from 'prosemirror-schema-list';
EOF

(cd "$WORK" && npm install --silent --no-audit --no-fund --no-save --prefix "$WORK/esbuild" "esbuild@$ESBUILD_VERSION" >/dev/null)
"$WORK/esbuild/node_modules/.bin/esbuild" "$WORK/entry.js" --bundle --minify \
  --format=iife --global-name=ProseMirror --target=es2019 --legal-comments=none \
  --log-level=warning --outfile="$WORK/prosemirror.min.js"

BUNDLE_SHA="$(sha256sum "$WORK/prosemirror.min.js" | cut -c1-64)"
cat >"$WORK/prosemirror.LICENSE.txt" <<EOF
ProseMirror (https://prosemirror.net), the npm releases listed below, bundled
unchanged into one file by esbuild $ESBUILD_VERSION (--bundle --minify
--format=iife --global-name=ProseMirror --target=es2019) with
scripts/rupal-ui/vendor-prosemirror.sh. prosemirror.min.js sha256
$BUNDLE_SHA.
The engine of Rupal's rich text editor (MIT License,
noted). Not taken from Drupal.
$LICENSES
EOF

if [ "$CHECK" = 1 ]; then
  cmp "$WORK/prosemirror.min.js" "$OUT_DIR/prosemirror.min.js"
  cmp "$WORK/prosemirror.LICENSE.txt" "$OUT_DIR/prosemirror.LICENSE.txt"
  echo "prosemirror.min.js is reproducible (sha256 $BUNDLE_SHA)"
else
  cp "$WORK/prosemirror.min.js" "$WORK/prosemirror.LICENSE.txt" "$OUT_DIR/"
  echo "wrote $OUT_DIR/prosemirror.min.js ($(wc -c <"$OUT_DIR/prosemirror.min.js") bytes, sha256 $BUNDLE_SHA)"
fi
