#!/usr/bin/env bash
# Start the PHP reference environment (Drupal 12.0.0-rc1 in DDEV) in the cloud container.
# Idempotent: run it at the start of each session. Run as root.
set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
REF=/home/dev/rupal-ref
DRUPAL_VERSION=12.0.0-rc1
DRUSH_REF=14.x-dev#880c90064b5f18265abcfa38e09be2ea1c956545
YAML_CLI_REF=4.x-dev#417a0e5fe5e9a97508b2fab6b33dd45e8a85095b
DCG_REF=4.x-dev#ee02eb9373a534ab9a426eb7c9e9b75918785694

# 1. Docker daemon.
if ! docker info >/dev/null 2>&1; then
  (dockerd >/tmp/dockerd.log 2>&1 &)
  for _ in $(seq 1 30); do docker info >/dev/null 2>&1 && break; sleep 1; done
fi
docker info >/dev/null

# 2. Non-root user for DDEV (DDEV refuses root).
id dev >/dev/null 2>&1 || useradd -m -s /bin/bash dev
getent group docker >/dev/null || groupadd docker
usermod -aG docker dev
chgrp docker /var/run/docker.sock && chmod 660 /var/run/docker.sock

# 3. DDEV from its apt repository (GitHub release downloads are blocked by the proxy).
if ! command -v ddev >/dev/null; then
  install -m 0755 -d /etc/apt/keyrings
  curl -fsSL https://pkg.ddev.com/apt/gpg.key | gpg --dearmor > /etc/apt/keyrings/ddev.gpg
  echo "deb [signed-by=/etc/apt/keyrings/ddev.gpg] https://pkg.ddev.com/apt/ * *" > /etc/apt/sources.list.d/ddev.list
  apt-get update -qq && apt-get install -y -qq ddev
fi
grep -q 'rupal-ref.ddev.site' /etc/hosts || echo '127.0.0.1 rupal-ref.ddev.site' >> /etc/hosts

# 4. Drupal code base. Composer runs on the host: containers do not trust the proxy CA.
if [ ! -f "$REF/web/core/lib/Drupal.php" ]; then
  tmp="$(mktemp -d)"
  composer create-project "drupal/recommended-project:$DRUPAL_VERSION" "$tmp/site" \
    --no-interaction --ignore-platform-req=php
  mkdir -p "$REF"
  cp -a "$tmp/site/." "$REF/"
  rm -rf "$tmp"
fi
# 4b. Drush. Drush 14.x-dev is the Drush branch with a `drush` command that runs
# on Drupal 12 (Symfony 8, Guzzle 8). Two of its dependencies have no stable release
# for Symfony 8, so they are root requirements too. Commits are pinned. Composer
# installs them with git because GitHub dist downloads are blocked; the checkouts
# belong to dev, so git needs safe.directory when Composer runs as root.
if ! grep -q "\"drush/drush\": \"$DRUSH_REF\"" "$REF/composer.json"; then
  GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=safe.directory GIT_CONFIG_VALUE_0='*' \
    composer require -d "$REF" --no-interaction --ignore-platform-req=php \
    "drush/drush:$DRUSH_REF" "grasmash/yaml-cli:$YAML_CLI_REF" \
    "chi-teck/drupal-code-generator:$DCG_REF"
fi
# MySQL TLS fix for drush sql:*; scripts/ref-install.sh removes it for SQLite sites.
if [ ! -e "$REF/web/sites/default/files/.ht.sqlite" ]; then
  install -D -m 0644 "$REPO/reference/drush.yml" "$REF/drush/drush.yml"
fi

mkdir -p "$REF/.ddev"
cp "$REPO/reference/ddev-config.yaml" "$REF/.ddev/config.yaml"
cp "$REPO/reference/ddev-extra/docker-compose.rupal.yaml" "$REF/.ddev/docker-compose.rupal.yaml"
chown -R dev:dev "$REF"

# 5. Start DDEV.
su - dev -c "cd $REF && RUPAL_REPO=$REPO ddev start -y" | tail -3
echo "Reference site: http://rupal-ref.ddev.site (use curl --noproxy '*')"
