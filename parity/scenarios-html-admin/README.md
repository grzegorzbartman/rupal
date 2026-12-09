# Admin HTML scenarios

Logged-in admin pages (uid 1). Not part of `scripts/parity-html.sh` yet: the full pages
still differ (navigation module, contextual links, BigPipe for sessions; docs/guides/menu.md).
The main canvas (`page-wrapper`) is equal on /admin, /admin/structure, /admin/config.

Since the user module Rupal can also log in through the real login form
(`rupal-parity capture --login form`, no `--debug-login`); `030-user-pages.yml` compares the
user pages that way (docs/guides/modules/user.md): their `<main>` is equal to PHP.

Full-page parity (the whole document, not only `<main>`): `parity/scenarios-html-admin-full`
with `scripts/parity-html-admin.sh`.
