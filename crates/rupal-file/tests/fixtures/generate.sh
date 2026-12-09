#!/bin/bash
# Regenerates the rupal-file fixtures from PHP Drupal 12.0.0-rc1. Run as root
# from the repository root:
#   crates/rupal-file/tests/fixtures/generate.sh
# Needs the DDEV reference site rupal-ref. The worktree is not mounted in the
# container: the script is copied to /home/dev/rupal-ref/rupal-spikes/.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
dir=/home/dev/rupal-ref/rupal-spikes
mkdir -p "$dir"
cp "$here/generate.php" "$dir/rupal-file-generate.php"
chown -R dev:dev "$dir"
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/rupal-file-generate.php -- /var/www/html/rupal-spikes/rupal-file-out.json"
cp "$dir/rupal-file-out.json" "$here/file.json"
# The CSRF part belongs to rupal-keyvalue (private_key, csrf_token).
python3 - "$here/file.json" "$here/../../../rupal-keyvalue/tests/fixtures/csrf.json" <<'PY'
import json, sys
src, dst = sys.argv[1], sys.argv[2]
d = json.load(open(src))
csrf = {"csrf": d.pop("csrf"), "private_key_length": d.pop("private_key_length")}
json.dump(d, open(src, "w"), indent=4, ensure_ascii=False)
open(src, "a").write("\n")
json.dump(csrf, open(dst, "w"), indent=4, ensure_ascii=False)
open(dst, "a").write("\n")
PY
