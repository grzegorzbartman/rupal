# Files, stream wrappers, TempStore, PrivateKey, CSRF, HTTP client

Crates: `rupal-file`, `rupal-keyvalue` (modules `tempstore`, `private_key`, `lock`),
`rupal-http-client`, `rupal-kernel` (settings). (section 4.2).
Drupal source: `core/lib/Drupal/Core/{File,StreamWrapper,TempStore,Http}`,
`core/lib/Drupal/Core/PrivateKey.php`, `core/lib/Drupal/Core/Access/CsrfTokenGenerator.php`,
`core/modules/file/src/{Upload,EventSubscriber,Plugin/Validation/Constraint}`,
`core/modules/system/src/EventSubscriber/SecurityFileUploadEventSubscriber.php`.

## Rules

- Code takes a URI (`public://a.txt`) or a path, like PHP. Only `FileSystem` and
  `StreamWrapperManager` turn a URI into a local path. Do not join paths to
  `file_public_path` by hand: you skip the containment checks below.
- A URI with an unknown scheme behaves like a missing file (PHP: "Unable to find the
  wrapper"). `realpath()` is `None` for it.
- Exceptions are `FileError` variants, one for each PHP class; `php_class()` gives the
  PHP name and the message is the PHP message.
- Shared types: time is `rupal_kernel::TimeInterface`, settings are
  `rupal_kernel::Settings`, crypto is `rupal_component::crypt`. Do not add others.

## Settings

| `settings.php` | `settings.toml` | Field of `Settings` | Default |
|---|---|---|---|
| `file_public_path` | same | `file_public_path` | `sites/default/files` |
| `file_private_path` | same | `file_private_path` | none: no `private://` |
| `file_temp_path` | same | `file_temp_path` | OS temp directory |
| `file_public_base_url` | same | `file_public_base_url` | `$base_url/<public path>` |
| `file_assets_path` | same | `file_assets_path` | the public path |
| `file_chmod_directory` | same (`0o775`) | `file_chmod_directory` | `0o775` |
| `file_chmod_file` | same (`0o664`) | `file_chmod_file` | `0o664` |
| `tempstore_expire` | same | `tempstore_expire` | 604800 |
| `http_client_config` | `[http_client_config]` | `http_client_config` (typed) | see below |

The `settings.php` reader reads `0775` as octal (before this task it read 775).

## API mapping

| Drupal (PHP) | Rupal |
|---|---|
| `stream_wrapper_manager` | `StreamWrapperManagerService` → `StreamWrapperManager::from_settings(&settings, app_root)` |
| `StreamWrapperManager::getScheme()/getTarget()` | `StreamWrapperManager::get_scheme(uri)` / `get_target(uri)` (`None` = PHP `FALSE`) |
| `isValidScheme()/isValidUri()/normalizeUri()` | same names in snake case |
| `getWrappers($filter)`, `getNames()` | `get_wrappers(StreamWrapperType::WRITE_VISIBLE)`, `get_names(..)` |
| `$wrapper->realpath()` (`LocalStream::getLocalPath()`) | `StreamWrapperManager::realpath(uri)` |
| `$wrapper->getExternalUrl()` | `external_url(uri, &UrlContext::new($base_url))` |
| `file_system` | `FileSystemService` → `FileSystem::new(Arc<StreamWrapperManager>, &settings)` |
| `copy()/move()/saveData()` | `copy(src, dest, FileExists::Rename)`, `move_file(..)`, `save_data(bytes, dest, ..)` → `Result<String>` |
| `delete()/deleteRecursive($path, $callback)` | `delete(path)`, `delete_recursive(path, &mut \|p\| ..)` |
| `prepareDirectory(&$dir, $options)` | `prepare_directory(&mut String, PrepareDirectory::CREATE_DIRECTORY \| PrepareDirectory::MODIFY_PERMISSIONS)` |
| `getDestinationFilename($dest, $fileExists)` | `get_destination_filename(dest, FileExists::Error)` → `Ok(None)` for PHP `FALSE` |
| `createFilename($basename, $dir)` | `create_filename(basename, dir)` (`name_0.ext`, `name_1.ext`, ...) |
| `dirname()`, `basename()` (deprecated), `realpath()`, `tempnam()`, `chmod()`, `mkdir()`, `rmdir()`, `unlink()`, `getTempDirectory()` | same names in snake case |
| `Unicode::validateUtf8()` check of names | `file_system::check_filename_bytes(bytes)` |
| `file_url_generator` | `FileUrlGenerator::new(&wrappers, &ctx)`: `generate_string()`, `generate_absolute_string()`, `transform_relative()` |
| `FileUploadSanitizeNameEvent` + listeners | `upload::sanitize_filename(name, "jpg png", &SanitizeConfig, transliterate)` |
| `FileExtension`, `FileSizeLimit`, `FileNameLength` | `upload::validate(&FileCandidate, &[FileConstraint::..])` → messages (HTML) |
| `ByteSizeMarkup::create($size)` | `upload::format_size(size)` |
| `tempstore.private` / `tempstore.shared` | `TempStoreFactory::new(kv_factory, lock, time, settings.tempstore_expire)`, `.private(collection, CurrentUser{uid}, session)`, `.shared(collection, owner, user, session)` |
| `PrivateTempStore::get/set/getMetadata/delete` | same names; `delete()` → `bool` |
| `SharedTempStore::get/getIfOwner/set/setIfNotExists/setIfOwner/getMetadata/delete/deleteIfOwner` | same names in snake case |
| `TempStore\Lock` | `TempStoreLock { owner_id, updated }` |
| `LockBackendInterface` | `rupal_keyvalue::LockBackend` (async trait; `DatabaseLockBackend` implements it) |
| `keyvalue.expirable` factory | `KeyValueExpirableFactory` trait; `DatabaseExpirableFactory::new(conn, time)` |
| `private_key` | `PrivateKey::new(Arc<State>)`: `get()`, `set()`, `create()` |
| `csrf_token` | `CsrfTokenGenerator::new(private_key, hash_salt)`: `get(&session, value)`, `validate(&session, token, value)` |
| `http_client_factory` / `http_client` | `ClientFactory::new(settings.http_client_config)`, `from_options(&HttpClientConfig)` → `reqwest::Client` |

Example:

```rust
let wrappers = Arc::new(StreamWrapperManager::from_settings(&settings, app_root));
let fs = FileSystem::new(wrappers.clone(), &settings);
let mut dir = "public://styles".to_owned();
fs.prepare_directory(&mut dir, PrepareDirectory::CREATE_DIRECTORY | PrepareDirectory::MODIFY_PERMISSIONS);
let uri = fs.save_data(b"...", "public://styles/a.png", FileExists::Rename)?; // public://styles/a_0.png if a.png exists
let url = FileUrlGenerator::new(&wrappers, &UrlContext::new("https://example.com")).generate_string(&uri)?;
// "/sites/default/files/styles/a_0.png"

let name = sanitize_filename("my file.php", "", &SanitizeConfig::default(), None)?;
assert_eq!(name.filename, "my file.php_.txt");

let store = tempstore_factory.private("node_preview", CurrentUser { uid: 1 }, session.clone());
store.set("abc", json!({"title": "Draft"})).await?;
```

## Behavior notes

- Stream wrappers: `public`, `temporary`, `assets` always; `private` only with
  `file_private_path` (like `CoreServiceProvider`). `assets` is hidden (`LOCAL_HIDDEN`),
  like `temporary`. External URLs: public and assets `"$base_url/<path>/<encoded target>"`
  (or `file_public_base_url`), private `"$base_url/system/files/<target>"`, temporary
  `"$base_url/system/temporary?file=<target>"`. Encoding: `UrlHelper::encodePath()`;
  private paths also encode `.` and `..` segments like Drupal's `UrlGenerator`.
- `realpath()` refuses paths outside the wrapper directory (`..`, symlinks) and public
  paths inside the private directory. The check is a string prefix check, like PHP
  (`/files2` passes a check for `/files`; same as PHP).
- `normalizeUri()` keeps a leading `..` and stops there (`public://a/../../b/../c` →
  `public://../b/../c`), like PHP. `$settings['file_sa_core_2023_005_schemes']` is not
  supported.
- `saveData()` leaves its temporary file when the move fails (PHP does the same).
- `tempnam()` names are the prefix (max 63 characters) and 19 random characters, mode
  0600, like PHP 8.5.
- `prepareDirectory()` writability: a directory is writable when any write bit is set
  (Rust has no `access(2)` without `unsafe`). Root and the owner see the same result as
  PHP; other users can differ.
- Upload names: the listeners run in the PHP order: UTF-8 repair (`ensure_valid_utf8`),
  `file.settings` sanitization, then the system security rules (unsafe characters →
  `_`, dot files, leading `-`, `unnamed`, insecure extensions → `.php_.txt` when `txt`
  is allowed or no list is given, munging of inner extensions). With
  `filename_sanitization.transliterate` the caller passes a transliteration function;
  `None` keeps the text (the Rust transliteration is being ported in `rupal-component`).
- TempStore items are JSON `{"owner", "data", "updated"}` in `key_value_expire` (PHP:
  serialized `stdClass`). Rupal cannot read TempStore items that PHP wrote (objects
  are refused): after a switch from PHP, users lose unsaved
  Layout Builder edits. Owners compare with PHP 8 `==` (`1 == "1"`). Exception: the
  Views UI collection `tempstore.shared.views` is read and written in PHP's format (a
  serialized `stdClass` holding a `ViewUI` object) by `rupal_module_views_ui::ui`, with a
  class allowlist.
