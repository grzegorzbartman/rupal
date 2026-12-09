#!/usr/bin/env bash
# Golden data for image styles (read-only on the
# reference site). Run as root from the repository root:
#   modules/image/tests/fixtures/generate.sh
set -euo pipefail
REPO="$(cd "$(dirname "$0")/../../../.." && pwd)"
REF="${RUPAL_REF_DIR:-/home/dev/rupal-ref}"
cp "$REPO/modules/image/tests/fixtures/generate.php" "$REF/node-image-generate.php"
chown dev:dev "$REF/node-image-generate.php"
su - dev -c "cd $REF && ddev drush php:script node-image-generate.php" \
  > "$REPO/modules/image/tests/fixtures/image_styles.json"
rm -f "$REF/node-image-generate.php"
