#!/usr/bin/env bash
# Builds the seed corpora of the fuzz targets in fuzz/corpus/<target>/ (not in
# git) from real inputs (docs/guides/fuzzing.md):
# Drupal core YAML, Twig, CSS and JS files (tmp/drupal), PHP serialized values
# from the reference database (read-only SELECT, skipped when DDEV is down),
# query strings of the parity scenarios and the committed seeds in fuzz/seeds/.
# Usage: scripts/fuzz-seed.sh [drupal source dir, default tmp/drupal]
set -euo pipefail
cd "$(dirname "$0")/.."
root=$(pwd)
drupal="${1:-$root/tmp/drupal}"
corpus="$root/fuzz/corpus"
mkdir -p "$corpus"

# The committed seeds first (small hand-made and captured inputs).
for dir in "$root"/fuzz/seeds/*/; do
  t=$(basename "$dir")
  mkdir -p "$corpus/$t"
  cp "$dir"* "$corpus/$t/" 2>/dev/null || true
done

if [ -d "$drupal/core" ]; then
  python3 -I - "$drupal" "$corpus" <<'PY'
import hashlib, os, sys
drupal, corpus = sys.argv[1], sys.argv[2]
MAX = 64 * 1024

def put(target, data, prefix=b""):
    data = prefix + data
    if not data or len(data) > MAX:
        return
    d = os.path.join(corpus, target)
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, hashlib.sha1(data).hexdigest()), "wb") as f:
        f.write(data)

limits = {"yml": 3000, "twig": 1500, "css": 800, "js": 800}
counts = dict.fromkeys(limits, 0)
for base, dirs, files in os.walk(os.path.join(drupal, "core")):
    dirs.sort()
    vendor = "/assets/vendor/" in base + "/" or "/node_modules" in base
    for name in sorted(files):
        path = os.path.join(base, name)
        if name.endswith((".yml", ".yaml")):
            kind, target = "yml", "yaml_decode"
        elif name.endswith(".html.twig"):
            kind, target = "twig", "twig_render"
        elif name.endswith(".css") and not vendor:
            kind, target = "css", "css_optimizer"
        elif name.endswith(".js") and not vendor and ".min." not in name:
            kind, target = "js", "js_minify"
        else:
            continue
        if counts[kind] >= limits[kind]:
            continue
        with open(path, "rb") as f:
            data = f.read()
        counts[kind] += 1
        put(target, data)
for name in ("sites/default/default.settings.php", "core/assets/scaffold/files/default.settings.php"):
    p = os.path.join(drupal, name)
    if os.path.exists(p):
        with open(p, "rb") as f:
            put("settings_php", f.read())
print("fuzz-seed: core files", counts)
PY
else
  echo "fuzz-seed: $drupal not found: core files skipped"
fi

# Query strings of the parity scenarios (request_params; also as multipart
# field names).
grep -rhoE "\?[^ '\"\`]+" parity/scenarios* parity/jsonapi 2>/dev/null \
  | grep -E "=" | sort -u | while read -r q; do
    printf '%s' "${q#\?}" > "$corpus/request_params/q-$(printf '%s' "$q" | sha1sum | cut -c1-16)"
  done || true

# Xss/Html/UrlHelper golden inputs (the first byte selects filter,
# filterAdmin or a short tag list in the target).
python3 -I - "$root/crates/rupal-component/tests/fixtures" "$corpus/xss_filter" <<'PY'
import hashlib, json, os, sys
src, d = sys.argv[1], sys.argv[2]
os.makedirs(d, exist_ok=True)
n = 0
def walk(v):
    if isinstance(v, dict):
        for k, x in v.items():
            if k == "in" and isinstance(x, str):
                yield x
            else:
                yield from walk(x)
    elif isinstance(v, list):
        for x in v:
            yield from walk(x)
for name in ("xss.json", "html.json", "url_helper.json"):
    with open(os.path.join(src, name)) as f:
        for i, s in enumerate(walk(json.load(f))):
            data = bytes([i % 3]) + s.encode()
            with open(os.path.join(d, hashlib.sha1(data).hexdigest()), "wb") as f2:
                f2.write(data)
            n += 1
print("fuzz-seed: xss_filter fixture inputs", n)
PY

# PHP serialized values of the reference site (read-only SELECT).
if docker ps --format '{{.Names}}' 2>/dev/null | grep -qx ddev-rupal-ref-db; then
  for sql in "SELECT HEX(data) FROM config" "SELECT HEX(value) FROM key_value"; do
    docker exec ddev-rupal-ref-db mysql -udb -pdb db -N -e "$sql" 2>/dev/null
  done | python3 -I -c '
import hashlib, os, sys
d = sys.argv[1]
os.makedirs(d, exist_ok=True)
n = 0
for i, line in enumerate(sys.stdin):
    data = bytes.fromhex(line.strip())
    if not data or len(data) > 64 * 1024:
        continue
    # The first byte selects the options (see the target): 0, 1 and 2.
    mode = bytes([i % 3])
    with open(os.path.join(d, hashlib.sha1(mode + data).hexdigest()), "wb") as f:
        f.write(mode + data)
    n += 1
print("fuzz-seed: php_unserialize rows", n)
' "$corpus/php_unserialize"
else
  echo "fuzz-seed: reference database not running: PHP serialized rows skipped"
fi

for t in "$corpus"/*/; do
  echo "fuzz-seed: $(basename "$t"): $(find "$t" -type f | wc -l) files"
done
