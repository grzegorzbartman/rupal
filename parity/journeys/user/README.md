# User journeys (one-time login, password request, edit form)

Scripts (`docs/guides/modules/user.md`). They write to the shared reference
database: read the cleanup notes first. Run them as root from this folder with `python3 -I`
(they import `nform_client.py` from `../node`).

Setup: a temporary user made through PHP (it is used by both sites), the hash salt in a file,
`rupal serve` with `RUPAL_HASH_SALT` on a free port:

```sh
su - dev -c "cd ~/rupal-ref && ddev drush user:create ureset-temp --mail=ureset-temp@example.com --password=ureset-pass-1"
su - dev -c "cd ~/rupal-ref && ddev drush php:eval 'echo \Drupal\Core\Site\Settings::getHashSalt();'" > salt.txt
./run-reset.sh <out> <temp uid> ureset-temp salt.txt http://127.0.0.1:8221
./run-edit.sh <out> <temp uid> ureset-temp salt.txt http://127.0.0.1:8221
```

| Script | Does |
|---|---|
| `reset_journey.py` | one-time links: valid (form, log in, redirect to the edit form), the same user again (log out, restart), expired, invalid hash, unknown user (403), the form without session values (403), logged in as another user (valid and invalid link), first login of the temporary user ("Set password"), a used link |
| `password_mail.py` | `POST /user/password` for the temporary user; the collected mail (`system.mail` = `test_mail_collector`, set and restored by `run-reset.sh`) |
| `edit_journey.py` | `/user/1/edit` and `/user/<temp>/edit` as admin, admin's time zone change, mismatched passwords, a taken name; the temporary user sets a new password through the reset token, logs in with it, and tries to change the email address without the current password |
| `register_journey.py` | `/admin/people/create` as admin: a post with a taken name and mismatched passwords, then the user `ureset-new` (no notification); the new user logs in |
| `rows.py` | dumps (`users`, `flood`, `log`), `restore` of a `users` dump, `reset-temp` |
| `run-reset.sh`, `run-edit.sh`, `run-register.sh` | both sites in turn, row dumps, the list of differing files (`run-register.sh`: `rows-log.json` differs only by the new uid in the `uid` column; the new user is deleted by uid with all its rows) |

The fixed clock (`rupal_parity`, 1767225600) makes the links, `changed`, `login` and the
flood timestamps equal. Cleanup done by the runners: `system.mail` restored (trap), the
`users_field_data` rows of admin and the temporary user written back (`run-edit.sh` trap;
`Etc/UTC` is not a select option, a browser posts the first zone), the password request
flood rows deleted by fid. Left to the operator: delete the temporary user when done
(`drush user:cancel --delete-content ureset-temp` or by uid in `users`, `users_field_data`,
`user__roles`), and the `user` log rows of the runs (`wid` after the recorded max).
Never change admin's password; never delete `cachetags` rows.

Re-run 2026-12-06 (`drupal-themes` build): reset 61/61 files equal; edit: all 17 status and
row files equal, 8 `<main>` differ only by the picture widget markup; register: rows
equal, `rows-log.json` equal but the new uid, 3 `<main>` differ by the widget markup.

`login_block.py` and `destination.py` (2026-12-07, a sites-subdir scratch site): run each
on PHP, restore the dump (with a new `deployment_identifier`), run it on Rupal, compare the
two JSON files. On `dest-scratch` (the `rest-setup.php` dump plus
`parity/jsonapi/comment-delete-setup.php`): `login_block.py ... 2` 5/5 steps and the `watchdog`,
`flood`, last login and session rows equal (mask: the client IP); `destination.py ... 1` 8/8
steps and the comment/node rows equal (user.md "Gaps").
