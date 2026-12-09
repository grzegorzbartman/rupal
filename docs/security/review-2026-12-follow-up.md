# Security review 2026-12, follow-up

- Date: 2026-12-04
- Scope: the code added since [the first review](review-2026-12.md) (2026-12-02): revisions 1–9
  (htmx client, Rupal templates, the admin pages of 13.7, configuration import and export, batch
  pages, logo and favicon uploads), (import mapping), (Rupal asset libraries and
  aggregates), (the rich text editor), (demo profile), (the `drupal-themes`
  feature boundary), the copy-on-write `PhpArray`.
- Method: code reading, then a proof for each claim: a live request against `rupal serve` (debug
  build, default features) on a scratch site (`scripts/rupal-ui/site.sh`, `standard` on SQLite,
  port 8461, `--site-root` set so that public files are served, `config_sync_directory` added),
  or a test. The shared reference database was not used. Every fix has a regression test that was
  run against the code without the fix and failed.
- Reviewer: one agent (cross-review by a person: still open).

## Summary

| Id | Severity | Area | Status |
|---|---|---|---|
| S-11 | HIGH | Theme settings: a posted `logo_upload`/`favicon_upload` copies any readable file into the public files | fixed |
| S-12 | MEDIUM | YAML aliases (config import): exponential expansion and unbounded depth | fixed |
| S-13 | MEDIUM | Config archive upload: an entry inflates without limit (memory and disk) | fixed |
| S-14 | LOW | `/rupal/assets/` aggregates cached per `include=` order (memory grows with request input) | fixed |
| S-15 | LOW | Batch rows are bound to the user ID, not to the session (PHP: CSRF token of the batch ID) | fixed |
| S-16 | LOW | htmx runs with `allowEval` on (hardening) | fixed |

Fixes: S-12, S-13, S-14, S-11; S-15, S-16 and the
first review's S-06 and S-07: commit "security: S-06, S-07, S-15, S-16" (2026-12-04). Classes of bugs: a form value
that names a file; limits that PHP gets from the per-request `memory_limit`.

## Findings

### S-11 HIGH: the theme settings form copies the file a POST names (fixed)

`ThemeSettingsForm::submitForm()` copied `state.get_value("logo_upload")` (and `favicon_upload`)
to the default scheme and stored the copy as the logo. The file module's validate handler set
that value only when a file was uploaded; otherwise the posted string stayed. PHP keeps a `File`
entity in the value (`$values['logo_upload']->getFileUri()`), which a posted string cannot
imitate.

Proof (live, `admin` session, a form token of the form; unfixed binary):

```
POST /admin/appearance/settings  logo_upload=private://secret.txt  files[logo_upload]=...  op=Save configuration
GET /files/secret.txt (anonymous) → 200 "TOP SECRET private file"
POST ... logo_upload=<site>/settings.toml → GET /files/settings.toml → 200 hash_salt = "..."
POST ... logo_upload=/etc/hostname → files/hostname
```

`administer themes` (restrict access) became an arbitrary file read for every file the server
process can read: the settings file with the hash salt and database credentials, private files,
other sites' files. Fix: the handler records the URI of the temporary file it saved in
`FormState::temporary` (`rupal_module_system::theme_settings::set_uploaded()`), which users
cannot write; the submit reads only that, and only a `temporary://` URI. Test:
`crates/rupal-cli/tests/security_review_followup.rs`
`theme_settings_copy_only_files_uploaded_in_the_request` (both forged values, then a real PNG
upload still becomes `public://logo.png`; without the fix: `private://secret.txt was copied into
the public files: ["secret_0.txt", "secret.txt"]`).

### S-12 MEDIUM: YAML alias expansion (fixed)

`rupal_yaml::decode()` resolved `*alias` and merge keys (`<<: *a`) by cloning the anchor's value
with no budget. With the copy-on-write `PhpArray` the decode itself is fast, but every consumer
walks the expanded tree. A chain of anchors also builds values deeper than the document's nesting
limit (128): `a2: &a2 [*a1]` ... decoded 300 levels.

