#!/usr/bin/env bash
# The datetime_range journey on PHP and Rupal. Scratch
# databases only (never the shared `db`). Run as root.
#
#   run.sh php <out>                  PHP: `standard` + `pm:install datetime_range` into
#                                     pm_drange_php (site pm-drange-php, Host header), journey
#   run.sh rupal <out> <rupal> <port> Rupal (default build, Rupal's themes): `site:install
#                                     standard` + `pm:install datetime_range` into pm_drange_rj
#                                     on the DDEV MySQL, `rupal serve`, journey, compare.py
#   run.sh cleanup                    drops both databases and the PHP site folder
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
fixtures="$here/../../../crates/rupal-installer/tests/fixtures"
ref=/home/dev/rupal-ref
sql() { docker exec ddev-rupal-ref-db mysql -uroot -proot -e "$1" 2>/dev/null; }
case "${1:?php|rupal|cleanup}" in
  php)
    out="${2:?out dir}"
    mkdir -p "$out"
    PM_OUT="$out" "$fixtures/pm_datetime_range.sh" golden > /dev/null
    web="$(docker port ddev-rupal-ref-web 80/tcp | head -1 | sed 's/.*://')"
    JOURNEY_HOST=pm-drange-php python3 -I -B "$here/journey.py" "http://127.0.0.1:$web" php \
      pm_drange_php "$out"
    ;;
  rupal)
    out="${2:?out dir}"
    bin="$(readlink -f "${3:?rupal binary}")"
    port="${4:?port}"
    db_port="$(docker port ddev-rupal-ref-db 3306 | head -1 | sed 's/.*://')"
    work="$(mktemp -d)"
    sql "DROP DATABASE IF EXISTS pm_drange_rj; CREATE DATABASE pm_drange_rj"
    mkdir -p "$work/files" "$work/private" "$work/tmp"
    cat > "$work/settings.toml" <<EOF
hash_salt = "rupal-datetime-range-journey-salt-0123456789"
file_public_path = "$work/files"
file_private_path = "$work/private"
file_temp_path = "$work/tmp"
EOF
    export RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:$db_port/pm_drange_rj"
    cd "$work"
    env -u RUPAL_HASH_SALT "$bin" --settings settings.toml site:install standard --db-url "$RUPAL_DATABASE_URL" \
      --account-pass admin --site-name Rupal > /dev/null
    env -u RUPAL_HASH_SALT "$bin" --settings settings.toml pm:install datetime_range -y > /dev/null
    env -u RUPAL_HASH_SALT "$bin" --settings settings.toml serve \
      --listen "127.0.0.1:$port" > "$out/rupal-serve.log" 2>&1 &
    pid=$!
    trap 'kill $pid 2>/dev/null || true' EXIT
    for _ in $(seq 1 60); do
      curl -s --noproxy '*' -o /dev/null "http://127.0.0.1:$port/" && break
      sleep 1
    done
    python3 -I -B "$here/journey.py" "http://127.0.0.1:$port" rupal pm_drange_rj "$out"
    python3 -I -B "$here/compare.py" "$out"
    ;;
  cleanup)
    "$fixtures/pm_datetime_range.sh" cleanup
    sql "DROP DATABASE IF EXISTS pm_drange_rj"
    ;;
esac
