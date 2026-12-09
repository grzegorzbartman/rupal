#!/usr/bin/env bash
# Prints the Drupal core numbers that the port was planned with.
# Usage: scripts/drupal-counts.sh <path-to-drupal-checkout>   (tag 12.0.0-rc1)
set -euo pipefail
root="${1:?path to Drupal checkout}"
cd "$root/core"

ext=( -name '*.php' -o -name '*.module' -o -name '*.inc' -o -name '*.install' -o -name '*.theme' -o -name '*.profile' )
loc() { find "$@" -type f \( "${ext[@]}" \) -print0 | xargs -0 cat | wc -l; }
loc_nontest() { find "$@" -type f \( "${ext[@]}" \) -not -path '*/tests/*' -print0 | xargs -0 cat | wc -l; }
nontest() { grep -v '/tests/'; }

echo "version:             $(grep -m1 'const VERSION' lib/Drupal.php | cut -d"'" -f2)"
echo "loc lib:             $(loc lib)"
echo "loc lib/Core:        $(loc lib/Drupal/Core)"
echo "loc lib/Component:   $(loc lib/Drupal/Component)"
echo "loc modules nontest: $(loc_nontest modules)"
echo "loc themes:          $(loc themes)"
echo "loc includes:        $(loc includes)"
echo "modules:             $(ls -d modules/*/ | wc -l)"
echo "recipes:             $(ls -d recipes/*/ | wc -l)"
echo "test classes:        $(find . -name '*Test.php' -path '*/tests/*' | wc -l)"
# Module tests: modules/*/tests/src/<Type>/. Core tests: tests/Drupal/<Dir>/.
count_type() { find . -name '*Test.php' \( -path "*/tests/src/$1/*" -o -path "./tests/Drupal/$2/*" \) | wc -l; }
echo "  Unit:                 $(count_type Unit Tests)"
echo "  Kernel:               $(count_type Kernel KernelTests)"
echo "  Functional:           $(count_type Functional FunctionalTests)"
echo "  FunctionalJavascript: $(count_type FunctionalJavascript FunctionalJavascriptTests)"
echo "  Build:                $(count_type Build BuildTests)"
echo "services.yml:        $(find . -name '*.services.yml' | nontest | wc -l)"
echo "routing.yml:         $(find . -name '*.routing.yml' | nontest | wc -l)"
echo "permissions.yml:     $(find . -name '*.permissions.yml' | nontest | wc -l)"
echo "libraries.yml:       $(find . -name '*.libraries.yml' | nontest | wc -l)"
echo "schema yml:          $(find . -path '*/config/schema/*.yml' | nontest | wc -l)"
echo "config/install yml:  $(find . -path '*/config/install/*.yml' | nontest | wc -l)"
echo "twig templates:      $(find . -name '*.html.twig' | nontest | wc -l)"
echo "#[Hook] uses:        $(find . -name '*.php' | nontest | xargs grep -h '#\[Hook(' | wc -l)"
echo "plugin managers:     $(find . -name '*.php' | nontest | xargs grep -l 'extends DefaultPluginManager' | wc -l)"
echo "cache bins:          $(find . -name '*.services.yml' | nontest | xargs grep -h 'name: cache.bin' | wc -l)"
echo "\\Drupal::service(:  $(find . -type f \( "${ext[@]}" \) | nontest | xargs grep -ho '\\Drupal::service(' | wc -l)"
echo "\\Drupal:: all:      $(find . -type f \( "${ext[@]}" \) | nontest | xargs grep -ho '\\Drupal::' | wc -l)"
