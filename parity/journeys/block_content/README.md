# Content block journey

Guide: `docs/guides/modules/block_content.md`. Runs on a sites-subdir scratch site of the
`standard` profile, never on the shared reference site.

```sh
# Once: the scratch site and a dump of its fresh state.
su - dev -c "cd ~/rupal-ref && ddev drush site:install standard --sites-subdir=bc-scratch \
  --db-url=mysql://root:root@db/bc_scratch --db-su=root --db-su-pw=root \
  --account-name=admin --account-pass=admin --site-name=RupalRef -y"
echo "\$settings['file_public_path'] = 'sites/bc-scratch/files';" >> ~dev/rupal-ref/web/sites/bc-scratch/settings.php
docker exec ddev-rupal-ref-db mysqldump -uroot -proot bc_scratch > base.sql

# PHP (the web container port: docker port ddev-rupal-ref-web 80/tcp).
export JOURNEY_HOST=bc-scratch JOURNEY_DRUSH_URI=http://bc-scratch
python3 -I journey.py http://127.0.0.1:<web port> php.json

# Rupal: restore the dump, `drush cr` (APCu), then rupal serve.
docker exec -i ddev-rupal-ref-db mysql -uroot -proot bc_scratch < base.sql
su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://bc-scratch cr"
RUPAL_DATABASE_URL=mysql://root:root@127.0.0.1:<db port>/bc_scratch target/debug/rupal \
  --settings ~dev/rupal-ref/web/sites/bc-scratch/settings.php \
  serve --site-root ~dev/rupal-ref/web --listen 127.0.0.1:8401
python3 -I journey.py http://127.0.0.1:8401 rupal.json
python3 -I compare.py php.json rupal.json
```

`BC_FRONT_DIR=<dir>` keeps the anonymous front page of each step (`front-<step>.html`) for a
full-page comparison.

Steps: `/block/add?theme=default_admin&region=content` (one block type: a redirect to
`/block/add/basic` with the query), create "BC Journey" ("Save and configure"), place it with
the block form (defaults), edit (new info and body, no new revision), delete (the placed
block goes too). Each step records the rows of the six block_content tables (`uuid`,
`changed`, `revision_created` masked), the placed block's config (UUIDs masked), the redirect
and whether the anonymous front page shows the block.

`types.py` adds and edits a block type (`block_content.type.bc_extra`).

Result 2026-12-02: journey 5/5 steps equal, types 2/2 equal. Drop the scratch site afterwards
(`DROP DATABASE bc_scratch`, `rm -rf web/sites/bc-scratch`).

Re-run 2026-12-06 (`drupal-themes` build): journey 5/5 steps, types 2/2 equal (scratch site
`bc-scratch`, dropped).
