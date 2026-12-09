#!/usr/bin/env bash
# Golden data for the filter plugins and text formats (read-only on the
# reference site). Run as root from the repository root:
#   modules/filter/tests/fixtures/generate.sh
set -euo pipefail
REPO="$(cd "$(dirname "$0")/../../../.." && pwd)"
REF="${RUPAL_REF_DIR:-/home/dev/rupal-ref}"
cp "$REPO/modules/filter/tests/fixtures/generate.php" "$REF/node-filter-generate.php"
chown dev:dev "$REF/node-filter-generate.php"
su - dev -c "cd $REF && ddev drush php:script node-filter-generate.php" \
  > "$REPO/modules/filter/tests/fixtures/filters.json"
rm -f "$REF/node-filter-generate.php"
python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); print(len(d["filters"]), "filter cases,", len(d["formats"]), "format cases")' \
  "$REPO/modules/filter/tests/fixtures/filters.json"
