# Visitor self-registration

`journey.py` runs the cases of `crates/rupal-cli/tests/user_register.rs` over HTTP on PHP and on
Rupal (`rupal serve`, the `drupal-themes` build) against the same scratch site and compares them
field by field. Never run it on the shared `db` (it changes `user.settings`, `system.mail` and
`system.date`).

Cases: `admin_only` (403), `visitors` with `verify_mail` off (password fields, login) and on (no
password fields, welcome mail with the one-time link), `visitors_admin_approval` with
`verify_mail` on and off (blocked account, the mail to the user and the admin mail), a taken name
and mail, an invalid mail, name and password confirmation, and `etc_utc` (the installer's
`Etc/UTC` default time zone is refused by the `timezone` constraint on both sides). The other
cases use `system.date:timezone.default` = `UTC`.

Per case: the form's field names, the status and `Location` of the POST, the error messages, the
messages of the front page after the redirect, the `users`/`users_field_data`/`user__roles` rows,
the user's `sessions` count, the `user` log rows, the mails of the test mail collector.
Masked: uids (rows, log `uid`, mail links), uuids, password hashes (the algorithm kept),
one-time link timestamps and hashes, the client IP (`hostname`).

```sh
# scratch site (as root)
su - dev -c "cd ~/rupal-ref && ddev drush site:install standard --sites-subdir=ureg-scratch \
  --db-url=mysql://root:root@db/ureg_scratch --db-su=root --db-su-pw=root --account-pass=admin \
  --site-name=Rupal --site-mail=site@example.com -y"
su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://ureg-scratch en rupal_parity -y"
su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://ureg-scratch cset system.mail interface.default test_mail_collector -y"
# both sides (Rupal: a drupal-themes build and a free port)
python3 -I journey.py php /tmp/ureg-php.json
python3 -I journey.py rupal /tmp/ureg-rupal.json target-<prefix>/debug/rupal 8231
python3 -I journey.py compare /tmp/ureg-php.json /tmp/ureg-rupal.json
# cleanup: drop the scratch site
su - dev -c "cd ~/rupal-ref && ddev mysql -uroot -proot -e 'DROP DATABASE ureg_scratch'"
rm -rf /home/dev/rupal-ref/web/sites/ureg-scratch
```

Each side deletes the users of its cases by uid at the end and restores `Etc/UTC`; Rupal's cache
rows (`serialized = 2`) are deleted after each Rupal case; `cachetags` rows are never
deleted.
