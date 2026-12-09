# Cron and update journey

DB rows after a cron run, an update report view or the update settings form, PHP vs Rupal, from
the same start state. Scratch site only: cron writes rows and the update module changes config.
Never run it on the shared reference DB `db`.

```sh
parity/journeys/cron/scratch.sh up                      # standard + update + rupal_parity, DB upd_scratch
python3 -I parity/journeys/cron/fixture_server.py &     # release history fixtures, port 8516
# rupal serve on the scratch DB (Host: upd-scratch), for example on 127.0.0.1:8517:
#   RUPAL_DATABASE_URL=mysql://root:root@127.0.0.1:<db port>/upd_scratch target/debug/rupal \
#     --settings /home/dev/rupal-ref/web/sites/upd-scratch/settings.php \
#     serve --site-root /home/dev/rupal-ref/web --listen 127.0.0.1:8517
JOURNEY_HOST=upd-scratch python3 -I parity/journeys/cron/journey.py <php url> http://127.0.0.1:8517 <out dir> [scenario ...]
parity/journeys/cron/scratch.sh down                    # drop the database and the site folder
```

The script dumps its start state once (`/tmp/rupal_cron_s0.sql` in the DB container) and restores
it before each side of each scenario; delete the dump at the end
(`docker exec ddev-rupal-ref-db rm -f /tmp/rupal_cron_s0.sql`). Masks and the compared tables are
listed in the header of `journey.py`.

Page parity of the update pages: `parity/scenarios-html-update/010-update.yml` with
`scripts/parity-html-admin.sh` and the scratch variables (`PHP_URL`, `SITE_URI`,
`RUPAL_PARITY_HOST`, `RUPAL_DB`, `SCENARIOS`, `RUPAL_URL`); run it once per fixture
(`drush cset update.settings fetch.url http://172.17.0.1:8516/<current|security|missing>`).

Re-run 2026-12-06 (`drupal-themes` build): 14/14 scenarios equal with `_info_file_ctime`
masked (Rupal uses the binary's change time); `journey.py` does not mask it yet (12
unmasked differences, all that key). On a fresh `scratch.sh up` the seed fails: create
`key_value_expire` and `queue` first, and delete the `user.failed_login_*` flood rows of the
seed's failed login (keyed to PHP's client IP), or every scenario with a login differs in
`flood` and `watchdog`.

Fixed 2026-12-06: `journey.py` masks `_info_file_ctime` in the stored project data and the
`update_fetch_tasks` queue items (by design: Rupal's extension definitions are in its
binary, so the "info file" change time is the binary's), creates `key_value_expire` and `queue`
with PHP's API when the scratch site has none, and deletes the seed's `user.failed_login_*`
flood rows. Run on a fresh `scratch.sh up` without manual steps: 14/14 scenarios, 0 differences.

2026-12-07: two scenarios more, `update-report-nodata` (the `noData()` message
with its links, tokens masked) and `update-manual` ("Check manually" through the no-JS batch
pages); Rupal's batch store (`key_value_expire` collection `rupal.batch`) is left out of the
rows like PHP's `batch` table. Fresh `scratch.sh up`, `drupal-themes` build: 16/16 scenarios,
0 differences.
