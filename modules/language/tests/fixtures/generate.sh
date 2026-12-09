#!/usr/bin/env bash
# Golden URL generation data of the lang-scratch site.
# Run as root from the repository root. Needs the scratch site of
# parity/language/setup.php (never rupal-ref).
set -euo pipefail
cd "$(dirname "$0")/../../../.."
REF="${RUPAL_REF_DIR:-/home/dev/rupal-ref}"
cp modules/language/tests/fixtures/generate.php "$REF/lang-url-generate.php"
chown dev:dev "$REF/lang-url-generate.php"
su - dev -c "cd $REF && ddev drush --uri=http://lang-scratch php:script lang-url-generate.php" \
  > modules/language/tests/fixtures/url_generation.json
rm -f "$REF/lang-url-generate.php"
python3 -c "import json,sys; d=json.load(open('modules/language/tests/fixtures/url_generation.json')); print(len(d['routes']), 'routes', len(d['cases']), 'cases')"
