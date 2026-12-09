# REST and basic_auth

Crates: `modules/rest` (`rupal-module-rest`), `modules/basic_auth`
(`rupal-module-basic-auth`); the provider interface is `crates/rupal-page/src/auth.rs`, the
kernel part `crates/rupal-http/src/pipeline.rs` (`kernel()`, provider filter after routing).

## What works

- Routes from `rest.resource.*` configs of entity resources (`entity:node`, also
  `taxonomy_term`, `user`, `comment` paths): `rest.<id>.GET|POST|PATCH|DELETE`, `resource` and
  `method` granularity, `_format` (all methods) and `_content_type_format` (POST, PATCH).
- `GET /node/1?_format=json`: serialization's `ContentEntityNormalizer` (every viewable field
  as a list of items; references with `target_type`, `target_uuid`, `url`; timestamps with
  `format`; `processed` text; `path`). Unknown ID: PHP's 404 text as `{"message": ...}`.
- `POST /node?_format=json` (`Content-Type: application/json`, the bundle in `type`),
  `PATCH /node/1?_format=json` (`checkPatchFieldAccess()`: unchanged viewable fields are
  skipped, other fields need edit access: 403 "Access denied on updating field 'uid'. ..."),
  `DELETE`. 422 "Unprocessable Entity: validation failed.\n<path>: <message>\n", 415, 400.
- Route checks: entity access (`view`/`update`/`delete`), create access for any bundle,
  `X-CSRF-Token` for cookie sessions; anonymous without credentials: basic_auth's 401.
- `basic_auth`: `Authorization: Basic` on routes whose `_auth` names it (JSON:API, REST),
  flood control like PHP, 403 on other routes, never served from the page cache.
- `DELETE /user/{user}?_format=json`: `$entity->delete()` whatever the cancel
  method (the user's nodes go with it, node's `hook_user_predelete()`), 204; every REST DELETE
  writes the `rest` notice "Deleted entity %type with ID %id.".
- The `xml` format where a `rest.resource.*` config lists it: responses and
  errors through `rupal_module_serialization::xml::encode()` (Symfony's `XmlEncoder` output:
  `<?xml version="1.0"?>`, `<response>`, CDATA for markup, `text/xml; charset=utf-8`), bodies of
  `Content-Type: text/xml` / `application/xml` through `xml::decode()` (libxml2's error messages,
  400). The response format is `_format`, the body format the `Content-Type`. PHP's
  denormalization of a decoded array: the bundle as a string (`<type>article</type>`), one item
  per value of a field (repeated elements, `<item key="0">`), a scalar field value is a 422, the
  GET document posted back is not valid (`<type>` is a map, `<body>` three items).
- `PUT`: no route (`EntityResource` has no `put()`): the router's 405 with
  `Allow` in the request format.
- Errors of every other route in a data format: serialization's
  `DefaultExceptionSubscriber` (`json`, `xml`: `{"message": ...}`, `<response><message>`),
  `ExceptionJsonSubscriber` (`json` without serialization), `FinalExceptionSubscriber`'s plain
  text (other formats) for the router's 404/405/406/415, a route access denial (the access
  result's reason, basic_auth's 401), `ParamNotConvertedException`, and the 406 of a render
  array (`/node/1?_format=xml` where `xml` is no REST format). Code:
  `crates/rupal-http/src/format_exception.rs`, `rupal_page::exception_format`, the encoders'
  registration in `modules/serialization/src/lib.rs`.

## Not yet

