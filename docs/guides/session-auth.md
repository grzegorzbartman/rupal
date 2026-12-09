# Sessions, passwords and authentication

Crates: `rupal-password` (no database, no async), `rupal-session` (sessions, accounts,
authentication). (sessions Rust format, passwords PHC), section 4.2
("Sessions, auth", "Passwords"), phase 4 task 3 (part).
Drupal source: `core/lib/Drupal/Core/{Password,Session}`, `core/modules/phpass`,
`core/modules/user/src/{UserAuthentication.php,UserFloodControl.php,Form/UserLoginForm.php,Authentication/Provider/Cookie.php}`.

Why two crates: password hashing is needed without sessions (installer, `rupal`
CLI `user:password`, importer checks) and has no database or async code. Sessions and
authentication need the database, flood, config and the password crate.

## Rules

- Shared types: time is `rupal_kernel::TimeInterface`, crypto is
  `rupal_component::crypt`, flood is `rupal_keyvalue::DatabaseFlood`, config is
  read with `rupal_config::DatabaseStorage`. Do not add others.
- Passwords are bytes (`&[u8]`, PHP strings). Hashes are PHC strings, the same as PHP.
- Session data is JSON (Rust format). A row that PHP wrote is not read: the user gets
  a new, empty session (logged out). Users log in again after the switch.
- Never log or store a session ID: the table holds `Crypt::hashBase64(id)`.

## API mapping

| Drupal (PHP) | Rupal |
|---|---|
| `password` (`PhpPassword('argon2id', [])`) | `rupal_password::PhpPassword::default()`; `PhpPassword::new("2y", PasswordOptions { cost: Some(12), .. })` |
| `phpass.password` (decorator) | `PhpassHashedPassword::new(PhpPassword::default())` |
| `PasswordInterface::hash/check/needsRehash` | `PasswordInterface::hash(&[u8]) -> Result<String, PasswordError>`, `check(&[u8], &str)`, `needs_rehash(&str)` |
| `password_hash()`, `password_verify()`, `password_needs_rehash()` | same names, free functions |
| `session.storage.options` | `SessionOptions` (defaults of `core.services.yml`) |
| `session_configuration` | `SessionConfiguration::new(options)`: `name(&RequestInfo)`, `cookie_domain()`, `options()`, `has_session()` |
| `session_handler.storage` (`SessionHandler`) | `SessionHandler::new(conn, time)`: `read`, `write(id, uid, hostname, data)`, `destroy`, `gc(lifetime)`, `schema_definition()` |
| `session_manager` (+ `NativeSessionStorage`, `WriteSafeSessionHandler`) | `SessionManager::new(handler, configuration, time, settings.session_write_interval)`: `start(&req, cookie_fn)`, `save(&session, &req, client_ip) -> SessionCookie`, `regenerate`, `destroy`, `delete_all(uid)` |
| `session` (`$session->get/set/has/remove/clear`) | `Session::get/set/has/remove/clear` (`serde_json::Value`), `uid()`, `add_flash/take_flashes` |
| `MetadataBag::getCsrfTokenSeed()` | `impl rupal_keyvalue::CsrfTokenSeed for Session` |
| TempStore `$session->get/set` | `impl rupal_keyvalue::TempStoreSession for Session` |
| `AccountInterface`, `UserSession`, `AnonymousUserSession`, `AccountProxy` | `account::{AccountInterface, UserSession, UserSession::anonymous(), AccountProxy}`; `AccountProxy::current_user()` gives `rupal_keyvalue::CurrentUser` |
| `user.auth` (`lookupAccount`, `authenticateAccount`) | `UserAuthentication::new(conn, Arc<dyn PasswordInterface>)` |
| `UserLoginForm::validateAuthentication()` + `validateFinal()` with `user.flood_control` | `UserLogin::new(auth, flood, FloodConfig::load(&conn).await?).login(name, pass, ip) -> LoginResult` |
| `user_login_finalize()` (session part) | `auth::finalize_login(&manager, &session, &account)` |
| `Cookie::getUserFromSession()` | `auth::user_from_session(&conn, &session)` |

Example (one request):

