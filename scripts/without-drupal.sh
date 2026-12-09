#!/usr/bin/env bash
# Runs a command where no Drupal file and no reference site is reachable
# (docs/guides/independence.md section 10).
#
#   scripts/without-drupal.sh <command> [args...]
#
# In a private mount and network namespace (`unshare`; as root, or as a user
# where user namespaces are allowed):
# - every `tmp/drupal` in the folders from the repository, the current folder and
#   each folder of RUPAL_WITHOUT_DRUPAL_ALSO (space-separated) up to `/`, and the
#   reference site docroots `/home/dev/rupal-ref*/web`, are covered by an empty
#   read-only tmpfs;
# - the network is the loopback interface only (no reference site, no
#   database server, no crates.io: cargo runs with CARGO_NET_OFFLINE=true, so
#   fetch the dependencies first, for example with `cargo fetch --locked`);
# - every `RUPAL_*` variable is unset, then RUPAL_ORACLE=off (the oracle tier of
#   rupal-test-support skips) unless RUPAL_ORACLE is given; RUPAL_ORACLE_SKIP_LOG
#   is kept.
# Nothing outside the namespace changes; other processes still see tmp/drupal.
set -euo pipefail
[ $# -gt 0 ] || { echo "usage: scripts/without-drupal.sh <command> [args...]" >&2; exit 2; }
self="$(cd "$(dirname "$0")" && pwd)/$(basename "$0")"
repo="$(cd "$(dirname "$0")/.." && pwd)"

if [ "${RUPAL_WITHOUT_DRUPAL_INNER:-}" != 1 ]; then
  command -v unshare >/dev/null || { echo "without-drupal: unshare (util-linux) is missing" >&2; exit 1; }
  flags=(--mount --propagation private --net)
  [ "$(id -u)" = 0 ] || flags=(--user --map-root-user "${flags[@]}")
  oracle="${RUPAL_ORACLE:-off}"
  exec env RUPAL_WITHOUT_DRUPAL_INNER=1 RUPAL_WITHOUT_DRUPAL_ORACLE="$oracle" \
    unshare "${flags[@]}" "$self" "$@"
fi

# Inside the namespaces. The loopback interface starts down in a new network
# namespace; tests bind 127.0.0.1.
python3 - <<'PY'
import fcntl, socket, struct
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
ifr = struct.pack('16sH14x', b'lo', 0)
flags = struct.unpack('16sH14x', fcntl.ioctl(s, 0x8913, ifr))[1]  # SIOCGIFFLAGS
fcntl.ioctl(s, 0x8914, struct.pack('16sH14x', b'lo', flags | 0x1))  # SIOCSIFFLAGS, IFF_UP
PY

hidden=()
hide() {
  local h
  for h in "${hidden[@]}"; do [ "$h" = "$1" ] && return 0; done
  mount -t tmpfs -o ro,size=4k,mode=0555 rupal-without-drupal "$1"
  hidden+=("$1")
}
# shellcheck disable=SC2086 # a space-separated list
for start in "$repo" "$PWD" ${RUPAL_WITHOUT_DRUPAL_ALSO:-}; do
  d="$(cd "$start" 2>/dev/null && pwd)" || continue
  while :; do
    [ -d "$d/tmp/drupal" ] && hide "$d/tmp/drupal"
    [ "$d" = / ] && break
    d="$(dirname "$d")"
  done
done
for d in /home/dev/rupal-ref*/web; do
  [ -d "$d" ] && hide "$d"
done

oracle="$RUPAL_WITHOUT_DRUPAL_ORACLE"
while IFS= read -r v; do
  case "$v" in RUPAL_ORACLE_SKIP_LOG) ;; *) unset "$v" ;; esac
done < <(compgen -e | grep '^RUPAL_' || true)
export RUPAL_ORACLE="$oracle" CARGO_NET_OFFLINE=true
echo "without-drupal: hidden ${#hidden[@]} folder(s): ${hidden[*]:-none}; network: loopback only; RUPAL_ORACLE=$RUPAL_ORACLE" >&2
exec "$@"
