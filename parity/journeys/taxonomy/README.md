# Taxonomy term journey

Term create, edit and delete through the forms, on the PHP reference site and on `rupal serve`
(the `drupal-themes` build) on the shared reference database `db`, logged in as admin. After
each step `journey.py` dumps the rows of the journey's terms (8 tables: data, field data,
revisions, parents, path aliases) and its `taxonomy` log rows (`watchdog`); `compare.py`
compares the dumps of two runs.

```sh
python3 -I journey.py http://rupal-ref.ddev.site php <out>/php
python3 -I journey.py http://127.0.0.1:<port> rupal <out>/rupal
python3 -I compare.py <out>/php php <out>/rupal rupal
```

| Step | Writes | `watchdog` (channel `taxonomy`) |
|---|---|---|
| 1 create | parent `cmt2-tax-<label>-parent` with an alias, child with the parent selected | 2 x info "Created new term %term." with the edit link |
| 2 edit | the child: new name, new revision, log message, new alias | info "Updated term %term." with the edit link |
| 3 delete | the parent (`Term::postDelete()` deletes the child) | info "The @entity-type %label has been deleted." (`@entity-type`: the `TranslatableMarkup` "taxonomy term") |

Masked by `compare.py`: IDs by order of appearance (so a log row's edit link must point at the
same term), UUIDs, timestamps, the label (also inside the serialized `variables`, with the
string length recomputed), `watchdog.hostname`, the scheme and host of `watchdog.location`
(PHP's DDEV host, Rupal's listen address).

Clean-up: step 3 deletes the terms and aliases; `journey.py` deletes its `taxonomy` log rows by
label in `finally`, after the logout through the confirm form. Left on `db`: the admin's
"Session opened/closed" rows of channel `user` and the `cachetags` rows (never delete those). After the Rupal run delete Rupal's cache rows (`serialized = 2` in every
`cache%` table).

