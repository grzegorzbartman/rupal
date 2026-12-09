#!/usr/bin/env bash
# One-time login and password request journeys on both sites, with row dumps.
# Usage (as root): run-reset.sh <out dir> <temp uid> <temp name> <hash salt file> [rupal url]
# The temporary user must exist (README.md); its login and access are reset to 0 before each
# side. system.mail is test_mail_collector during the run and restored by a trap. The flood rows
# of the password requests are dumped and then deleted (by fid). Prints the files that differ.
set -euo pipefail
cd "$(dirname "$0")"
out="$1"; temp="$2"; temp_name="$3"; salt="$4"; rupal="${5:-http://127.0.0.1:8221}"
drush() { su - dev -c "cd ~/rupal-ref && ddev drush $*"; }
before=$(drush cget system.mail interface.default --format=json | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["system.mail:interface.default"])')
[ -n "$before" ] || { echo "cannot read system.mail:interface.default" >&2; exit 1; }
restore() {
  drush cset -y system.mail interface.default "$before" > /dev/null 2>&1 || true
  echo "restored system.mail:interface.default = $(drush cget system.mail interface.default --format=json | tr -d '\n ')"
}
trap restore EXIT
drush cset -y system.mail interface.default test_mail_collector > /dev/null 2>&1
rm -rf "$out"; mkdir -p "$out"
for side in php rupal; do
  if [ "$side" = php ]; then base=http://rupal-ref.ddev.site; else base="$rupal"; fi
  python3 -I rows.py reset-temp "$temp" > /dev/null
  wid=$(python3 -I rows.py maxwid)
  fid=$(python3 -I rows.py maxfid)
  python3 -I reset_journey.py "$base" "$out/$side" "$temp" "$salt"
  python3 -I password_mail.py "$base" "$out/$side" "$temp_name"
  python3 -I rows.py users "1,$temp" > "$out/$side/rows-users.json"
  python3 -I rows.py flood "$fid" > "$out/$side/rows-flood.json"
  python3 -I rows.py log "$wid" > "$out/$side/rows-log.json"
  python3 -I rows.py delete-flood "$fid" > /dev/null
done
for f in "$out"/php/*; do
  n=$(basename "$f")
  [ "$n" = cookies.txt ] && continue
  cmp -s "$f" "$out/rupal/$n" || echo "DIFF $n"
done
echo done