```rust
let req = RequestInfo { host: "example.com".into(), base_path: String::new(), secure: true };
let session = manager.start(&req, |name| cookies.get(name).cloned()).await?;
if let Some(user) = user_from_session(&conn, &session).await? {
    current_user.set_account(Arc::new(user));
}
// ... handle the request; forms call csrf.get(session.as_ref(), "form_token") ...
let cookie = manager.save(&session, &req, client_ip).await?;
if let Some(h) = cookie.header_value(time.current_time()) { response.append("Set-Cookie", h); }
```

## Behavior notes

- Passwords: argon2id `m=65536,t=4,p=1`, 16-byte salt, 32-byte hash, version 19, PHC
  string: `$argon2id$v=19$m=65536,t=4,p=1$<salt>$<hash>` (PHP's defaults). Passwords
  over 512 bytes are refused (`hash()` error, `check()` false). The encoded string is
  parsed like libargon2 `decode_string()` (version optional = 0x10, minimal decimals,
  base64 without padding and with zero unused bits). bcrypt is a port of
  crypt_blowfish: `$2a$` (safety key setup), `$2x$` (sign-extension bug), `$2b$`/`$2y$`;
  the password is a C string (bytes after a NUL are ignored by `crypt()`; `password_hash()`
  refuses NUL), 72-byte limit, the last salt character is normalized.
- `needs_rehash()`: other algorithm (by the identifier between the first two `$`, like
  PHP), other argon2 parameters (`sscanf` semantics: missing fields are 0), other bcrypt
  cost. Phpass hashes always need a rehash; `authenticate_account()` then stores the new
  argon2id hash in `users_field_data.pass`.
- phpass: `$S$` (SHA-512), `$P$`/`$H$` (MD5), 2^7..2^30 rounds, 8-character salt,
  hash cut at 55 characters; `U$` + hash: the password gets an extra `md5()` first
  (Drupal 6 hashes upgraded by `user_update_7000()`); `U$` + another format goes to the
  core service with the MD5 password, like PHP.
- Cookie name: `SESS` (HTTP) or `SSESS` (HTTPS) + the first 32 hex characters of
  `sha256(cookie_domain)` when `cookie_domain` is set, else of
  `host . base_path . name_suffix` with a trailing `/core` removed. Cookie domain:
  `cookie_domain` or `.<host>`, dropped when it has fewer than 3 dot parts or is an IPv4
  address. Reference site: `SESS2d2a60a61c691c2c9a9329fbdaf99d30` for
  `http://rupal-ref.ddev.site`.
- Cookie: `<name>=<id>; expires=<HTTP date>; Max-Age=2000000; path=/; domain=...; secure (HTTPS); HttpOnly; SameSite=Lax`.
- Lazy start: without a cookie, no row and no cookie until the session holds an attribute
  or a flash message. The metadata bag (with the CSRF seed) alone does not keep a session
  (PHP `isSessionObsolete()`): anonymous CSRF tokens are not stable across requests,
  like PHP.
- Strict IDs: a cookie with a malformed ID, an unknown ID or data that is not Rupal JSON
  gives an empty session that gets a new ID when it is saved; the old cookie is deleted
  if nothing is stored.
- Writes: only when the JSON changed (`WriteSafeSessionHandler`); the metadata time `u`
  changes when `now - u >= session_write_interval` (180 s), so an unchanged session row
  (and its `timestamp`) is updated at most every 180 s. `timestamp` is the request time,
  `hostname` the client IP, `uid` the session attribute `uid`.
- GC: on `start()` with probability `gc_probability/gc_divisor` (1/100), rows with
  `timestamp < request_time - gc_maxlifetime` (200000 s) are deleted.
- `regenerate()` (login): the old row is deleted, the metadata stamped new (new CSRF
  seed), a new ID is sent on save.
- Login checks (`UserLogin::login`): password trimmed; IP flood (`user.failed_login_ip`,
  50 per 3600 s) before the lookup; blocked user → `Blocked`; per-user flood
  (`user.failed_login_user`, identifier `<uid>-<ip>` or `<uid>` with `uid_only`, 5 per
  21600 s) with PHP's two-step check; on failure the IP event and the user event are
  registered; on success the user events are cleared unless there were none.
- User lookup: the user name compares case-insensitively (`LIKE` with the escaped name,
  `ILIKE` on PostgreSQL), like the entity query.

## Fixtures and pass rates

`crates/rupal-password/tests/fixtures/` (`generate.sh` → `passwords.php` in `rupal-ref`,
`rupal-ref-postgres`, `rupal-ref-mariadb`; `generate.sh verify` makes PHP check hashes
that Rupal made), `crates/rupal-session/tests/fixtures/session.json` (`generate.sh` →
`session.php`). The scripts only read the sites.

| Test | Cases | Pass |
|---|---|---|
| PHP hashes (32 passwords incl. empty, unicode, NUL, non-UTF-8, 71/72/73/512/513 bytes × argon2id default/custom, argon2i, bcrypt cost 4/12, crypt `$2a$`/`$2b$`/`$2x$`, phpass `$S$` 7/D, `$P$`, `$H$`, `U$S$`, `U$P$`; 31 malformed): check, check wrong password, core check, `password_verify`, `needsRehash` argon2id and bcrypt | 471 hashes × 6 | 2814/2826 (12 accepted: `$1$`, `$5$`, `$6$`, DES) |
| PHP refusals (`hash()` false over 512 bytes, `ValueError` for NUL in bcrypt) | 64 | 64 |
| Real `users_field_data.pass` of the 3 reference sites (`admin`) | 3 | 3 |
| Rupal hashes checked by PHP 8.5 `password_verify()` + `needsRehash()` (argon2id default and m=2048/t=2/p=2, argon2i, bcrypt) | 118 | 118 |
| Openwall crypt_blowfish vectors (`$2a$`/`$2b$`/`$2x$`/`$2y$`, 8-bit passwords) | 17 | 17 |
| Session cookie name, domain, secure flag (18 hosts × 5 base paths × HTTP/HTTPS × 6 option variants) | 1080 | 1080 |
| `sid` = `Crypt::hashBase64()`; `sessions` schemaDefinition; container defaults | 7 + 1 + 1 | all |
| Live: session lifecycle, auth + flood, `admin`/`admin` on the real site (read only), `sessions` columns vs PHP's table | SQLite, MySQL 8.0, MariaDB 10.11, PostgreSQL 18 | all (columns compared on MySQL; the other sites have no `sessions` table yet) |

### Run the live tests

```sh
port() { su - dev -c "cd ~/$1 && ddev describe -j" | python3 -c 'import json,sys; print(json.load(sys.stdin)["raw"]["dbinfo"]["published_port"])'; }
export RUPAL_TEST_MYSQL_URL=mysql://db:db@127.0.0.1:$(port rupal-ref)/db
export RUPAL_TEST_MARIADB_URL=mysql://db:db@127.0.0.1:$(port rupal-ref-mariadb)/db
export RUPAL_TEST_PGSQL_URL=postgres://db:db@127.0.0.1:$(port rupal-ref-postgres)/db
cargo test -p rupal-session --test live -- --nocapture
```

Writes go to tables with the prefix `rupal_test_sess_` (dropped at the end). The real
`users_field_data`, `user__roles`, `config` and `sessions` tables are only read.

### Accepted differences

- `password_verify()` accepts `crypt()` formats that Drupal never writes: MD5-crypt
  `$1$`, SHA-crypt `$5$`/`$6$`, DES and extended DES. Rupal returns `false` for them.
- Session data is JSON, not PHP `serialize()`; session IDs are
  `Crypt::randomBytesBase64(32)` (43 characters), PHP's are 32 hex characters
  (`session.sid_length` 32, `sid_bits_per_character` 4). Both are accepted in a cookie.
- `drupal_valid_test_ua()` (simpletest cookie prefix) is not ported.

## Gaps (later tasks)

- Done in other crates since: cookie parsing and `Set-Cookie` (`rupal-http` session layer), the `users_field_data.login` update and the login log entry (`modules/user`),
  permissions and access policies (`rupal-access`).
- Not ported: client IP from trusted proxies, `AccountSwitcher`, `hook_user_login`, the
  `basic_auth` provider, `UserFloodEvent` dispatch, the password generator,
  `PasswordInterface` as a typed service.
- After a rehash, the user entity cache and the `user:<uid>` cache tag are not
  invalidated; `changed` is not updated.
- Session data of other "bags" (Symfony attribute namespaces) are plain attributes.
