#!/usr/bin/env bash
# Rupal's encoded AVIF derivatives against PHP's, both decoded by GD.
# Run as root from the repository root (Rust has no AVIF decoder here):
#   modules/image/tests/fixtures/derivatives/compare.sh
# The derivatives test writes Rupal's files (IMG_DERIVATIVE_OUT); they are decoded in
# public://img-cmp on the reference site, which is deleted afterwards.
set -euo pipefail
REPO="$(cd "$(dirname "$0")/../../../../.." && pwd)"
HERE="$REPO/modules/image/tests/fixtures/derivatives"
REF="${RUPAL_REF_DIR:-/home/dev/rupal-ref}"
FILES="$REF/web/sites/default/files"
WORK="$(mktemp -d)"
[ -e "$FILES/img-cmp" ] && { echo "refusing: $FILES/img-cmp exists"; exit 1; }
cleanup() { rm -rf "$FILES/img-cmp" "$WORK"; rm -f "$REF/img-generate.php"; }
trap cleanup EXIT
(cd "$REPO" && IMG_DERIVATIVE_OUT="$WORK/out" cargo test -q -p rupal-module-image --test derivatives_parity > /dev/null)
install -d -o dev -g dev "$FILES/img-cmp"
(cd "$WORK/out" && find . -name '*.avif') | while read -r f; do
  install -D -o dev -g dev -m 664 "$WORK/out/$f" "$FILES/img-cmp/$f"
done
chown -R dev:dev "$FILES/img-cmp"
install -o dev -g dev "$HERE/generate.php" "$REF/img-generate.php"
su - dev -c "cd $REF && ddev exec -s web 'IMG_MODE=decode IMG_DIR=img-cmp drush php:script /var/www/html/img-generate.php'" > /dev/null
python3 -I - "$FILES/img-cmp" "$HERE/php" << 'EOF'
import glob, math, os, sys
from PIL import Image
cmp_dir, php_dir = sys.argv[1], sys.argv[2]
rows = []
for f in sorted(glob.glob(cmp_dir + "/*/*.avif.png")):
    rel = os.path.relpath(f, cmp_dir)[:-4]
    a = Image.open(f).convert("RGBA")
    b = Image.open(os.path.join(php_dir, rel + ".webp")).convert("RGBA")
    assert a.size == b.size, rel
    se = n = 0
    for p, q in zip(a.get_flattened_data() if hasattr(a, "get_flattened_data") else a.getdata(),
                    b.get_flattened_data() if hasattr(b, "get_flattened_data") else b.getdata()):
        for c in range(3):
            d = p[c] * p[3] / 255 + 128 * (1 - p[3] / 255) - (q[c] * q[3] / 255 + 128 * (1 - q[3] / 255))
            se += d * d
        se += (p[3] - q[3]) ** 2
        n += 4
    psnr = 10 * math.log10(255 * 255 / (se / n)) if se else float("inf")
    rows.append((rel, psnr))
    print("| %s | %.1f |" % (rel, psnr))
ps = sorted(p for _, p in rows)
print("cases %d, min %.1f, median %.1f dB" % (len(ps), ps[0], ps[len(ps) // 2]))
EOF