- `PrivateKey` reads the key that PHP stored (serialized string), so CSRF tokens are the
  same in PHP and Rupal for the same session seed, key and hash salt.
- HTTP client: defaults `timeout` 30 s, TLS verification on, user agent
  `Drupal/12.0.0-rc1 (+https://www.drupal.org/) Rupal/<version>` (PHP:
  `... GuzzleHttp/7`). The `Drupal/<version>` part stays because remote services
  (update status, oEmbed, feeds) identify Drupal by it; `Rupal/<version>` replaces the
  Guzzle token so a server can tell the two apart. Settings and caller options are
  merged like `NestedArray::mergeDeep()` (`proxy.no` lists are appended). Without a
  proxy in the settings, the system proxy variables apply; with one, only the settings.
  `timeout = 0` means no timeout (Guzzle).

## Services

| Service ID | Rust type | Provider |
|---|---|---|
| `stream_wrapper_manager` | `StreamWrapperManagerService` | core, from `settings` (app root = working directory) |
| `file_system` | `FileSystemService` | core |
| `http_client_factory` | `HttpClientFactoryService` | core, from `settings` |
| `http_client` | `HttpClientService` (`reqwest::Client`) | core |
| `private_key`, `csrf_token` | `PrivateKeyService`, `CsrfTokenService` | core; need `state` |
| `tempstore.private`, `tempstore.shared` | `PrivateTempStoreService`, `SharedTempStoreService` | core; need `keyvalue.expirable`, `lock` |
| `state`, `lock`, `keyvalue.expirable` | `StateService`, `LockService`, `KeyValueExpirableService` | declared only: no provider until a `database` service exists |

