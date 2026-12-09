# Comment journey

Scratch site only (`cmt3-scratch`, database `cmt3_scratch` in revision 1; any
name works, the scripts read `JOURNEY_HOST`): setup in `docs/guides/modules/comment.md`
("Scratch site"); `setup.php` adds the comment field to articles. PHP and Rupal serve the
same database, one after the other; send `Host: cmt3-scratch` (`JOURNEY_HOST=cmt3-scratch`).
Empty the scratch cache bins between the two runs (not `cachetags`).

| Script | Does |
|---|---|
| `setup.php` | `drush --uri=http://cmt2-scratch php:script setup.php`: the `comment` field on articles (open, threaded, anonymous may leave contact details, preview optional), its form and view display components, `post comments` for anonymous users |
| `seed.py <base>` | three threaded comments on node 1 for `pages.py` (run it on one site) |
| `journey.py <base> <label> <out>` | 9 steps on node 1 (see the docstring; `6b-approve-link` follows the "Approve" link of the comment formatter), rows after each step in `<out>/<step>.json`; deletes the statistics row of node 1 first and its own comments at the end |
| `seed_admin.py <base>` | after `seed.py`: an unapproved anonymous comment and distinct `created`/`changed` times (the admin view pages and the query golden) |
| `host_journey.py <base> <label> <out>` | 4 steps of a new article: create through the node form (`comment_default` widget, statistics row), comment, set Hidden, delete (comments and statistics go); rows of that node per step (16/16 tables equal) |
| `pages.py <php base> <rupal base> <out>` | full-page diff of `/node/1` and the reply pages (anonymous and admin) and the comment admin pages |
| `compare.py <a> <label a> <b> <label b>` | compares two runs modulo IDs (by order), UUIDs and timestamps |

```sh
JOURNEY_HOST=cmt3-scratch python3 -I journey.py http://127.0.0.1:<web port> php /tmp/cmt-php
JOURNEY_HOST=cmt3-scratch python3 -I journey.py http://127.0.0.1:8441 rupal /tmp/cmt-rupal
python3 -I compare.py /tmp/cmt-php php /tmp/cmt-rupal rupal
```

The web port is `docker port ddev-rupal-ref-web 80/tcp`. Drop the scratch database and
`sites/cmt3-scratch` when done.

Re-run 2026-12-06 (`drupal-themes` build): journey 36/36 table-steps, host journey 16/16
(scratch site `cmt5-scratch`, dropped).

2026-12-06: 7 more steps (preview of a new comment, Save from
the preview, preview of a reply and of an edit, the bulk actions "Unpublish comment", "Publish
comment" and "Delete comment" with its confirm form); each writes a `facts` table besides the
rows (statuses, the expected text and messages, the form ID). Both sides started from one dump of
`cmt6-scratch` (`mysqldump` after the setup, restored before the Rupal run, cache bins emptied):
71/71 tables equal over 16 steps. The host journey was not re-run.