Proof (live, single import `/admin/config/development/configuration/single/import`, type
`user_role`, `permissions: *aN` where each anchor references the previous one ten times;
unfixed binary): 10^4 nodes +6 MB, 10^5 nodes +72 MB (0.5 s), 10^7 nodes peak RSS 9.4 GB
(27 s) from a 1.3 KB request. One process serves every site, so this is a denial of service of
the server (PHP: one worker hits `memory_limit`). Needs `import configuration` (restrict access);
"Import all" reads the same decoder from the sync directory.

Fix: `rupal_yaml` counts the nodes each alias adds (`MAX_ALIAS_EXPANSION` = 10^6 per document;
each anchor's size is computed once by an iterative, budget-capped walk) and refuses an alias
whose value is deeper than `MAX_ALIAS_DEPTH` (128). After the fix the 10^7 document answers in
0.1 s: "Aliases expand to more than 1000000 nodes at line 14"; 10^5 still imports. Symfony has
no such limit; no Drupal config uses aliases near it. Test:
`crates/rupal-yaml/tests/alias_expansion.rs` (flow, block, merge key bombs, the deep chain, and
ordinary aliases still work; 4 of 5 failed without the fix).

### S-13 MEDIUM: config archive inflation (fixed)

`rupal_config::archive::extract_yml()` (the archive upload of `ConfigImportForm`) read each
entry with `read_to_end()` and wrote it; nothing bounded the inflated size. Gzip inflates about
1000 times.

Proof (live, unfixed binary): a 305 857-byte `.tar.gz` with one `system.site.yml` entry of
300 MB of zeros: the upload succeeded, `sync/system.site.yml` was 314 572 800 bytes, and the
server's peak RSS went from 99 MB to 1.6 GB (the entry in memory, then the sync page decoding
it). With `post_max_size` 8 MB an upload inflates to ~8 GB. Needs `import configuration`.

Fix: entries are streamed to disk; an entry over `MAX_EXTRACTED_ENTRY` (16 MiB, by its header and
by the bytes actually inflated: sparse entries) or an archive over `MAX_EXTRACTED_TOTAL`
(256 MiB) is an error and the partial file is removed. After the fix: "Could not extract the
contents of the tar file. The error message is config file system.site.yml: the archive
inflates to more than 16777216 bytes", 0.1 s, RSS unchanged. PHP's `ArchiveTar` has no limit.
Test: `crates/rupal-config/tests/archive_limits.rs` (the bomb, plus `..`, absolute, hidden,
symlink and hard link entries are skipped).

### S-14 LOW: aggregate cache keyed by request input (fixed)

`/rupal/assets/<css|js>/<hash>.<ext>?include=<ids>` built and cached the aggregate of the
`include` list before checking the hash. The list is request input: every order of every subset
of the libraries is a different key (5 libraries: 325 lists per kind, ~130 KB each, ~85 MB in
all; a sixth library makes it 1 956, a seventh 13 699). Anonymous.

Proof (live, unfixed binary): 325 distinct lists → RSS +43 MB, never released. Fix: the
processed files are cached per library (a fixed set), at most `MAX_CACHED_AGGREGATES` (64)
whole aggregates are kept, the rest are concatenated per request (same bytes). After the fix:
247 lists → +4.9 MB. Test: `rupal_template::libraries::tests::
the_aggregate_cache_is_bounded_by_request_input`.

### S-15 LOW: batch ownership by user ID (fixed)

