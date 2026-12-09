#!/usr/bin/env bash
# Writes the Layout Builder tempstore rows of the scratch database as raw files
# : <out>/<collection suffix>--<name>.ser.
#   parity/layout_builder/tempstore_dump.sh <out dir> [database]
set -euo pipefail
out="$1"
db="${2:-lb2_scratch}"
mkdir -p "$out"
docker exec ddev-rupal-ref-db mysql -uroot -proot -N --raw "$db" -e \
  "SELECT collection, name, HEX(value) FROM key_value_expire WHERE collection LIKE 'tempstore.shared.layout_builder.%' ORDER BY collection, name" 2> /dev/null |
  while IFS=$'\t' read -r collection name hex; do
    python3 -I -c 'import sys; sys.stdout.buffer.write(bytes.fromhex(sys.argv[1]))' "$hex" \
      > "$out/${collection#tempstore.shared.layout_builder.}--$name.ser"
  done
ls "$out"
