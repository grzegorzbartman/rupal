#!/usr/bin/env bash
# Regenerate the golden fixtures of rupal-yaml with PHP Drupal 12.0.0-rc1 (Symfony YAML 8.2).
# Run as root on the host. The DDEV sites must run (scripts/env-up.sh, scripts/ref-extra-db.sh postgres:18).
# The worktree is not mounted in the container: copy the script to the DDEV project.
#
# Outputs (in this folder):
#   cex-mysql/*.yml, cex-postgres/*.yml   config:export of the reference sites
#   cex-mysql.json, cex-postgres.json     serialize(Yaml::decode()) and Yaml::encode() of each file
#   core-yml.json.gz                      the same for all non-test *.yml files of core/
#   tricky.json                           PHP values and Yaml::encode() of each
#   docs.json                             YAML documents (parser edge cases) and Yaml::decode() of each
#   mutations.json.gz                     seeded random edits of those documents, Yaml::decode() or the error
#   random.json.gz                        3000 seeded random values, Yaml::encode() and decode of that
# Optional: generate.sh --with-tests also writes core-tests-yml.json.gz (test *.yml files, not committed).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
with_tests=0
[ "${1:-}" = "--with-tests" ] && with_tests=1

run_site() { # <site dir> <command>
  su - dev -c "cd ~/$1 && $2"
}

for site in rupal-ref:mysql rupal-ref-postgres:postgres; do
  dir="${site%%:*}"; name="${site##*:}"
  work="/home/dev/$dir/rupal-spikes/yaml"
  rm -rf "$work"; mkdir -p "$work"; cp "$here/generate.php" "$work/"; chown -R dev:dev "/home/dev/$dir/rupal-spikes"
  run_site "$dir" "ddev drush config:export -y --destination=/var/www/html/rupal-spikes/yaml/cex >/dev/null 2>&1"
  (cd "$work/cex" && find . -name '*.yml' | sed 's|^\./||' | LC_ALL=C sort) > "$work/cex.txt"
  chown dev:dev "$work/cex.txt"
  run_site "$dir" "ddev exec php rupal-spikes/yaml/generate.php files rupal-spikes/yaml/cex rupal-spikes/yaml/cex.txt rupal-spikes/yaml/cex.json"
  rm -rf "$here/cex-$name"; cp -r "$work/cex" "$here/cex-$name"; cp "$work/cex.json" "$here/cex-$name.json"
done

work=/home/dev/rupal-ref/rupal-spikes/yaml
core=/home/dev/rupal-ref/web/core
(cd "$core" && find . -name '*.yml' -not -path '*/tests/*' -not -path '*/node_modules/*' | sed 's|^\./||' | LC_ALL=C sort) > "$work/core.txt"
(cd "$core" && find . -name '*.yml' -path '*/tests/*' | sed 's|^\./||' | LC_ALL=C sort) > "$work/core-tests.txt"
chown dev:dev "$work"/*.txt
run_site rupal-ref "ddev exec php rupal-spikes/yaml/generate.php files web/core rupal-spikes/yaml/core.txt rupal-spikes/yaml/core.json"
gzip -9 -n -c "$work/core.json" > "$here/core-yml.json.gz"
if [ "$with_tests" = 1 ]; then
  run_site rupal-ref "ddev exec php rupal-spikes/yaml/generate.php files web/core rupal-spikes/yaml/core-tests.txt rupal-spikes/yaml/core-tests.json"
  gzip -9 -n -c "$work/core-tests.json" > "$here/core-tests-yml.json.gz"
fi
run_site rupal-ref "ddev exec php rupal-spikes/yaml/generate.php tricky rupal-spikes/yaml/tricky.json"
cp "$work/tricky.json" "$here/tricky.json"
run_site rupal-ref "ddev exec php rupal-spikes/yaml/generate.php docs rupal-spikes/yaml/docs.json"
cp "$work/docs.json" "$here/docs.json"
run_site rupal-ref "ddev exec php rupal-spikes/yaml/generate.php mutations rupal-spikes/yaml/mutations.json"
gzip -9 -n -c "$work/mutations.json" > "$here/mutations.json.gz"
run_site rupal-ref "ddev exec php rupal-spikes/yaml/generate.php random rupal-spikes/yaml/random.json"
gzip -9 -n -c "$work/random.json" > "$here/random.json.gz"
echo "generate.sh: done"
