#!/usr/bin/env bash
# Regenerates the rupal-form golden fixtures from PHP Drupal 12.0.0-rc1
# (DDEV reference site). Run as root from the repo root.
# The PHP script rolls back every database write it makes.
#
# Outputs (in this folder): element_info.json, forms.json, and drupal/ (copies
# of the templates of the form theme hooks under default_admin).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ref=/home/dev/rupal-ref
work="$ref/rupal-spikes/form-fixtures"
rm -rf "$work"; mkdir -p "$work/out"
cp "$here/generate.php" "$work/"
chown -R dev:dev "$work"
su - dev -c "cd $ref && ddev drush php:script rupal-spikes/form-fixtures/generate.php -- /var/www/html/rupal-spikes/form-fixtures/out"
for f in element_info forms; do
  test -s "$work/out/$f.json"
  cp "$work/out/$f.json" "$here/$f.json"
done
rm -rf "$here/drupal"
python3 -c 'import json,sys; print("\n".join(json.load(open(sys.argv[1]))["templates"]))' "$here/forms.json" |
while read -r t; do
  mkdir -p "$here/drupal/$(dirname "$t")"
  cp "$ref/web/$t" "$here/drupal/$t"
done