## Fixtures and pass rates

`crates/rupal-file/tests/fixtures/file.json` (`generate.sh` → `generate.php` in the
DDEV site `rupal-ref`; the script makes and removes `public://rupal-fx-<pid>` and
`public://rupal-ops-<pid>`, and changes `file.settings`/`system.file` for some
sanitization cases and restores them). `crates/rupal-keyvalue/tests/fixtures/<driver>/tempstore.json`
(`generate-tempstore.sh` → `tempstore.php`, prefix `rupal_test_ts_`).
`crates/rupal-keyvalue/tests/fixtures/csrf.json` (split from `file.json` by `generate.sh`).

| Test | Cases | Pass |
|---|---|---|
| URI functions: getScheme, getTarget, isValidUri, normalizeUri, dirname, basename | 78 | 78 |
| getDestinationFilename (3 modes) and createFilename with existing files | 85 | 85 |
| External URLs and `file_url_generator` strings | 45 | 45 |
| File operation sequence (results, exceptions, directory listings) | 31 | 31 |
| Upload name sanitization (4 config variants × 50 names × 8 extension lists) | 1600 | 1600 (with rupal-component transliteration, langcode en) |
| Upload names that are not UTF-8 (`ensureValidUtf8Filename` + all listeners) | 10 | 10 |
| Validation constraints and `ByteSizeMarkup` | 46 | 46 |
| CSRF tokens (fixed key, seed, hash salt), validate | 7 | 7 |
| TempStore sequence: results + final `key_value_expire` rows + `semaphore` count | 31 per driver | MySQL, MariaDB, PostgreSQL, SQLite: 31/31 |
| PHP `system.private_key` of the reference sites readable | 3 sites | 3 |

Plus behavior tests (`rupal-file/tests/behavior.rs`: modes, symlinks, containment,
services) and a local HTTP server test (`rupal-http-client/tests/local_server.rs`:
user agent, override, timeout, proxy, no-proxy, services).

Run the live tests as in `cache-keyvalue.md` (`RUPAL_TEST_*_URL`), then
`cargo test -p rupal-keyvalue --test tempstore -- --nocapture`.

## Uploads

