#!/usr/bin/env bash
# Prepare the PHP reference site for the parity harness. Run as root.
# - Copy and enable the rupal_parity module (fixed clock).
# - Set $settings['rupal_parity_clock'] (default 1767225600 = 2026-01-01 00:00:00 UTC).
set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
REF="${RUPAL_REF_DIR:-/home/dev/rupal-ref}"
CLOCK="${RUPAL_PARITY_CLOCK:-1767225600}"
mkdir -p "$REF/web/modules/custom"
rm -rf "$REF/web/modules/custom/rupal_parity"
cp -r "$REPO/reference/modules/rupal_parity" "$REF/web/modules/custom/"
S="$REF/web/sites/default/settings.php"
chmod u+w "$REF/web/sites/default" "$S"
sed -i '/rupal_parity_clock/d' "$S"
echo "\$settings['rupal_parity_clock'] = $CLOCK;" >> "$S"
chown -R dev:dev "$REF/web/modules/custom" "$S"
su - dev -c "cd $REF && ddev exec php /mnt/rupal/reference/enable-parity.php"
