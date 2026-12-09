# JSON:API and serialization

Crates: `modules/jsonapi` (`rupal-module-jsonapi`), `modules/serialization`
(`rupal-module-serialization`); controller plumbing `crates/rupal-page/src/api.rs`,
`crates/rupal-http/src/api.rs`.

## What works (GET)

- `/jsonapi` entry point (with `meta.links.me` for authenticated users).
- Individual, collection, related (`/{uuid}/{field}`) and relationship
  (`/{uuid}/relationships/{field}`) routes of every content entity type + bundle and every
  config entity type of the enabled modules.
- Attributes: field items through the field type's non-internal properties, typed values
  (`serialization`: booleans, integers, RFC 3339 UTC timestamps), `processed` text
  (`rupal_module_filter::process_text`), `path` (alias lookup), file `uri.url`.
- Relationships: resource identifiers with `meta` (image `alt`/`title`/`width`/`height`,
  `drupal_internal__target_id`), `virtual` (term parent 0), `missing`.
- Access: entity `view` (403 with the access reason, `source.pointer: /data`), user
  `view label` (label-only objects), field access per field, `meta.omitted` for collections,
  related data and includes.
- Relationship and related routes: `RelationshipRouteAccessCheck` (the host entity's `view`
  access without the `view label` fallback, then the field's): a routing 403 `The current user
  is not allowed to view this relationship.` plus the access reason.
- basic_auth's challenge (`controller::challenge_access_denied()`): on a site with
  basic_auth, every JSON:API 403 of a request without credentials or session cookie (entity
  access, resource version access, route access, filter access) is the 401 `No authentication
  credentials provided.` with `WWW-Authenticate: Basic realm="<site name>"`; on a `GET` the page
  cache and the dynamic page cache store it (context `user.roles:anonymous`, tags
  `config:system.site`, `config:user.role.anonymous`), like PHP.
- `fields[type]` sparse fieldsets, `include` (nested paths, 400 for unknown fields),
  `sort` (string and array form), `page[offset]`/`page[limit]` (max 50) with
  `next`/`prev`/`first` links, `filter` (shorthand, `condition`, `group`, all operators,
  400 for unknown fields and operators) and sorts, also through relationships
  (`field_tags.name`, `uid.id`, `parent.id`, `field_tags.meta.drupal_internal__target_id`):
  `query::resolve()` is `FieldResolver::resolveInternalEntityQueryPath()` (its 400 texts and
  the field access check, 403), `query::apply()` adds `TemporaryQueryGuard`'s access
  conditions of every entity type on the path (core's `jsonapi_*_filter_access` hooks).
- `JsonApiRequestValidator` (`request_validator.rs`): a custom query parameter name must be a
  valid member name with a character outside `a-z` (`?_r=1`, `?r=1`, `?ab-=1` are 400; `?R=1`,
  `?r_x=1`, `?a.b=1` (PHP's `a_b`), `?1=1` pass). The 400 carries the exception's `Link` header,
  which is also the error's `info` link; `?_format=` has its own message and links to the URI
  without the query string. It runs after routing: an unknown `{entity}` UUID stays a 404.
- `X-Drupal-Dynamic-Cache` (rupal-http `api.rs`): whole API responses in the dynamic page
  cache bin; `UNCACHEABLE (404)`/`(405)` for router exceptions (unknown UUID, the file upload
  routes' 405 for `GET /{uuid}/<name>`), `poor cacheability` for the `user` context.

## What works (writes and revisions)

- `POST /jsonapi/<type>/<bundle>` (content entities), `PATCH`/`DELETE` of an individual
  resource, `POST`/`PATCH`/`DELETE` on `/relationships/<field>` (`modules/jsonapi/src/write.rs`).
- Route checks in the controller, in PHP's order: `read_only` (405, `Allow: GET`),
  `resourceVersion` on a write (400; 501 for config types), create/update/delete access and
  relationship field edit access (403 with PHP's reason), `X-CSRF-Token` for cookie sessions
  (token from `GET /session/token`; missing/invalid: 403). `Content-Type` other than
  `application/vnd.api+json`: 415 from the router, as a JSON:API document.
- Body: 400 (`Empty request body.`, `Syntax error`, no `type`, top-level `relationships`,
  relationship identifiers), 422 (bad UUID, relationship as attribute, unknown attribute,
  validation violations with `source.pointer`), 404 (unknown related resource), 409 (UUID
  exists; POST on a to-one relationship). Field edit access per submitted field: a user without
  `administer nodes` cannot set `uid`, `created`, `promote`, `sticky`, `status`; `nid`,
  `revision_uid`, `changed` are never editable; `path` needs `create url aliases` (403).
- PATCH creates a revision when the bundle says `new_revision`, with revision user and time.
- `resourceVersion=id:N|rel:latest-version|rel:working-copy` on individual, related and
  relationship routes (`modules/jsonapi/src/revisions.rs`), `view all revisions` for a
  non-default revision, the `latest-version` link.

## What works (file uploads and user DELETE)

- `POST /jsonapi/<type>/<bundle>/<file field>` (a new, temporary file: 201) and
  `POST /jsonapi/<type>/<bundle>/<uuid>/<file field>` (the file goes into the entity's field,
  the entity is saved: 200 with the related document) with `Content-Type:
  application/octet-stream` and `Content-Disposition: file; filename="<name>"`
  (`modules/jsonapi/src/upload.rs`). PHP's errors: 400 (header missing, no `filename`,
  `filename*`), 403 (create/update access and field edit access), 401 (anonymous with
  basic_auth), 404 (unknown field, unknown UUID), 415 (another content type), 422 (extension,
  size over the field's `max_filesize` or the upload limit, not an image), 500 (a field that
  does not reference files). Names: `basename()`, the upload form's sanitization and munging,
  `_0` renames.
- `DELETE /jsonapi/user/user/<uuid>`: the account is cancelled with the site's
  `user.settings:cancel_method` (block, block and unpublish, reassign to Anonymous, delete with
  the content) in the request (`modules/jsonapi/src/user_cancel.rs`); 204.

## Not yet (501 + `X-Rupal-Not-Implemented`, or listed gap)

- Uploads to base fields and with `transliterate` filename sanitization (501), the 503 of a held
  upload lock; the `DELETE` of a user who wrote comments (501); filters through comments, `include` on write responses,
  `meta.arity`, translations; relationship writes and uploads of a bundle moderated by
  content_moderation (501; `POST`/`PATCH`/`DELETE` are ported).
- PHP checks `read_only` while routing; a read-only write with a wrong `Content-Type` is a 415 in
  Rupal (router) and maybe a 405 in PHP (not compared).

## Parity

```bash
# once: scratch site (never rupal-ref), see parity/jsonapi/setup.php
su - dev -c "cd ~/rupal-ref && ddev drush site:install standard --sites-subdir=jsonapi-scratch \
  --db-url=mysql://root:root@db/jsonapi_scratch --db-su=root --db-su-pw=root \
  --account-name=admin --account-pass=admin --site-name=Rupal -y"
# settings.php of the scratch site: rupal_parity_clock and file_public_path
#   $settings['rupal_parity_clock'] = 1767225600;
#   $settings['file_public_path'] = 'sites/jsonapi-scratch/files';
su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://jsonapi-scratch en -y jsonapi serialization rupal_parity"
# copy parity/jsonapi/setup.php to ~/rupal-ref/jsonapi-setup.php, then
su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://jsonapi-scratch php:script jsonapi-setup.php"

# each run
# both sides log in with their own login form (Rupal does not read PHP session rows)
RUPAL_DATABASE_URL=mysql://root:root@127.0.0.1:<db port>/jsonapi_scratch target/debug/rupal \
  --settings /home/dev/rupal-ref/web/sites/jsonapi-scratch/settings.php \
  serve --docroot /home/dev/rupal-ref/web --listen 127.0.0.1:8271
parity/jsonapi/run.sh php /tmp/jsonapi && parity/jsonapi/run.sh rupal /tmp/jsonapi
parity/jsonapi/run.sh compare /tmp/jsonapi
```

Writes (once: copy `parity/jsonapi/write-setup.php` to `~/rupal-ref/jsonapi-write-setup.php`
and run it with `drush php:script` on the scratch site, then dump):

```bash
parity/jsonapi/writes.sh dump /path/write-base.sql      # once, after write-setup.php
parity/jsonapi/writes.sh php /path/write-base.sql /tmp/jw
RUPAL_URL=http://127.0.0.1:8431 parity/jsonapi/writes.sh rupal /path/write-base.sql /tmp/jw
parity/jsonapi/writes.sh compare /tmp/jw
parity/jsonapi/writes.sh restore /path/before-write-setup.sql   # leave the site as it was
```

`writes.jsonl` is generated by `gen_writes.py` (edit the generator, not the list). Each request
runs in order; after each one the content tables are read and compared.

Requests go to the web container port with `Host: jsonapi-scratch` (Drupal finds
`sites/jsonapi-scratch` by the host name). Bodies are compared byte for byte after one mask
(`item--XXXXXXX`, random per PHP response); status and `Content-Type`, `Cache-Control`,
`X-Drupal-Cache`, `X-Drupal-Dynamic-Cache` are compared separately.

First round (2026-12-02): 90 requests; **67/90 bodies byte-equal**; 0/90 with all headers equal
(only `X-Drupal-Dynamic-Cache` is missing on Rupal for the equal bodies).

Second round (2026-12-02): 130 requests; **127/130 bodies byte-equal**,
**129/130 with status and compared headers equal**. The original 90: 88/90 bodies, 89/90
headers. Left: `page[offset]=-1` (501 vs PHP's SQL 500), `resourceVersion=id:1`, and the row
order of `filter[field_tags.name][operator]=<>`. HTML 404 pages are compared with the
login block's random `form_build_id` masked.

Third run (2026-12-02, after MySQL statements as text with quoted values like PDO's
emulated prepares): **128/130 bodies byte-equal**, 129/130 with status and headers equal. The
row order of `filter[field_tags.name][operator]=<>` is now PHP's; left: `page[offset]=-1` and
`resourceVersion=id:1`.

Fourth run (2026-12-02, `JsonApiRequestValidator`, 6 new requests, `Link` compared as a
header): **134/136 bodies byte-equal**, 135/136 with status and headers equal. Left:
`page[offset]=-1` and `resourceVersion=id:1`.

Write round (2026-12-03): **73 write requests: status 73/73, headers 73/73,
bodies 73/73 byte-equal, rows 73/73.** Read set with 16 revision requests: **151/152 bodies
byte-equal, 151/152 status and headers** (left: `page[offset]=-1`).

Run of 2026-12-05 (with the recipe fixes, `drupal-themes` build): read set
**151/152 bodies byte-equal, 151/152 status and headers**; write set **73/73 status, headers,
bodies and rows**. The one difference stays `page[offset]=-1`: PHP answers 500 with the MySQL
syntax error and the SQL text in `detail` (a PHP bug that prints the query), Rupal a 501
`text/plain`. Rupal does not copy the SQL leak; the request set keeps it as an accepted
difference.

Uploads and user DELETEs. Once: a scratch site of its own
(`site:install standard --sites-subdir=<site>`, `rupal_parity_clock` and `file_public_path` in its
settings, `en jsonapi serialization basic_auth rest rupal_parity`), then `setup.php`,
`write-setup.php`, `rest-setup.php` and `upload-setup.php` with `drush php:script`, then a dump:

```bash
F=/home/dev/rupal-ref/web/sites/<site>/files
export REQUESTS=parity/jsonapi/uploads.jsonl JSONAPI_HOST=<site> JSONAPI_DB=<db> \
  CAPTURE_ARGS="--extra-rows --files-dir $F" CLEAN_DIRS="$F/2026-01 $F/small"
parity/jsonapi/writes.sh php /path/upload-base.sql /tmp/up
# restore, then `rupal serve` (drupal-themes build) on <db> with the site's settings.php
RUPAL_URL=http://127.0.0.1:8431 parity/jsonapi/writes.sh rupal /path/upload-base.sql /tmp/up
parity/jsonapi/writes.sh compare /tmp/up
```

`uploads.jsonl` is generated by `gen_uploads.py`; requests with `body_b64` send binary bodies.
Both servers write into the same files folder, so the restore deletes the upload folders
(`CLEAN_DIRS`) before each side. Run of 2026-12-05: **31 requests (22 uploads, 9 user DELETEs):
status 31/31, headers 31/31, bodies 31/31 byte-equal, rows 31/31** (content tables, users, roles,
`users_data`, the `user`/`rest` log rows, session rows per uid as the change since the first
request, files on disk by SHA-256). The write set (73/73) and the REST set (30/30) passed again on
the same dump.

basic_auth's challenge. The read set on a site with basic_auth (the REST
dump `rest-base.sql`, restored on a scratch site of its own with a copy of `jsonapi-scratch`'s
`settings.php` and its own database; `capture.py capture --host <site>` for both sides):

```bash
JSONAPI_HOST=<site> JSONAPI_DB=<db> parity/jsonapi/writes.sh restore /path/rest-base.sql
su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://<site> cr"
python3 -I parity/jsonapi/capture.py capture --base http://127.0.0.1:<web port> --host <site> \
  --out /tmp/rd/php --login --cookie-file /tmp/rd/cookie-php
# restore again, then `rupal serve` (drupal-themes build) on <db> with the site's settings.php
python3 -I parity/jsonapi/capture.py capture --base http://127.0.0.1:<port> --host <site> \
  --out /tmp/rd/rupal --login --cookie-file /tmp/rd/cookie-rupal
python3 -I parity/jsonapi/capture.py compare /tmp/rd/php /tmp/rd/rupal
```

Run of 2026-12-06: **151/152 bodies byte-equal, 151/152 status and headers** (now with
`WWW-Authenticate`; it was 148/152: the three anonymous 401s); left: `page[offset]=-1`. The
login block's `form_build_id` mask also covers its shorter `data-drupal-selector` (a random
build ID with `_` or `--` gives fewer than 43 characters there). The REST set `rest.jsonl` with
10 new JSON:API requests (401s with page cache `MISS`/`HIT` and the dynamic page cache `HIT` of a
wrong password, the relationship, related, filter and resource version 401s, the relationship
route's 403 messages with credentials): **52/52**; `rest-xml.jsonl` 46/46, the write set
73/73, `moderation.jsonl` 34/34 (`--moderation-rows`) on the same dumps.

`page[offset]`: a negative offset or one without a leading number
is a 400 JSON:API error document with `source.parameter` `page` in Rupal, a 500 in PHP (the SQL
text or a `TypeError`). `capture.py compare` compares the requests listed in
`parity/jsonapi/expected/` with the recorded Rupal response there (the `via` host masked), not
with PHP's. Run of 2026-12-06 (the REST dump on the scratch site `jaf-scratch`): **151/152
bodies byte-equal and status+headers equal to PHP, the 152nd equal to
`expected/page-offset-negative.json`** (the compare prints "152/152 (1 compared with
expected/)").

Moderated bundles. Once: a scratch site from the REST dump
(`rest-base.sql`: `write-setup.php` + `rest-setup.php`), `drush en content_moderation`, then
`moderation-setup.php` (the bundle `moderated` in the `editorial` workflow, the user `moderator`
without the archive transition, one published node) and a dump:

```bash
# copy parity/jsonapi/moderation-setup.php to ~/rupal-ref/, then
su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://<scratch> en -y content_moderation"
su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://<scratch> php:script moderation-setup.php"
JSONAPI_DB=<db> parity/jsonapi/writes.sh dump /path/cm-base.sql
python3 -I parity/jsonapi/gen_moderation.py > parity/jsonapi/moderation.jsonl
export JSONAPI_HOST=<scratch> JSONAPI_DB=<db> REQUESTS=parity/jsonapi/moderation.jsonl \
  CAPTURE_ARGS=--moderation-rows
parity/jsonapi/writes.sh php /path/cm-base.sql /tmp/cm
parity/jsonapi/writes.sh restore /path/cm-base.sql   # then `rupal serve` (drupal-themes build)
RUPAL_URL=http://127.0.0.1:<port> parity/jsonapi/writes.sh rupal /path/cm-base.sql /tmp/cm
parity/jsonapi/writes.sh compare /tmp/cm
```

Run of 2026-12-06: **34 requests (20 JSON:API, 14 REST): status 34/34, headers 34/34, bodies
34/34 byte-equal, rows 34/34** (the node tables and the four `content_moderation_state*`
tables; masks: generated UUIDs). The write set (73/73) and the REST set (30/30) passed again on
the same dump, where every node document has `moderation_state` (`null` on `article`).
