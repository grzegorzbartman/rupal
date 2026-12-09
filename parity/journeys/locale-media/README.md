# Interface translation import/export and the media type form (demo_umami)

The writes and answers of these routes: `locale.translate_import` (a `.po` upload and its batch), `locale.translate_export` (the
`.po` download of a form submit) and `MediaTypeForm` (add and edit, the source plugin's
rebuild without JavaScript and with `#ajax`, the source field, the field map, the displays).
Scratch site only: the scenarios create media types, field storages and translations. Never
run it on the shared reference DB `db`.

```sh
parity/journeys/locale-media/scratch.sh up     # demo_umami + rupal_parity, DB p13e_umami, Host p13e-umami
# rupal serve (the drupal-themes build) on the scratch DB, for example on 127.0.0.1:8673:
#   RUPAL_HASH_SALT=<hash_salt of sites/p13e-umami/settings.php> \
#   RUPAL_DATABASE_URL=mysql://root:root@127.0.0.1:<db port>/p13e_umami target/debug/rupal \
#     --settings /home/dev/rupal-ref/web/sites/p13e-umami/settings.php \
#     serve --site-root /home/dev/rupal-ref/web --listen 127.0.0.1:8673
python3 -I parity/journeys/locale-media/journey.py http://127.0.0.1:<web port> http://127.0.0.1:8673 <out dir> [scenario ...]
parity/journeys/locale-media/scratch.sh down    # drop the database and the site folder
```

`journey.py` visits the pages of the scenarios once on PHP (PHP adds the strings of the
JavaScript files a page attaches to `locales_source`; Rupal does not), dumps the database
to `/tmp/rupal_p13e_umami_s0.sql` in the DB container and restores it into an empty database
before each side of each scenario, emptying the site's `translations` directory
(`P13E_SKIP_SEED=1` reuses the dump; delete it at the end with
`docker exec ddev-rupal-ref-db rm -f /tmp/rupal_p13e_umami_s0.sql`). The compared rows, the
masks and the known differences (`KNOWN`: the configuration step of an import on a
PHP-installed site) are listed in the header of `journey.py`.

Scenarios: `locale-import` (es.po, then again as customized strings overwriting both kinds),
`locale-import-errors` (no file, a `.txt`, a file without a header), `locale-export` (eight
downloads: every content option combination and the template, after two `drush
locale:import`s), `media-add-image` (a new storage `field_media_image_1`), `media-add-document`
(the existing storage, unpublished: a `status` base field override), `media-add-audio`,
`media-add-video`, `media-add-oembed` (thumbnails directory, providers, `title` mapped to
`name`), `media-add-errors` (no source, no name, an existing machine name), `media-edit` (the
document type with language settings and "Enable translation"), `media-ajax` (the source
select's AJAX response: `update_build_id` and the `#source-dependent` replacement).
