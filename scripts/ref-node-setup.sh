#!/usr/bin/env bash
# M2 node page setup on the PHP reference site (docs/guides/modules/node.md): creates the view display of the spike S3
# article type (body, image, tags, links) when it is missing. Idempotent.
# Run as root after reference/spikes/s3-setup.php made the article content.
set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
REF="${RUPAL_REF_DIR:-/home/dev/rupal-ref}"
cp "$REPO/reference/node-display-setup.php" "$REF/node-display-setup.php"
chown dev:dev "$REF/node-display-setup.php"
su - dev -c "cd $REF && ddev drush php:script node-display-setup.php"
rm -f "$REF/node-display-setup.php"
