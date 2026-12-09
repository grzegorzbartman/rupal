#!/usr/bin/env bash
# User edit form journey on both sites with row dumps.
# Usage (as root): run-edit.sh <out dir> <temp uid> <temp name> <hash salt file> [rupal url]
# The users_field_data rows of admin and the temporary user are snapshotted first and written
# back before each side and at the end (a trap): admin's time zone change, the temporary user's
# new password, login and access times. Admin's password is never changed.
set -euo pipefail
cd "$(dirname "$0")"
out="$1"; temp="$2"; temp_name="$3"; salt="$4"; rupal="${5:-http://127.0.0.1:8221}"
rm -rf "$out"; mkdir -p "$out"
python3 -I rows.py users "1,$temp" > "$out/before.json"
python3 -I rows.py reset-temp "$temp" > /dev/null
python3 -I rows.py users "1,$temp" > "$out/before.json"
restore() {
  python3 -I rows.py restore "$out/before.json"
  python3 -I rows.py users "1,$temp" > "$out/after.json"
  cmp -s "$out/before.json" "$out/after.json" && echo "users rows restored" || echo "USERS ROWS DIFFER FROM THE SNAPSHOT"
}
trap restore EXIT
for side in php rupal; do
  if [ "$side" = php ]; then base=http://rupal-ref.ddev.site; else base="$rupal"; fi
  python3 -I rows.py restore "$out/before.json" > /dev/null
  wid=$(python3 -I rows.py maxwid)
  fid=$(python3 -I rows.py maxfid)
  python3 -I edit_journey.py "$base" "$out/$side" "$temp" "$temp_name" "$salt" "ureset-New-pass-9"
  python3 -I rows.py users "1,$temp" --mask-pass > "$out/$side/rows-users.json"
  python3 -I rows.py flood "$fid" > "$out/$side/rows-flood.json"
  python3 -I rows.py log "$wid" > "$out/$side/rows-log.json"
  python3 -I rows.py delete-flood "$fid" > /dev/null
done
for f in "$out"/php/*; do
  n=$(basename "$f")
  cmp -s "$f" "$out/rupal/$n" || echo "DIFF $n"
done
echo done