- Other resource plugins (dblog, user registration, file upload: `/file/upload/...`; JSON:API's upload is ported, config entity
  resources, the deletion of a user who wrote comments (501), path aliases submitted over REST, the PHP 403 text of the
  provider filter on HTML routes; errors in a data format: the reasons of access checks other than
  `_permission`, `_user_is_logged_in`, `_csrf_token` (an empty message), the `_wrapper_format`
  formats (`drupal_ajax`, ...), the 406 of controllers that are not entity views, lists, forms or
  views pages (501); for `xml`: libxml2's messages of rarer XML errors, a declared
  `encoding` other than UTF-8, the `php` log row of the unknown-field 500.

## Parity

```bash
# once, on top of the write baseline (parity/jsonapi/write-setup.php):
su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://jsonapi-scratch en -y rest basic_auth"
# copy parity/jsonapi/rest-setup.php to ~/rupal-ref/jsonapi-rest-setup.php, then
su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://jsonapi-scratch php:script jsonapi-rest-setup.php"
parity/jsonapi/writes.sh dump /path/rest-base.sql

python3 -I parity/jsonapi/gen_rest.py > parity/jsonapi/rest.jsonl
REQUESTS=parity/jsonapi/rest.jsonl parity/jsonapi/writes.sh php /path/rest-base.sql /tmp/rs
# restore, then start `rupal serve` (it reads the enabled modules at startup)
REQUESTS=parity/jsonapi/rest.jsonl parity/jsonapi/writes.sh rupal /path/rest-base.sql /tmp/rs
parity/jsonapi/writes.sh compare /tmp/rs
```

Users `basic:<name>` send HTTP Basic credentials (`basic:<name>:<password>` for a wrong one).

First round (2026-12-03): 30 requests (11 basic_auth on JSON:API, 19 REST): **status 30/30,
headers 30/30, bodies 30/30 byte-equal, rows 30/30.**

Users with comments (2026-12-07): `parity/jsonapi/comment-delete.jsonl` (generator
`gen_comment_delete.py`, setup `comment-delete-setup.php` on the `rest-setup.php` dump plus
`drush en comment`: users ivan, judy, kim, leo with comments and replies on nid 1), captured with
`CAPTURE_ARGS="--extra-rows --comment-rows"` (the comment tables, `node__comment`,
`comment_entity_statistics`, users, `watchdog`) on the scratch site `dest-scratch`: JSON:API
DELETE with `user_cancel_block_unpublish`, `user_cancel_reassign`, `user_cancel_delete`, REST's
`$entity->delete()`: **status 6/6, headers 6/6, rows 6/6, bodies 5/6 byte-equal**. The one
body difference was not a DELETE: the anonymous GET of the commented article printed the
`comment` field that PHP hides (`CommentFieldItemList::access()`: view needs `access comments`
or `post comments`). Ported; re-run 2026-12-07 on the scratch site
`muc-scratch` (`dest-comment-base.sql`, dropped afterwards): **status 6/6, headers 6/6, bodies
6/6 byte-equal, rows 6/6**.

User DELETE (2026-12-05): the 3 REST requests of `parity/jsonapi/uploads.jsonl`
(jsonapi.md "Parity") equal in status, headers, bodies and rows; the REST set again 30/30.

`xml` and `PUT` (2026-12-06): a scratch site `restx-scratch` (DB
`restx_scratch`) from the REST dump, then `rest-xml-setup.php` (the `xml` format on
`rest.resource.entity.node`) and a second dump:

```bash
# copy parity/jsonapi/rest-xml-setup.php to ~/rupal-ref/rest-xml-setup.php, then
su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://<scratch> php:script rest-xml-setup.php"
JSONAPI_DB=<db> parity/jsonapi/writes.sh dump /path/restx-base.sql
python3 -I parity/jsonapi/gen_rest_xml.py > parity/jsonapi/rest-xml.jsonl
export JSONAPI_HOST=<scratch> JSONAPI_DB=<db> REQUESTS=parity/jsonapi/rest-xml.jsonl
parity/jsonapi/writes.sh php /path/restx-base.sql /tmp/rx
parity/jsonapi/writes.sh restore /path/restx-base.sql   # then start `rupal serve` (drupal-themes build)
RUPAL_URL=http://127.0.0.1:<port> parity/jsonapi/writes.sh rupal /path/restx-base.sql /tmp/rx
parity/jsonapi/writes.sh compare /tmp/rx
```

40 requests (GET in `xml` and `json` of the same node, 401/404 in `xml`, POST with `xml`
bodies and a `json` body answered in `xml`, eight XML/denormalization errors, the unknown
field's 500, 415 on POST and PATCH, CSRF, writer's PATCH/403, the GET-shaped body's 422,
repeated `<field_tags>`, a tag by UUID, four `PUT` 405s, DELETE): **status 40/40, headers 40/40,
bodies 40/40 byte-equal, rows 40/40** (masks: generated UUIDs only). The REST set on the json
dump again 30/30. `crates/rupal-cli/tests/rest_xml_put.rs` proves the same on a Rupal-installed
site (`page` bundle: Rupal's own `article` needs `field_category`; Rupal's front page view also
answers `/node`, so `PUT /node` allows `POST, GET, HEAD` there and a `text/plain` POST is the
view's 406: the test checks the 415 on PATCH).

Errors in a data format (2026-12-06): 12 requests appended to `rest.jsonl` and
6 to `rest-xml.jsonl` (render array 406, parameter 404, router 404 (page cache `MISS`/`HIT`),
403 with the access reason, provider filter 403, 405, format filter 406 with `Link`, plain text
of `hal_json`/`csv`, 415 of `csv`), on a scratch site `rexc-scratch` (a copy of
`jsonapi-scratch`'s `settings.php` with its own database) restored from the two dumps:
**`rest.jsonl` 42/42, `rest-xml.jsonl` 46/46** status, headers, bodies byte-equal, rows.
`writes.py` compares `X-Drupal-Cache` now, and `Link` on errors (a REST GET's nine `Link`
headers are not ported). The views REST export errors: `parity/views-plugins/rest_export/`
26/26. `crates/rupal-cli/tests/format_exceptions.rs` proves the same errors on a
Rupal-installed site.

Moderated bundles (2026-12-06): the 14 REST requests of
`parity/jsonapi/moderation.jsonl` (jsonapi.md "Parity": POST as draft and without a state, the
`status` 403, the unknown state's 422, PATCH to published, to a pending draft, over the default
revision, the invalid transition and the missing permission 422s, the `status` 403 with its
reason, DELETE) equal in status, headers, bodies and rows; the REST set again 30/30.
