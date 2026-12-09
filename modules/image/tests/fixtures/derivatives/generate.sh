#!/usr/bin/env bash
# Golden image style derivatives from PHP Drupal's GD toolkit.
# Run as root from the repository root: modules/image/tests/fixtures/derivatives/generate.sh
#
# 1. The sources (sources.py) go to public://img-src on the shared reference site.
# 2. Each of the site's image styles is requested for each source over HTTP (the
#    image.style_public route generates the derivative); headers are kept.
# 3. The effect cases of effects.json run through ImageStyle::createDerivative()
#    of unsaved styles (no config is written).
# 4. GD decodes every AVIF to PNG (Rust has no AVIF decoder here).
# 5. Everything created is deleted by exact path; the files directory listing and
#    the watchdog rows are compared with the baseline.
set -euo pipefail
REPO="$(cd "$(dirname "$0")/../../../../.." && pwd)"
HERE="$REPO/modules/image/tests/fixtures/derivatives"
REF="${RUPAL_REF_DIR:-/home/dev/rupal-ref}"
FILES="$REF/web/sites/default/files"
BASE="${PHP_URL:-http://rupal-ref.ddev.site}"
WORK="$(mktemp -d)"
mysql() { su - dev -c "cd $REF && ddev mysql -N -B -e \"$1\""; }
drush_mode() { su - dev -c "cd $REF && IMG_MODE=$1 ddev exec -s web 'IMG_MODE=$1 drush php:script /var/www/html/img-generate.php'"; }

for p in "$FILES/img-src" "$FILES/img-golden" "$FILES/img-src-effects.json"; do
  [ -e "$p" ] && { echo "refusing: $p exists"; exit 1; }
done
(cd "$FILES" && find . -path ./php -prune -o -print | sort) > "$WORK/before.txt"
max_wid=$(mysql "SELECT COALESCE(MAX(wid), 0) FROM watchdog")
styles_before=$(ls "$FILES/styles")

cleanup() {
  set +e
  for s in $(ls "$FILES/styles"); do
    for f in "$HERE"/src/img-*; do
      n=$(basename "$f")
      rm -f "$FILES/styles/$s/public/img-src/$n" "$FILES/styles/$s/public/img-src/$n.avif" "$FILES/styles/$s/public/img-src/$n.webp"
    done
    rmdir "$FILES/styles/$s/public/img-src" 2> /dev/null
    if ! grep -qx "$s" <<< "$styles_before"; then
      rmdir "$FILES/styles/$s/public" "$FILES/styles/$s" 2> /dev/null
    fi
  done
  for f in "$HERE"/src/img-*; do rm -f "$FILES/img-src/$(basename "$f")"; done
  rmdir "$FILES/img-src" 2> /dev/null
  rm -f "$FILES/img-src-effects.json" "$REF/img-generate.php"
  rm -rf "$FILES/img-golden"
  mysql "DELETE FROM watchdog WHERE wid > $max_wid AND (location LIKE '%img-src%' OR variables LIKE '%img-src%')"
  mysql "DELETE FROM cache_page WHERE cid LIKE '%img-src%'"
  (cd "$FILES" && find . -path ./php -prune -o -print | sort) > "$WORK/after.txt"
  if diff "$WORK/before.txt" "$WORK/after.txt"; then echo "files directory: same as before"; fi
  echo "watchdog rows after $max_wid: $(mysql "SELECT COUNT(*) FROM watchdog WHERE wid > $max_wid AND (location LIKE '%img-src%' OR variables LIKE '%img-src%')")"
  rm -rf "$WORK"
}
trap cleanup EXIT

install -d -o dev -g dev "$FILES/img-src"
install -o dev -g dev -m 664 "$HERE"/src/img-* "$FILES/img-src/"
install -o dev -g dev -m 664 "$HERE/effects.json" "$FILES/img-src-effects.json"
install -o dev -g dev "$HERE/generate.php" "$REF/img-generate.php"

drush_mode meta > "$HERE/meta.json"
drush_mode urls > "$WORK/urls.json"
rm -rf "$HERE/php"; mkdir -p "$HERE/php"
# Each derivative over HTTP: the first request generates it (Drupal), the second
# one is the file (nginx). Headers without Date, keep the rest.
python3 -I - "$WORK/urls.json" "$BASE" "$HERE/php/requests.json" "$FILES" "$HERE/php" << 'EOF'
import json, os, shutil, subprocess, sys
urls, base, out, files, dest = json.load(open(sys.argv[1])), sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5]
def get(url):
    r = subprocess.run(["curl", "--noproxy", "*", "-s", "-D", "-", "-o", "/dev/null", url], capture_output=True, text=True).stdout
    lines = [l.strip() for l in r.splitlines() if l.strip()]
    h = {}
    for l in lines[1:]:
        k, _, v = l.partition(":")
        if k.lower() not in ("date", "last-modified", "etag"):
            h[k.lower()] = v.strip()
    return {"status": int(lines[0].split()[1]), "headers": h}
res = {}
# The token checks first (the derivative does not exist yet): no itok, a wrong itok.
one = urls["thumbnail"]["img-small.png"].split("://", 1)[1].split("/", 1)[1].split("?")[0]
res["_token"] = {"missing": get(base + "/" + one), "wrong": get(base + "/" + one + "?itok=AAAAAAAA")}
for style, by_src in sorted(urls.items()):
    os.makedirs(os.path.join(dest, style), exist_ok=True)
    for src, url in sorted(by_src.items()):
        path = url.split("://", 1)[1].split("/", 1)[1]
        first = get(base + "/" + path)
        second = get(base + "/" + path)
        rel = path.split("?")[0].split("sites/default/files/", 1)[1]
        name = os.path.basename(rel)
        shutil.copyfile(os.path.join(files, rel), os.path.join(dest, style, name))
        res.setdefault(style, {})[src] = {"path": "/" + path, "first": first, "second": second, "derivative": style + "/" + name}
json.dump(res, open(out, "w"), indent=1, sort_keys=True)
EOF
# The HTTP derivatives also go to img-golden for the decode step.
install -d -o dev -g dev "$FILES/img-golden"
cp -r "$HERE/php/." "$FILES/img-golden/"
rm -f "$FILES/img-golden/requests.json"
chown -R dev:dev "$FILES/img-golden"
drush_mode effects > "$HERE/php/effects.json"
for d in "$FILES"/img-golden/*/; do
  n=$(basename "$d")
  [ -d "$HERE/php/$n" ] || mkdir -p "$HERE/php/$n"
done
drush_mode decode > /dev/null
(cd "$FILES/img-golden" && find . -type f) | while read -r f; do cp "$FILES/img-golden/$f" "$HERE/php/$f"; done
# GD's decoded AVIFs as lossless WebP (exact: keeps the RGB of transparent pixels).
python3 -I -c '
import glob, os, sys
from PIL import Image
for f in glob.glob(sys.argv[1] + "/*/*.avif.png"):
    Image.open(f).save(f[:-4] + ".webp", lossless=True, exact=True, method=6)
    os.remove(f)
' "$HERE/php"
du -sh "$HERE/php"
