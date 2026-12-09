#!/usr/bin/env bash
# Admin user creation on both sites.
# Usage (as root): run-register.sh <out dir> [rupal url]
# Each side creates the user `ureset-new`; its rows are dumped (uid, uuid and the password
# salt/hash left out) and the user is deleted by uid with all its rows (a trap too).
set -euo pipefail
cd "$(dirname "$0")"
out="$1"; rupal="${2:-http://127.0.0.1:8221}"
name=ureset-new
rm -rf "$out"; mkdir -p "$out"
cleanup() {
  uid=$(python3 -I rows.py new-user "$name" | python3 -I -c 'import json,sys; d=json.load(sys.stdin); print(d["uid"] if d else "")')
  if [ -n "$uid" ]; then python3 -I rows.py delete-user "$uid"; fi
}
trap cleanup EXIT
cleanup
for side in php rupal; do
  if [ "$side" = php ]; then base=http://rupal-ref.ddev.site; else base="$rupal"; fi
  wid=$(python3 -I rows.py maxwid)
  python3 -I register_journey.py "$base" "$out/$side" "$name"
  python3 -I rows.py new-user "$name" | python3 -I -c 'import json,sys; d=json.load(sys.stdin); d and d.pop("uid"); json.dump(d, sys.stdout, indent=1)' > "$out/$side/rows-new-user.json"
  python3 -I rows.py log "$wid" | sed -E 's#/user/[0-9]+#/user/NEW#g' > "$out/$side/rows-log.json"
  cleanup
done
for f in "$out"/php/*; do
  n=$(basename "$f")
  cmp -s "$f" "$out/rupal/$n" || echo "DIFF $n"
done
echo done
