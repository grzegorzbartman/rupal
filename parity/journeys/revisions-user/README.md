# Revisions and account cancellation journey

A PHP scratch site and Rupal on the same restored baseline, never the shared `db`.

    parity/journeys/revisions-user/scratch.sh up          # standard + rupal_parity (fixed clock) in ru_scratch, setup.php, baseline dump
    parity/journeys/revisions-user/run.sh <rupal> <port> <out dir>
    parity/journeys/revisions-user/scratch.sh down        # drops the database, the site folder and the dump

`<rupal>` is the `drupal-themes` build (the scratch site runs on Drupal's themes). `run.sh`
restores the baseline and runs `drush cr`, runs `journey.py` against PHP (the DDEV web port,
`Host: ru-scratch`), restores the baseline again, starts `serve.sh` (Rupal on the scratch
database with the site's `settings.php` and hash salt), runs `journey.py` against Rupal, compares
with `compare.py` and restores the baseline at the end.

`setup.php` creates the `article` and `page` types and the `tags` vocabulary (Drupal 12's
`standard` has none), gives `content_editor` "edit any article content" and every account
"cancel account", turns `notify.status_canceled` on, sends mails to the test collector, adds
the comment field to articles (`scratch.sh` applies the `comment_base` recipe first), and creates
sixteen accounts, eight nodes (node 1 with three revisions by admin, `editor` and `creassign`), a
term with three revisions, 36 nodes for the bulk steps (12 articles of `cbulk`, 12 pages of
`cbulkr`, 12 admin articles `Bulk form N`) and an admin article with two comments of each of
`ccunpub`, `ccreassign`, `ccdelete` (plus an admin reply) and `ccblock`.

Steps (one JSON file each): the node revision lists as admin and editor (links), the statuses of
the revision pages as admin, editor and anonymous, revert and delete of node revisions (also as
the editor, the translation revert form, the redirect to the node when one revision is left),
the term version history, revert and delete; `/user/edit`, the entity permissions pages and a
save; the cancel form with block, block and unpublish, reassign (PHP's 500), reassign of
an account with one node, delete, the confirmation mail and its link (expired after a new login;
valid in the own session, then the account is blocked), the bulk action and its confirm form;
the content admin bulk form unpublishing 12 nodes (`n01`, no batch on either side), the cancel
of an account with 12 nodes (`u17` block and unpublish, `u18` reassign: `NodeBulkUpdate`'s batch
set) and of the four accounts with comments (`u19`-`u22`).

Compared: status codes, redirects (host removed, batch IDs masked), the status messages of the
page after each redirect, the rows of the node, term and user tables, sessions per user, the
role config, the collected mails and the `watchdog` rows of the run (without types `php` and
`access denied` and PHP's exception rows), the comment tables and `comment_entity_statistics`.
Result on 2026-12-04: 35/35 steps equal; on 2026-12-06 (scratch site `RU_SITE=nmu-scratch`):
42/42 steps equal.
