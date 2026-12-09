#!/usr/bin/env bash
# Both sides of the journey on the scratch site of scratch.sh (it must be up):
#   run.sh <rupal binary (drupal-themes build)> <free port> <out dir>
# PHP first (baseline restored, `drush cr`), then Rupal on the restored
# baseline; then compare.py. The baseline is restored at the end.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
rupal="${1:?rupal binary}"; port="${2:?port}"; out="${3:?out dir}"
S="${RU_SITE:-ru-scratch}"
export RU_DB="${S//-/_}"
ref=/home/dev/rupal-ref
web_port="$(su - dev -c "cd $ref && ddev describe -j" 2>/dev/null | python3 -c 'import json,sys; s=json.load(sys.stdin)["raw"]["services"]["web"]["host_ports_mapping"]; print([p["host_port"] for p in s if p["exposed_port"]=="80"][0])')"
rm -rf "$out/php" "$out/rupal"
"$here/scratch.sh" restore
su - dev -c "cd $ref && ddev drush --uri=http://$S cr" > /dev/null 2>&1
JOURNEY_HOST="$S" python3 -I "$here/journey.py" "http://127.0.0.1:$web_port" "$out/php"
"$here/scratch.sh" restore
"$here/serve.sh" "$rupal" "$port" > "$out/serve.log" 2>&1 &
pid=$!
trap 'kill $pid 2>/dev/null || true; "$here/scratch.sh" restore' EXIT
for _ in $(seq 1 60); do
  curl -s --noproxy '*' -o /dev/null "http://127.0.0.1:$port/" && break
  sleep 1
done
JOURNEY_HOST="$S" python3 -I "$here/journey.py" "http://127.0.0.1:$port" "$out/rupal"
python3 -I "$here/compare.py" "$out/php" "$out/rupal"
