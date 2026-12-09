# The remaining 501 routes of the standard site

The writes and answers of these routes: the confirm
steps of the module pages, "Delete all content items", the static menu link forms, the block
type delete, the node access rebuild, the image style delete with and without a replacement,
`update.php/info`, the file delete form and the JSON answers (time zone, block categories, menu
parents, editor XSS filter, contextual links). Scratch site only: the scenarios install and
uninstall modules and delete content. Never run it on the shared reference DB `db`.

```sh
parity/journeys/standard-501/scratch.sh up        # standard + rupal_parity, DB s501_scratch, Host s501-scratch
# rupal serve (the drupal-themes build) on the scratch DB, for example on 127.0.0.1:8533:
#   RUPAL_HASH_SALT=<hash_salt of sites/s501-scratch/settings.php> \
#   RUPAL_DATABASE_URL=mysql://root:root@127.0.0.1:<db port>/s501_scratch target/debug/rupal \
#     --settings /home/dev/rupal-ref/web/sites/s501-scratch/settings.php \
#     serve --site-root /home/dev/rupal-ref/web --listen 127.0.0.1:8533
python3 -I parity/journeys/standard-501/journey.py http://127.0.0.1:<web port> http://127.0.0.1:8533 <out dir> [scenario ...]
parity/journeys/standard-501/scratch.sh down       # drop the database and the site folder
```

`journey.py` seeds the site once (12 articles, a file, rows of the update module's collections),
dumps it to `/tmp/rupal_s501_s0.sql` in the DB container and restores the dump into an empty
database before each side of each scenario; `S501_SKIP_SEED=1` reuses the
dump. Delete it at the end (`docker exec ddev-rupal-ref-db rm -f /tmp/rupal_s501_s0.sql`) and
delete Rupal's cache rows if the site stays (`DELETE FROM cache_<bin> WHERE serialized = 2`).
The compared rows and the masks are listed in the header of `journey.py`.

The pages in Rupal's own themes (axe A/AA on the main content, screenshots, the install and
uninstall confirm journeys through the browser) are checked on the site of
`scripts/rupal-ui/site.sh`:

```sh
AXE_CORE=<axe.min.js> node parity/journeys/standard-501/pages.js --url http://127.0.0.1:<port> --out <dir>
```