`/batch?id=N` (`modules/system/src/batch.rs`) checks that the stored `uid` is the session's
user; PHP's `BatchStorage::load()` requires the CSRF token of the batch ID, which binds a batch to
one session. Today the only batch is the config import (`import configuration`), so another
session of the same account is the only other party; batch IDs are sequential. Proposed fix:
store `CsrfTokenGenerator::get(id)` with the batch and compare it on load (PHP's rule).
`op=do_nojs` is a GET (as in PHP): a cross-site request can advance a batch the victim started.

Fix: `start_import()` stores `token` (`csrf.get(session, id)`, the value of PHP's `batch.token`
column) in the `rupal.batch` row; `batch_page()` accepts the row only when
`csrf.validate(session, token, id)` holds and the `uid` matches, else PHP's "No active batch."
and the redirect to the front page (`_batch_page()`). The row stays Rupal's own format in its own
collection (PHP never reads it, PHP's `batch` table is not used). Test
`batch_is_bound_to_the_session_that_started_it` (crates/rupal-cli/tests/security_review_followup.rs):
a single import of `system.site` started by one admin session; a second debug login of the same
user and an anonymous request get 303 to `/` for `op=start`, `do_nojs` and `finished` (6/6), the
front page shows "No active batch.", the site name is unchanged; the first session runs the batch
to the end and the name changes. Without the fix the second session got the progress page (200).

### S-16 LOW: htmx `allowEval` (fixed, hardening)

htmx 2 evaluates JavaScript from `hx-on*`, `hx-vals="js:..."` and trigger filters. Rupal's
`Xss::filter()` drops `hx*` and `data-hx*` attributes (Drupal 12's own rule), and `filter_html`
keeps only listed attributes, so user content cannot carry them (proof below); Rupal's templates
and JS use none of these features. Proposed: `htmx.config.allowEval = false` in
`themes/rupal_base/files/js/ajax.js` (changes the global aggregate's hash; not done here because
the screenshot agent's goldens run in parallel).

Fix: `ajax.js` sets `htmx.config.allowEval = false` and removes every `<meta name="htmx-config">`
of the page: htmx 2.0.4 merges that meta tag, found anywhere in the document, into its config at
`DOMContentLoaded`, after the deferred scripts, so content could have turned
eval back on. Rupal prints none. Test `rupal_template::tests::htmx_runs_without_eval`: the setting
and the meta removal are in `ajax.js`, and no template or script of the four Rupal themes uses
`hx-on*`, `hx-vars` or `js:`/`javascript:` values (htmx's own `htmx.min.js` excluded). No test
pins an aggregate hash (they are computed from the bytes).

S-16 live check (scratch site of `scripts/rupal-ui/site.sh`, default build, port 8463): a basic page
whose `full_html` body starts with `<meta name="htmx-config" content='{"allowEval":true}'>`. A
Playwright probe (as admin, on `/node/add/article` and on that node) appends a button with
`hx-on:click="window.__evalRan = 1"`, runs `htmx.process()` and clicks it. With the fix:
`allowEval` false, 0 meta tags left, the handler did not run, 1 `htmx:evalDisallowedError` on both
pages; the "Place block" dialog (`use-ajax` through htmx) opens; 0 JS errors. The same probe with
the two statements stripped from the served script (the code before the fix): `allowEval` true, the
meta tag stays, the handler ran on both pages. Journeys with the fix:
`scripts/screenshots-rupal.js` 38 steps (35 × 200 and the expected 404/403/404 pages with their
one document-status console line each, as in the committed README), axe 0 on every step, 0
`/core/` requests, 0 JS errors elsewhere; `scripts/rupal-ui/editor-journey.js` 8 steps, 45 checks
passed (output in a scratch folder, `docs/screenshots/` unchanged). Not run:
`scripts/screenshots-rupal-front.js`.

## Checks without a finding

| Area | Check | Result | Proof |
|---|---|---|---|
| Config import | Archive `..`, absolute, hidden, symlink, hard link entries | OK | test `unsafe_entries_are_skipped` |
| Config import | Permissions of the import/export/sync pages, single import/export, export download | OK | live: anonymous and an authenticated user without permissions 403 on all 6 pages |
| Config import | CSRF of the single and archive import | OK | form token (`FormBuilder`) |
| Config import | Posted `import_tarball` path | OK | `validate_form` sets the value only from `request.files`; any other submission is an error |
| Batch | `/batch?id=1&op=start`/`do_nojs` of another user | OK | code: `uid` check → 403; no batch → "No active batch." (live) |
| Theme settings | `logo_path`/`favicon_path` traversal (`../../settings.toml`, `/etc/passwd`, `public://../..`) | OK | code: `StreamWrapperManager::realpath()` containment, absolute paths refused |
| Theme settings | Per-theme settings of a theme that is not installed (`{theme}.settings` of any name) | OK | code: `installed_themes` check → 404 |
| Theme settings | SVG logo or favicon with script, served from public files as `image/svg+xml` | parity (INFO) | Drupal 12 allows `svg` too; `administer themes` is restrict access |
| Uploads | Error messages with the file name | OK | `%name` placeholder, validator messages through `placeholder()` |
| Editor | Crafted body POST, bypassing the editor: `onerror`, `javascript:`/`data:` URLs, `<svg onload>`, `style`, `<script>`, `<iframe>`, mXSS `<math><mtext><table><mglyph><style>`, attribute break-out in `<h2 id>`, `hx-*`, `data-hx-on--load`, `data-r-dialog` | OK | live: `restricted_html` and `basic_html` output have no handler, script or URL scheme left; `full_html` is unfiltered (as PHP) |
| Editor | `<img>` in `basic_html`, `data-caption` in `full_html` | fail closed | live: 501 (`filter_html_image_secure`, `filter_caption`, `filter_image_lazy_load` not ported) |
| htmx | `hx-*`/`data-hx-*` in user content with a format that allows `<p data-*>` | OK | live: `data-foo` kept, `data-hx-on--load`, `data-hx-get`, `hx-get` dropped (`Xss::attributes()`) |
| htmx | Cache poisoning between htmx HTML and Drupal AJAX JSON on one URL | OK | live: `/views/ajax` htmx and JSON both `UNCACHEABLE`, htmx response `Vary: HX-Request`; `/node/1?_wrapper_format=drupal_ajax` with and without `HX-Request` gives the same page |
| htmx | `/views/ajax` for admin views (`user_admin_people`, `content`, `watchdog`, `files`, `block_content`) as anonymous | OK | live: "You are not authorized to access this page." for both clients |
| Templates | Autoescape of `.jinja` templates | OK | code: `AutoEscape::Html` for every name in the default build; `safe_join` escapes each item (`print_value`); the 2 `|safe` uses print literals only |
| Templates | `link()` with a CSRF route | OK | render array |
| Status report, reports, performance, development settings, regional settings, cron, help, modules, appearance, permissions, roles | Access as anonymous and as an authenticated user without permissions | OK | live: 30 admin pages 403 for both, `/system/temporary?file=config.tar.gz` 404 |
| Roles | Role assignment on the user form without `administer permissions` | OK | code: the `roles` value is used only with `administer permissions` (`account_form.rs`) |
| Demo profile | Default accounts and passwords | OK | `site:install` requires `--account-pass`; the demo content has no users |
| boundary | `/core/misc/drupal.js`, `/core/install.php`, docroot and site files (`/settings.toml`, `/db.sqlite`, `/sync/...`, `/private/...`, `/serve.log`, `/files/.htaccess`) | OK | live: 404 or 403, never the file |
| boundary | Traversal in `/rupal/themes/` (`../`, `..%2f`, `//`, `templates/`) and `/rupal/assets/` (`include=../..`, `..%2f` in the name) | OK | live: 404 (or a redirect to the real aggregate URL); `safe()` refuses `..` and empty segments, theme names are a fixed list |
| boundary | Public and private files: `/files/../`, `%2e%2e`, `..%252f`, `/system/files/../`, `/system/files?file=../` | OK | live: 404/403 |
| DoS | `items_count` from posted deltas | OK | bounded by `max_input_vars` (1000, URL-encoded and multipart parsers) |
| Headers | `X-Generator` | INFO | `Rupal` (no version) |

## Not reviewed

- JSON:API and REST writes beyond the first review's row; migrate sources
  that read databases or URLs; recipes (CLI only).
- The ProseMirror bundle and `editor.js` themselves (client side; the server filter is
  authoritative and was tested).
- PHP `unserialize()` of rows that Rupal itself wrote (views UI and layout builder tempstores):
  not user-controlled; not re-checked.
- The `drupal-themes` feature build (legacy Twig path; not a release build).
- Timing and resource limits of the CSS/JS minifiers for theme override files
  (`RUPAL_THEME_DIR`, operator-controlled).
- HTTPS and reverse proxies (S-05 of the first review, still open). S-06 and S-07 of the first
  review are fixed with this follow-up (see [the first review](review-2026-12.md)).
