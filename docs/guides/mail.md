# Mail API

Crate: `crates/rupal-mail`. Source: `core/lib/Drupal/Core/Mail`
(`MailManager`, `MailFormatHelper`, `Plugin/Mail/{PhpMail,TestMailCollector}`),
`core/modules/user/src/{NotificationHandler,Hook/UserHooks}.php`.

## Send a mail

```rust
let mails = MailManager::with_core_backends(state, mail_base(&env));
let message = mails
    .mail(hooks, &token, "user", "password_reset", &to, &langcode, params, reply, true)
    .await?;
// message.subject, message.formatted_body, message.headers, message.result
```

1. The message and the default headers (`MIME-Version`, `Content-Type`,
   `Content-Transfer-Encoding`, `X-Mailer`, then `Return-Path`, `Sender`,
   `From` in this order: PHP's chained assignment, `Reply-to`).
2. `hook_mail()` of the sending module only (`MailHook`), then
   `hook_mail_alter()` (`MailAlter`).
3. The backend: `system.mail:interface.<module>_<key>`, `.<module>`, or
   `.default`. `php_mail` sends with `/usr/sbin/sendmail -t -i -f<site mail>`;
   `test_mail_collector` appends the message to the state value
   `system.test_mail_collector` (as JSON, PHP's `state()->get()` reads
   FALSE; read the `key_value` row itself, `parity/journeys/user/password_mail.py`). Other backends: `MailManager::register()`.
4. `format()`: body parts joined with `"\n\n"`, then `htmlToText()`.

## User mails

`modules/user/src/mail.rs`: `hook_mail()` (subject and body from
`user.mail:<op>`, tokens with `clear` and the one-time URL callback),
`send_to_user()` (`notify.<op>` of `user.settings`, reply-to =
`mail_notification` or the site mail), `UserMailer` (the `user_pass` form
sends `password_reset`). Operations: `MAIL_OPERATIONS`
(`register_admin_created`, `register_no_approval_required`,
`register_pending_approval(_admin)`, `password_reset`, `status_activated`,
`status_blocked`, `cancel_confirm`, `status_canceled`).
`rupal_module_user::tokens::{generate_hmac, verify_hmac}` are
`user_pass_rehash()` and `OneTimeAuthentication::verifyHmac()`.

## Parity

- `cargo test -p rupal-mail --test mail_format`: 167/167 `htmlToText()` and
  `wrapMail()` cases byte-equal (`tests/fixtures/mail_format.php`).
- `RUPAL_TEST_MYSQL_URL=mysql://db:db@127.0.0.1:<port>/db RUPAL_HASH_SALT=<salt> cargo test -p rupal-module-user --test password_reset_mail`:
  the password reset mail of user 1 (to, from, reply-to, subject, body,
  headers) and the login hash are equal to PHP's (fixture made with the test
  mail collector, `system.mail` restored by the script). The salt:
  `drush php:eval 'echo \Drupal\Core\Site\Settings::getHashSalt();'`.

## Gaps

Mail backends are not `rupal-plugin` plugins; non-ASCII site names in
`From` are not RFC 2047 encoded; the collector stores `params.account` as the user ID. The `user.reset*`
routes and the form's log entries are ported: `POST /user/password`
on `rupal serve` collects the same mail as PHP
(`parity/journeys/user/run-reset.sh`).
