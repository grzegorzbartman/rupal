#!/bin/bash
# Regenerates the rupal-password fixtures from PHP Drupal 12.0.0-rc1 (PHP 8.5).
# Run as root from the repository root:
#   crates/rupal-password/tests/fixtures/generate.sh            # hashes + users
#   crates/rupal-password/tests/fixtures/generate.sh verify     # PHP checks Rupal hashes
# Needs the DDEV reference sites rupal-ref (MySQL), rupal-ref-postgres and
# rupal-ref-mariadb. Reads users_field_data; writes nothing to the sites.
# The worktree is not mounted in the containers: the script is copied
# to /home/dev/<site>/rupal-spikes/.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"

copy() {
  local site="$1" dir="/home/dev/$1/rupal-spikes"
  mkdir -p "$dir"
  cp "$here/passwords.php" "$dir/rupal-pw-passwords.php"
  chown -R dev:dev "$dir"
}

if [ "${1:-}" = verify ]; then
  # rupal-hashes-in.json: written by
  #   RUPAL_WRITE_HASHES=<path> cargo test -p rupal-password --test fixtures write_rupal_hashes -- --ignored
  copy rupal-ref
  cp "$here/rupal-hashes-in.json" /home/dev/rupal-ref/rupal-spikes/rupal-hashes-in.json
  chown dev:dev /home/dev/rupal-ref/rupal-spikes/rupal-hashes-in.json
  su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/rupal-pw-passwords.php -- /var/www/html/rupal-spikes/rupal-pw-verify.json /var/www/html/rupal-spikes/rupal-hashes-in.json"
  cp /home/dev/rupal-ref/rupal-spikes/rupal-pw-verify.json "$here/rupal-hashes-php.json"
  rm -f "$here/rupal-hashes-in.json"
  exit 0
fi

run() {
  local site="$1" name="$2"
  copy "$site"
  su - dev -c "cd ~/$site && ddev drush php:script rupal-spikes/rupal-pw-passwords.php -- /var/www/html/rupal-spikes/rupal-pw-out.json"
  cp "/home/dev/$site/rupal-spikes/rupal-pw-out.json" "$here/$name"
}

run rupal-ref passwords.json
run rupal-ref-postgres pgsql.json
run rupal-ref-mariadb mariadb.json
# Only the users of the other sites are kept (the hash cases are random).
for f in pgsql mariadb; do
  python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); json.dump({"site": d["site"], "users": d["users"]}, open(sys.argv[2], "w"), indent=2, ensure_ascii=False); open(sys.argv[2], "a").write("\n")' "$here/$f.json" "$here/users-$f.json"
  rm "$here/$f.json"
done
