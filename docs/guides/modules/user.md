# Module `user`

Crate: `modules/user` (package `rupal-module-user`, Drupal module name `user`).
Source: `core/modules/user` of Drupal 12.0.0-rc1 (`src/Form/{UserLoginForm,UserPasswordForm,UserLogoutConfirm}.php`,
`src/Controller/UserController.php`, `src/Plugin/Block/UserLoginBlock.php`, `src/UserViewBuilder.php`,
`src/LoginFinalizer.php`, `src/LogoutFinalizer.php`, `src/Authentication/Provider/Cookie.php`,
`src/Hook/UserThemeHooks.php`), `core/lib/Drupal/Core/Entity/Controller/EntityViewController.php`,
`core/lib/Drupal/Core/Form/ConfirmFormBase.php`.
Related:
[page.md](../page.md), [form.md](../form.md), [http.md](../http.md), [session-auth.md](../session-auth.md).

## Routes

| Route | Path | PHP | Rupal (`controllers.rs`) |
|---|---|---|---|
| `user.login` | `/user/login` | `_form: UserLoginForm` | `UserLoginController`: `rupal_form::user::UserLoginForm` with the request's session, flood and `user.auth`; after a login: `users_field_data.login` updated (and `cache_entity` item `values:user:<uid>` deleted), `?check_logged_in=1` added to the redirect (`Cookie::addCheckToUrl()`) |
| `user.pass` | `/user/password` | `_form: UserPasswordForm` | `UserPasswordController` (the current user's mail for authenticated users) |
| `user.logout.confirm` | `/user/logout/confirm` | `_form: UserLogoutConfirm` | `UserLogoutConfirmController` + `logout::UserLogoutConfirm` (`ConfirmFormBase` build, submit: `finalize_logout()`, redirect `<front>`); the form `#title` is the page title |
| `user.logout` | `/user/logout` | `UserController::logout` | `UserLogoutController`: `finalize_logout()` and 302 to `<front>`; without a valid `?token=` rupal-http redirects to the confirm form (`CsrfExceptionSubscriber`) |
| `user.page` | `/user` | `UserController::userPage` | `UserPageController`: 302 to `entity.user.canonical` of the current user (anonymous: 302 to `/user/login` by `AccessDeniedSubscriber` in rupal-http) |
| `entity.user.canonical` | `/user/{user}` | `_entity_view: user.full` | `UserViewController` (`entity_view.user`; the view mode from `_entity_view`): `view::view_user()` (`#theme user`, cache tags `user_view`, `user:<uid>`, `#contextual_links`), canonical and shortlink head links, title = the user name (`userTitle()`) |
| `user.reset` | `/user/reset/{uid}/{timestamp}/{hash}` | `UserController::resetPass` | `reset::UserResetController`: logged in as the same user: log out, 302 to the same link; as another user: warning (valid link) or error, 302 to `<front>`; else `determineErrorRedirect()` (blocked/unknown user: `PageError::AccessDenied` → `system.403`; expired or used: error, 302 to `user.pass`), `pass_reset_hash`/`pass_reset_timeout` in the session, 302 to `user.reset.form` |
| `user.reset.form` | `/user/reset/{uid}` | `UserController::getResetPassForm` | `reset::UserResetFormController` + `UserPasswordResetForm` (`user_pass_reset`): reads and removes the session values (none: 403), "Reset password" with the expiry date (medium format, site time zone) or "Set password" for a first login, `#action` = `user.reset.login` |
| `user.reset.login` | `/user/reset/{uid}/{timestamp}/{hash}/login` | `UserController::resetPassLogin` | `reset::UserResetLoginController`: the checks again, flood clears, login (`Session opened`, last login time, `check_logged_in`), log entry, message, `pass_reset_<uid>` token, 302 to the edit form with `?pass-reset-token=` |
| `entity.user.edit_form` | `/user/{user}/edit` | `_entity_form: user.default` (`ProfileForm`) | `account_form::UserEditController` + `UserForm` (`user_form`): account fields with PHP's field access, `password_confirm`, roles, status, language container, time zone select (PHP's zone list, `crates/rupal-form/data/timezones.txt`), `user_picture` image widget with uploads (empty or one file, link, Remove, preview), default_admin content form layout; validation and save through rupal-entity (argon2id hash, sessions of the user deleted on a new password) |
| `entity.user.collection` | `/admin/people` | `_entity_list: user` (`UserListBuilder`; views' `user_admin_people` takes the route over when views is enabled) | `list::UserListController` (2026-12-04): users without uid 0, 50 a page, `tableSort()` on the header specifiers (username, status, member for (default, descending), last access), role labels sorted, `formatTimeDiffSince()` with its `max-age`, `never`, edit (with the destination) and view operations by `user_access()`; equal to PHP on 7/7 pages of the minimal scratch site (pages, every sort) |
| `user.admin_create` | `/admin/people/create` | `_entity_form: user.register` (`RegisterForm`) | `account_form::UserRegisterController`: `UserForm` with `register`, create access = `administer users`, help text (`UserHooks::help()`); "Notify user of new account" sends `register_admin_created` |
| `user.edit`, `user.well-known.change_password` | `/user/edit`, `/.well-known/change-password` | `UserController::userEditPage` | `cancel::UserEditPageController`: 302 to the current user's edit form |
| `entity.user.cancel_form` | `/user/{user}/cancel` | `_entity_form: user.cancel` (`UserCancelForm`) | `cancel::UserCancelController`: the four methods of `cancelMethods()`, the confirmation mail (`users_data` `cancel_method`/`cancel_notify`, `cancel_confirm` mail, log entry) or `AccountCancellation::cancel()` through the no-JS batch (comment's and node's `hook_user_cancel()`/`hook_user_predelete()`, node's `NodeBulkUpdate` set above ten nodes, block with `User::postSave()`, delete, messages, `user` log notices) |
| `user.cancel_confirm` | `/user/{user}/cancel/confirm/{timestamp}/{hashed_pass}` | `UserController::confirmCancel` | `cancel::ConfirmCancelController`: 403 without cancellation data, the expired-link error and 302 to the cancel form, else the batch with the redirect to `<front>` |
| `user.multiple_cancel_confirm` | `/admin/people/cancel` | `_form: UserMultipleCancelConfirm` | `cancel::UserMultipleCancelController`: the accounts of the private tempstore `user_user_operations_cancel` (written by the `user_cancel_user_action` bulk action of `user_admin_people`, `modules/views/src/render.rs`), user 1 refused, the batch |
| `entity.<bundle type>.entity_permissions_form` | `.../permissions` of node types, vocabularies, block and media types | `_form: EntityPermissionsForm` | `permissions::EntityPermissionsController`: `UserPermissionsForm` with the permissions whose config dependencies name the bundle or config that depends on it |
| `user.register` | `/user/register` | `_entity_form: user.register` | `account_form::UserRegisterController` for visitors: `RegisterForm` after `user.settings:register` (`admin_only`: 403; `visitors`: active account, logged in unless `verify_mail`; `visitors_admin_approval`: blocked account, the pending mails to the visitor and the site mail) and `verify_mail` (no password fields, a generated password, the welcome mail with the one-time link); 302 to `/user/{uid}/edit` for logged-in users (rupal-http). Proof: `crates/rupal-cli/tests/user_register.rs`, `parity/journeys/user-register` (324/324 fields equal) |

`LogoutFinalizer::finalizeLogout()` is `SessionManager::destroy()`: the session row and all data
(flash messages too) are deleted and the cookie is removed (`Max-Age=0`); before that the
"Session closed for %name." entry is logged (`log.rs`, the `user` channel). Not ported:
`hook_user_login()`/`hook_user_logout()`. `UserRequestSubscriber::onKernelTerminate()` is in
rupal-http (`update_last_access()`: `users_field_data.access` of the session's user when it is
older than `session_write_interval`).

## Block, view, preprocess

- `user_login_block` (`block.rs`): `blockAccess()` (anonymous, not on `user.login`/`user.logout`),
  the user links (`user.settings:register` from the page config), and the form through a
  request-bound lazy builder (`Drupal\user\Plugin\Block\UserLoginBlock::buildForm`, hook
  `RequestCallbacks`): name/pass `#size` 15, no autofocus, `#action` =
  `form_action_p_4r8ITd22yaUvXM6SzwrSe9rnQWe48hz9k1Sxto3pBvE` with its lazy builder (the
  `<current>?destination=` URL, registered by rupal-page). The lazy element is
  `content.user_login_form`: default_admin's `block--user-login-block.html.twig` prints
  `content.user_login_form` and reads `content.user_links['#items']`, so `content` itself
  cannot be lazy.
- The user view (`view.rs`): the display `core.entity_view_display.user.user.full` (else
  `default`); only an empty `user_picture` is supported. A user picture, `member_for` or other
  components answer 501 (image formatter, time-diff formatter not ported).
- `UserThemeHooks::preprocessUser()` and the `user` part of `contextual_preprocess()`
  (`contextual-region` class when the account has `access contextual links`), registered with
  the hook `RenderSetup` (modules/node registers a `preprocessUser` without the
  contextual class for node pages: the user module's registration runs later and wins).
- In rupal-page: `logged_in`/`is_admin` of the html template
  (`user_template_preprocess_default_variables_alter()`), `drupalSettings.user.uid` as a string
  for logged-in users (PHP `UserSession::id()`).

## Parity

```sh
# rupal serve on 127.0.0.1:8088 (docs/guides/http.md), then:
scripts/parity-html.sh
```

Scenarios `parity/scenarios-html/020-user-anonymous.yml` and `parity/scenarios-html-admin/030-user-pages.yml`; the admin
scenario logs in through the real login form on both sites (POST `/user/login`, 303) and logs
out through the logout confirm form. The harness masks the captured base URL (absolute URLs of
redirect pages). Check the reference site's `sessions` count before and after.

Result on 2026-12-02 after the merge with the node and menu work (standard profile, MySQL,
aggregation off, `RUPAL_HASH_SALT` from `settings.ddev.php`): `scripts/parity-html.sh` (error,
node and anonymous user pages): **No differences**; `SCENARIOS=parity/scenarios-html-admin`:
the user scenario has 9 of 12 files equal, the 3 others differ only outside `<main>`:

| Page | Anonymous | Admin |
|---|---|---|
| `/user/login` | equal (200) | equal (302 to `/user/1`) |
| `/user/password` | equal (200) | `<main>` equal; page differs outside it |
| `/user/1` | equal (403 page with the login block) | `<main>` equal; page differs outside it |
| `/user` | equal (302) | equal (302) |
| `/user/logout` | equal (302 to `/`) | equal (302 to `/user/logout/confirm`) |
| `/user/register` | equal (403) | — |
| `/user/logout/confirm` | — | `<main>` equal; page differs outside it |
| error pages (`010-error-pages`) | 4/4 equal | — |

The admin page differences are not user module parts: the navigation module (`page_top`
toolbar, its CSS/JS), BigPipe (`<noscript>` no-JS redirect, placeholders and replacement
scripts), the contextual module (`drupalSettings.contextual`, CSS), and therefore the JS order.

Live test: `RUPAL_TEST_MYSQL_URL=mysql://db:db@127.0.0.1:<port>/db cargo test -p rupal-module-user --test live_login`
(login, user page, logout with a wrong and a right CSRF token; the `sessions` count is the same
before and after).

## One-time login and edit form journeys

`parity/journeys/user/` (README there): `run-reset.sh` (14 reset cases and the password
request with `system.mail` = `test_mail_collector`) and `run-edit.sh` (edit pages, time zone
change, password mismatch, taken name, new password through the reset token, email change
without the current password) and `run-register.sh` (admin creates `ureset-new`: invalid
post, create, login with the new password; the user is deleted afterwards) on the shared
reference DB with the fixed clock. Result on
2026-12-02: every status, masked `Location`, `<main>`, the collected mail (same login hash),
the `users_field_data` rows (password hash masked to the algorithm), `flood` rows and `user`
log entries equal to PHP. `<main>` of `/user/1/edit` and `/user/2/edit` as admin: equal.
Only difference seen: the help block BigPipe placeholder of a PHP page with a cold render
cache (equal on a second run).

`cargo test -p rupal-module-user --test timezone_options`: the 420 time zone options
(`- None selected -`, regions, `UTC`) equal PHP's select.

## Gaps

- Messages go to the session messenger and are printed on the page after the controller ran:
  a failed login (`POST /user/login` with a wrong password) gives a `<main>` equal to PHP
  (checked by hand; each failed login writes two `flood` rows, deleted again by `fid`).
- Help block: a stand-in in rupal-page (empty on the user routes); the local tasks are the real
  ones of the menu work, except that the user page hides them for users with the navigation
  top bar (stand-in for `NavigationHooks::blockBuildLocalTasksBlockAlter()`).
- modules/node still registers a `preprocessUser`/`preprocessUsername` for node pages; they
  belong in modules/user (the user module's `preprocessUser` overrides the node one).
- The login block on another page (2026-12-07): a submit through the block
  enforces the form's redirect (`ControllerRequest::enforce_response()`, sent by rupal-http in
  place of the page: `EnforcedFormResponseSubscriber`), with `finish_login()` (log entry, last
  login, `check_logged_in`). Journey `parity/journeys/user/login_block.py` (scratch site, PHP
  then the restored dump on Rupal): view, the wrong password's message, the after-login page
  with `hook_user_login()`'s time zone message, logout and the `Session opened/closed` rows equal.
  The three differences found on 2026-12-07 are fixed (same day): (1) the page's `destination`
  is `RedirectDestination::get()`: the request's `destination` query when present (`/` for an
  external one), else the current path + query (`crates/rupal-http/src/page.rs`), so the form
  action after a failed submit stays `/node/2?destination=/node/2`; (2) a form redirect takes the
  `destination` query (`RedirectResponseSubscriber::checkRedirectUrl()` in
  `FormBuilder::redirect_form()`, not with `FormState::ignore_destination`; `UserLoginForm`
  copies a posted `destination` into it, `FormState::destination`), so the block login goes to
  `/node/2?check_logged_in=1`; (3) `UserLoginForm::validateFinal()` writes `Login attempt failed
  for %user.` / `Login attempt failed from %ip.` and `UserFloodControl::isAllowed()` the
  `UserFloodSubscriber` notices (`Flood control blocked login attempt for uid %uid from %ip`,
  `... for uid %uid`, `... from %ip`) through `rupal_form::user::LoginLogger` (the `user` channel
  of `modules/user/src/log.rs`), on `/user/login` and the block. Re-run 2026-12-07 on the scratch
  site `dest-scratch` (PHP, then the restored dump on Rupal): 5/5 steps equal, `watchdog` (4 rows:
  the failed login, the flood notice of the next login, Session opened/closed), `flood`, last
  login and session rows equal; mask: the client IP (PHP sees the Docker gateway, Rupal
  127.0.0.1). `parity/journeys/user/destination.py` (same site): login with `?destination=`, the
  `destination` links of `/admin/content`, the node delete form with `?destination=` (action and
  redirect), comment replies with and without it, logout: 8/8 steps and the comment/node rows
  equal. Not done: an external `destination` of a form redirect keeps the form's target (PHP
  answers 400, `LocalRedirectResponse`); redirects of controllers (not forms) still apply the
  `destination` query only where the controller does it itself; `log_user_flood` (always on).
- `user.register` for visitors: `hook_user_login()`'s time zone warning is not ported. A site
  whose default time zone is `Etc/UTC` refuses registrations ("The value you selected is not a
  valid choice."), like PHP. Account cancellation: the user bulk actions
  other than cancel. The JSON:API/REST `DELETE` of a user with comments:
  `parity/jsonapi/comment-delete.jsonl` (rest.md, 2026-12-07) 5/5 DELETEs equal. Ported since: comment's cancel hooks and more than ten nodes
  (`NodeBulkUpdate`'s batch set). Journey: `parity/journeys/revisions-user`
  (42/42 steps equal, 2026-12-06).
- Edit form: the AJAX upload/remove of the picture (`?ajax_form=1` answers 501; without the
  buttons' `#ajax` settings a browser uploads with Save), alt/title fields, status change
  mails, `hook_user_update`, the language module's selects; the
  default_admin alter is a copy of the node form's (shared code when a third entity
  form comes).
- User view components other than an empty picture; `hook_user_view()`; the user entity cache.
- `hook_user_login`/`hook_user_logout`: the log entries, the last login time and
  `UserHooks::userLogin()`'s time zone message (`controllers::user_login_hook()`, on the login
  page, the login block and the one-time login; not on visitor registration) are ported;
  `resetActiveTheme()` has no Rupal state. Other modules have no implementations in core.
