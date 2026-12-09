#!/usr/bin/env bash
# Smoke test of a Rupal container image (docs/guides/release.md).
#
#   scripts/release-image-smoke.sh <image> [<expected version line>]
#
# `--version`, a non-root user, no Drupal files in the image, then (the
# release build reads no Drupal file), for `minimal` and `standard`: `site:install` into SQLite
# on a volume (no docroot mounted), `rupal serve`, HTTP 200 for /user/login (the first request of
# the new site, on Rupal's themes) and for its first stylesheet, 404 for a Drupal core asset
# (`/core/misc/drupal.js`), then the HTTP steps of `scripts/standalone-smoke.py` (form login,
# admin pages, for standard an article through /node/add/article, saved and viewed, logout).
# Needs curl and python3. Removes its containers and volumes.
set -euo pipefail
image="${1:?usage: scripts/release-image-smoke.sh <image> [<expected version line>]}"
expect="${2:-}"
tag="rupal-smoke-$$"
fail() { echo "release-image-smoke: FAIL: $*" >&2; exit 1; }
names=()
cleanup() {
  for n in "${names[@]}"; do
    docker rm -f -v "$n" >/dev/null 2>&1 || true
    docker volume rm "$n-data" >/dev/null 2>&1 || true
  done
}
trap cleanup EXIT

line=$(docker run --rm "$image" --version)
echo "version : $line"
case "$line" in "rupal "*" (Drupal core "*")") ;; *) fail "unexpected --version: $line" ;; esac
[ -z "$expect" ] || [ "$line" = "$expect" ] || fail "--version is \`$line\`, expected \`$expect\`"

user=$(docker image inspect --format '{{.Config.User}}' "$image")
echo "user    : $user"
case "$user" in ""|root|root:*|0|0:*) fail "the image runs as root" ;; esac

# No Drupal files in the image.
cid=$(docker create "$image")
files=$(docker export "$cid" | tar -t | grep -cE '^opt/rupal/web/.|(^|/)core/lib/Drupal\.php$' || true)
docker rm "$cid" >/dev/null
echo "Drupal files in the image: $files"
[ "$files" = 0 ] || fail "the image contains Drupal files"

here=$(cd "$(dirname "$0")" && pwd)
salt=$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')
pass=$(head -c 12 /dev/urandom | od -An -tx1 | tr -d ' \n')
for profile in minimal standard; do
  name="$tag-$profile"
  names+=("$name")
  echo "--- $profile"
  docker volume create "$name-data" >/dev/null
  mounts=(-v "$name-data:/var/lib/rupal")
  docker run --rm -e "RUPAL_HASH_SALT=$salt" "${mounts[@]}" "$image" \
    site:install "$profile" --account-pass "$pass" | tail -1

  docker run -d --name "$name" -e "RUPAL_HASH_SALT=$salt" "${mounts[@]}" -p 127.0.0.1::8080 "$image" >/dev/null
  port=$(docker port "$name" 8080/tcp | head -1 | sed 's/.*://')
  base="http://127.0.0.1:$port"
  code=000
  for _ in $(seq 1 60); do
    code=$(curl -s --noproxy '*' -o /dev/null -w '%{http_code}' "$base/user/login" || true)
    [ "$code" = 000 ] || break
    sleep 1
  done
  docker logs "$name" 2>&1 | head -5
  echo "GET /user/login (first request): $code"
  [ "$code" = 200 ] || fail "$profile: /user/login answered $code"
  page=$(curl -s --noproxy '*' "$base/user/login")
  printf '%s' "$page" | grep -q '<title>Log in | ' || fail "$profile: no login page title"
  css=$(printf '%s' "$page" | grep -o '<link rel="stylesheet"[^>]*href="[^"]*"' | head -1 | sed 's/.*href="//; s/"$//; s/&amp;/\&/g')
  [ -n "$css" ] || fail "$profile: no stylesheet on the login page"
  c=$(curl -s --noproxy '*' -o /dev/null -w '%{http_code}' "$base$css")
  echo "GET $css: $c"
  [ "$c" = 200 ] || fail "$profile: the stylesheet answered $c"
  asset=$(curl -s --noproxy '*' -o /dev/null -w '%{http_code}' "$base/core/misc/drupal.js")
  echo "GET /core/misc/drupal.js: $asset"
  [ "$asset" = 404 ] || fail "$profile: a Drupal core asset answered $asset (expected 404: no Drupal files)"
  # The HTTP steps of the standalone check: form login, admin pages in rupal_admin,
  # (standard) the content types and an article through /node/add/article, its page, logout.
  if ! python3 "$here/standalone-smoke.py" "$base" "$profile" "$pass"; then
    docker logs "$name" 2>&1 | tail -20 >&2
    fail "$profile: HTTP steps failed (scripts/standalone-smoke.py)"
  fi
done
echo "release-image-smoke: OK ($image)"
