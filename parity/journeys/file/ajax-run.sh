#!/usr/bin/env bash
# AJAX upload journey on both sites.
# Usage (as root): ajax-run.sh <out dir> [rupal url]
# For each side: admin's users_field_data row is written back first, the browser journey runs
# with JavaScript on (ajax.js), then the journey's files are deleted (rows, usage, picture rows,
# the file and its image style derivatives, by exact path). Then ajax_compare.py.
set -euo pipefail
cd "$(dirname "$0")"
out="$1"; rupal="${2:-http://127.0.0.1:8261}"
rm -rf "$out"; mkdir -p "$out"
python3 -I ../user/rows.py users 1 > "$out/users-before.json"
python3 -I rows.py counts > "$out/counts-before.json"
restore() {
  python3 -I ../user/rows.py restore "$out/users-before.json" > /dev/null
  python3 -I rows.py counts > "$out/counts-after.json"
  echo "counts before/after:"; paste "$out/counts-before.json" "$out/counts-after.json" | grep -v '^[{}]' || true
}
trap restore EXIT
for side in php rupal; do
  if [ "$side" = php ]; then base=http://rupal-ref.ddev.site; else base="$rupal"; fi
  python3 -I ../user/rows.py restore "$out/users-before.json" > /dev/null
  after=$(python3 -I rows.py maxfid)
  node ajax.js "$base" "$out/$side" "$after" || echo "journey failed on $side"
  python3 -I rows.py cleanup "$after" 1 > "$out/$side/cleanup.json"
done
python3 -I ajax_compare.py "$out/php" "$out/rupal"
