#!/usr/bin/env bash
# Evaluates the PHP sections (--DATA--, --CONFIG--, --CONDITION--) of the Twig
# 3.31.1 integration fixtures in the DDEV reference site (PHP 8.5) and writes
# twig-3.31.1/Fixtures/**/<name>.test.json. Run as root from the repository root:
#   crates/rupal-twig/tests/conformance/generate.sh
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
spike=/home/dev/rupal-ref/rupal-spikes/twig-conformance
rm -rf "$spike"
mkdir -p "$spike/out"
cp "$here/data.php" "$spike/"
chown -R dev:dev "$spike"
# The fixtures are the ones of the installed twig/twig package (vendor), which
# are byte-identical to twig-3.31.1/Fixtures (checked below).
diff -r -q -x '*.json' -x 'errors' "$here/twig-3.31.1/Fixtures" /home/dev/rupal-ref/vendor/twig/twig/tests/Fixtures \
  | grep -v '^Only in /home/dev' || true
su - dev -c "cd ~/rupal-ref && ddev exec php rupal-spikes/twig-conformance/data.php vendor/twig/twig/tests/Fixtures rupal-spikes/twig-conformance/out"
(cd "$spike/out" && find . -name '*.json' -print0 | while IFS= read -r -d '' f; do
  mkdir -p "$here/twig-3.31.1/Fixtures/$(dirname "$f")"
  cp "$f" "$here/twig-3.31.1/Fixtures/$f"
done)
# EXCEPTION fixtures that fail only because of strict_variables (Drupal: off),
# with their output when the option is off.
cp "$here/strict_off.php" "$spike/"
chown -R dev:dev "$spike"
su - dev -c "cd ~/rupal-ref && ddev exec php rupal-spikes/twig-conformance/strict_off.php vendor/twig/twig/tests/Fixtures rupal-spikes/twig-conformance/strict_variables_off.json"
cp "$spike/strict_variables_off.json" "$here/strict_variables_off.json"
echo "done"
