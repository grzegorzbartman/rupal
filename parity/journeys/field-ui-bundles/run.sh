#!/usr/bin/env bash
# Runs the journey on PHP or Rupal (README).
#   run.sh php <out dir>                  reset fui_scratch from fui_base, run PHP
#   run.sh rupal <out dir> <rupal> <port> copy fui_base to fui_rupal, serve, run, compare
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
side=${1:?php|rupal}
out=${2:?out dir}
mkdir -p "$out"
export JOURNEY_HOST=${FUI_SITE:-fui-scratch}
# The databases of scratch.sh (FUI_SITE / FUI_COPY select other scratch sites).
db=${JOURNEY_HOST//-/_}
copy=${FUI_COPY:-fui_rupal}
web_port=$(su - dev -c "cd ~/rupal-ref && ddev describe -j" 2>/dev/null | python3 -c 'import json,sys; m=json.load(sys.stdin)["raw"]["services"]["web"]["host_ports_mapping"]; print([p["host_port"] for p in m if p["exposed_port"] == "80"][0])')
case "$side" in
  php)
    "$here/scratch.sh" reset
    rm -f "$out"/php-*
    python3 -I -B "$here/journey.py" "http://127.0.0.1:$web_port" php "$db" "$out"
    ;;
  rupal)
    bin=${3:?rupal binary}
    port=${4:?port}
    "$here/scratch.sh" copy
    pkill -f "$bin --settings .* serve .*:$port" 2>/dev/null || true
    "$here/serve.sh" "$bin" "$port" > "$out/serve.log" 2>&1 &
    pid=$!
    trap 'kill $pid 2>/dev/null || true' EXIT
    for _ in $(seq 1 60); do
      curl -s --noproxy '*' -o /dev/null "http://127.0.0.1:$port/user/login" && break
      sleep 1
    done
    rm -f "$out"/rupal-*
    python3 -I -B "$here/journey.py" "http://127.0.0.1:$port" rupal "$copy" "$out" || true
    python3 -I -B "$here/compare.py" "$out"
    ;;
esac