| PHP | Rupal |
|---|---|
| `rfc1867.c` (`$_POST`, `$_FILES` of a `multipart/form-data` body) | `rupal_http::multipart::parse()` / `store()` / `cleanup()` |
| `php.ini` `upload_max_filesize`, `post_max_size`, `max_file_uploads` | `rupal_kernel::UploadLimits` (`Settings::upload_limits`; `$settings['rupal_upload_max_filesize']`, ..., `RUPAL_UPLOAD_MAX_FILESIZE`, ...) |
| `Environment::getUploadMaxSize()` | `UploadLimits::upload_max_size()` |
| `$request->files` (`FileBag`, `UploadedFile`) | `ControllerRequest::files`: `rupal_file::uploaded::UploadedFiles::get(&["files", "user_picture_0"])` |
| `FileUploadHandler::handleFileUpload()` (form uploader, `FileExists::Rename`) | `rupal_module_file::save_upload(&UploadContext, &UploadTarget, &UploadedFile)` → `Ok(Ok(FileRecord))` or `Ok(Err(violations))` |
| `ManagedFile::valueCallback()` + `submit()` (remove button) | `rupal_module_file::managed::resolve()` (call it before the form build) |
| `FileUsageBase::add()` (a used file becomes permanent) | rupal-entity `save`: `file_usage_add()` + `file_set_permanent()` |
| `File::delete()` | `rupal_module_file::delete()` |
| `getimagesize()` (GD toolkit) | `rupal_module_file::toolkit::image_info()` (PNG, GIF, JPEG, WebP) |
| `[date:custom:Y]` in `file_directory` | `rupal_module_file::replace_date_tokens(text, request time, timezone)` (other tokens: not implemented) |
| `image_image` widget markup | `rupal_module_image::widget::markup()` |

Rules: a body over `post_max_size` (by `Content-Length`) is not read: empty post and files,
like PHP (Drupal then renders the form as not submitted). Temporary upload files are deleted at
the end of the request unless a handler moved them. The browser journey is
`parity/journeys/file` (README there).

## Private file downloads

`/system/files/<path>`: `PathProcessorFiles` (rupal-http `routes.rs`) makes it the route
`system.files` with the query parameter `file=<path>`; `FileDownloadController::download()` is in
`rupal-module-file` (`download.rs`). The URI is `<scheme>://<file>` (scheme `private`),
normalized; an unknown scheme or a missing file is a 404 (a `.txt`, `.png`, ... path gets the
Fast404 page of `system.performance:fast_404`). Then `hook_file_download()` of the enabled
modules in module order:

| Module | Answer |
|---|---|
| `system` | `-1` for `.`/`..` segments |
| `file` | the `file_managed` row of the URI; temporary without usage, other owner: `-1`; no reference (`rupal_entity::access::file_references()`): none; else `download` access (view access of a referencing entity and of its field): `Content-Type`, `Content-Length`, `Cache-Control: private`, or `-1` |
| `image` | `styles/<style>/<scheme>/...`: the original's hooks decide (`Content-Type`/`Content-Length` of the derivative), else `-1`; the preview image |
| `editor` | files with `editor` usage: view access of a referencing entity |
| `config` | `temporary://config.tar.gz`: 501 (not ported) |

Any `-1` or no headers: 403 (a controller's exception: `UNCACHEABLE (poor cacheability)`). Else
the file, headers merged (lower case, later modules win) plus `Last-Modified` (file mtime),
`Accept-Ranges: bytes`, `charset=utf-8` for `text/*`, `Cache-Control: private` when no hook set
one. Not ported: `file_additional_public_schemes`, a reference held only by a past revision
(501), usages by entity types Rupal does not define (501), private image style derivatives
(`image.style_private`: token checked, then 501). Parity: (15/15 on the SQLite scratch site).

## Gaps (later tasks)

- Not ported: `module://`, `theme://` wrappers; `scanDirectory()`; `HtaccessWriter`,
  `ProtectedDirectory`; MIME type guessing beyond the common extensions (`rupal_module_file::mime_type()`);
  `hook_file_url_alter()`; the upload lock and the anonymous session list of
  `FileUploadHandler`. Done since: the AJAX upload callback of `managed_file` for the user
  picture ([form.md](form.md)) and image style derivatives ([modules/image.md](modules/image.md)).
- `FileSizeLimit` user quota needs `spaceUsed()` from the file entity storage: the caller
  passes `FileCandidate::space_used`.
- No provider for `state`, `lock`, `keyvalue.expirable` (needs a `database` service).
- TempStore and CSRF use the traits `TempStoreSession` and `CsrfTokenSeed`;
  `rupal_session::Session` implements both (see `session-auth.md`).
- Guzzle middleware and other Guzzle request options.
