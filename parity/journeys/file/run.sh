#!/usr/bin/env bash
# File upload journey on both sites.
# Usage (as root): run.sh <out dir> [rupal url]
# For each side: the users_field_data rows of admin are written back first (time zone change,
# `changed`), the browser journey runs (journey.js), then the journey's files are deleted
# (rows, usage, picture rows, the file and its image style derivatives, by exact path).
# At the end: the differing row dumps, the file bytes and the masked <main> of each step.
set -euo pipefail
cd "$(dirname "$0")"
out="$1"; rupal="${2:-http://127.0.0.1:8251}"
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
  # The dumps number the journey's files (fid > max fid before) as FID1, FID2, ...
  after=$(python3 -I rows.py maxfid)
  echo "$after" > "$out/$side-after-fid.txt"
  node journey.js "$base" "$out/$side" "$after"
  python3 -I rows.py cleanup "$after" 1 > "$out/$side/cleanup.json"
done
for f in "$out"/php/rows-*.json; do
  n=$(basename "$f")
  cmp -s "$f" "$out/rupal/$n" && echo "same $n" || echo "DIFF $n"
done
for f in "$out"/php/*.main.html; do
  n=$(basename "$f")
  # The fid is in the selector and the hidden value.
  if diff -q <(sed -E 's/file-[0-9]+-filename/file-FID-filename/; s/name="user_picture\[0\]\[fids\]" value="[0-9]+"/fids="FID"/' "$f") \
             <(sed -E 's/file-[0-9]+-filename/file-FID-filename/; s/name="user_picture\[0\]\[fids\]" value="[0-9]+"/fids="FID"/' "$out/rupal/$n") > /dev/null; then
    echo "same $n"
  else
    echo "DIFF $n"
  fi
done
diff "$out/php/urls.json" "$out/rupal/urls.json" && echo "same urls.json"
echo done
