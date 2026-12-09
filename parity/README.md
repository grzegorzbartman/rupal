# Parity harness

The harness runs the same HTTP scenarios against PHP Drupal 12.0.0-rc1 and Rupal,
normalizes the responses and compares them.

## Use

```bash
scripts/env-up.sh                 # start the PHP reference site
scripts/ref-parity-setup.sh       # enable the fixed clock module (rupal_parity)
cargo build -p rupal-parity
target/debug/rupal-parity capture --base-url http://rupal-ref.ddev.site --out /tmp/php
target/debug/rupal-parity compare parity/snapshots/php /tmp/php
```

- `parity/scenarios/*.yml`: scenarios. `user: anonymous` or `user: admin` (password `admin`).
- `parity/snapshots/php/`: normalized PHP snapshots (golden). Capture them again after a reinstall.
- `parity/allowed-differences.yml`: accepted differences, each with a reason.

## Rules

- The harness requests each URL once before it captures (warm-up). Drupal renders blocks as
  BigPipe placeholders on a cold render cache.
- The PHP site uses a fixed clock: `$settings['rupal_parity_clock']` and module `rupal_parity`
  (`reference/modules/rupal_parity`). Rupal must support the same setting.
- Normalization masks: form build IDs, form tokens, CSRF tokens in URLs, theme tokens,
  permission hashes, Views DOM IDs, relative times, aggregated asset hashes, cache-busting
  query strings. It decodes and sorts `ajaxPageState.libraries`.
- Full captures support `GET` requests only. Admin scenarios log in with the login form and log
  out with the logout confirm form at the end, so no `sessions` row stays on the site.

## Status-only compare (HTTP layer)

```bash
target/debug/rupal-parity capture --status-only --base-url http://rupal-ref.ddev.site \
  --scenarios parity/scenarios --scenarios parity/scenarios-status --out /tmp/php
target/debug/rupal-parity capture --status-only --login rupal-debug --base-url http://127.0.0.1:8088 \
  --scenarios parity/scenarios --scenarios parity/scenarios-status --out /tmp/rupal
target/debug/rupal-parity compare --status-only /tmp/php /tmp/rupal
```

Or `scripts/parity-status.sh`. Compares status and `Allow` per request; Rupal's 501 with
`X-Rupal-Not-Implemented` counts as "not implemented". `parity/scenarios-status/` holds requests
for any method (`DELETE /x`, `OPTIONS /x`); they are not used for HTML snapshots. See
docs/guides/http.md.

## Full HTML pages

`scripts/parity-html.sh` captures `parity/scenarios-html` on PHP and on Rupal with CSS/JS
aggregation on, compares the normalized HTML, then `scripts/parity-assets.py` compares the asset
URLs and aggregate bodies byte for byte (`PARITY_NO_AGG=1`: aggregation off on PHP during
the capture). See docs/guides/page.md.

Next: POST forms, database row comparison, Playwright journeys.
