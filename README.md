# Rupal

Rupal is a reimplementation of Drupal core 12.0.0-rc1 in Rust. It runs without any Drupal file:
no PHP, no Drupal docroot, no Twig templates, no Drupal CSS or JavaScript. It keeps Drupal's
database tables, configuration and data formats, so a PHP Drupal 12 site can move to Rupal.

> **Status: alpha.** Do not use Rupal in production. Many pages are not ported yet and answer
> HTTP 501. No person has reviewed the security of the code. This is a test build: it shows how
> AI agents can rewrite a large system from one language to another. License: AGPL-3.0-or-later
> (see [License](#license)).

## How Rupal was made

Rupal is "vibe coded". AI agents wrote the code, the tests and the documentation with
[Claude Code](https://claude.com/claude-code), Anthropic's coding agent. A human owner directed the
work: the owner chose the plan, accepted or rejected each design decision and set the rules.
A lead agent split the work into tasks and gave them to parallel sub-agents, each in its own git
worktree. The lead merged their work and ran the checks again.

PHP Drupal 12.0.0-rc1 was the oracle. The agents ran the PHP site in Docker (DDEV) next to Rupal
and compared both sides: database rows, configuration exports, JSON:API and REST responses,
HTTP status codes, URLs, access results and cache tags. The guides give the commands that prove
their results.

The work started on 2026-12-02.

## What Rupal is

- **The same data as Drupal 12.** The database schema, the configuration names and keys, the
  config export format (byte-equal to `drush config:export`), password hashes, sessions and the
  PHP-serialized rows that Drupal reads all stay compatible
  ([data formats](docs/guides/data-formats.md)). `rupal import:php-site` imports the database of a
  PHP Drupal 12 site.
- **No Drupal files at runtime or in the build.** The default build contains no code that
  reads a Drupal file. A guard test proves it
  ([independence guide](docs/guides/independence.md)).
- **Own themes.** Rupal ships four themes: `rupal_base`, `rupal_admin` (administration),
  `rupal_front` (front end of the `standard` profile) and `rupal_demo` (the demo site). The
  templates are plain Jinja2 on [MiniJinja](https://github.com/mitsuhiko/minijinja). The CSS is
  Rupal's own, with design tokens and a dark mode. The JavaScript is [htmx](https://htmx.org) and
  small modules of plain JavaScript. There is no jQuery. The rich text editor is built on
  [ProseMirror](https://prosemirror.net). The pages are checked with axe (WCAG 2.x A and AA).
- **Definitions in Rust.** Routes, permissions, menu links, local tasks, config schema, default
  configuration and extension info are Rust declarations in the module crates, not YAML files.
- **One binary.** `rupal` installs a site, serves it over HTTP and runs the drush-like commands
  (`status`, `config:export`, `cache:rebuild`, `updatedb`, `pm:install`, `recipe`,
  `migrate:import`, `core:cron` and more). Modules are Rust crates compiled into the binary.
- **Databases.** SQLite, MySQL 8.0, MariaDB 10.11 and PostgreSQL 18 (sqlx).

Size: 46 framework crates, 53 module crates and 4 theme crates, about 510,000 lines of Rust
(with tests; counted on 2026-12-07).

## Status

The owner closed the project on 2026-12-07. What is not ported at the closing is listed below
and in the guides.

### What works

- `rupal site:install` installs the `minimal`, `standard` and `demo_umami` profiles into an
  empty database, without Drupal files. `rupal serve` serves the site.
- Log in, the administration pages, content types and fields, content with images, tags,
  comments, menus, blocks, taxonomy, views and the Views UI, text formats with Rupal's rich text
  editor, configuration export and import, languages and translations, media, workflows,
  JSON:API and REST, cron, updates, recipes and migrate (each partial; see below).
- Every page in scope of Rupal's own route table, crawled in Chromium without Drupal files, as
  admin and as anonymous, with axe (WCAG 2.x A and AA) at 1280 and 390 px
  ([independence guide](docs/guides/independence.md) section 11, last crawl 2026-12-05):
  `standard` 268 pages in scope, `minimal` 91, `demo_umami` 359; 0 pages answer 501 on the three
  profiles. The other admin results are Drupal's own access rules (403/404) and one Drupal 500
  (`/file/1/delete`, as in PHP).
- Route coverage of the `standard` profile against PHP Drupal 12 on the same database
  (2026-12-04): 238 of 239 URLs answer
  with the same status as PHP; the 1 other is the settings page of the Drupal theme
  `default_admin`, which only the legacy Drupal-theme build uses.
- Modules: each of the 61 core modules in scope is ported (in its own crate or in a framework
  crate) and has a parity proof against PHP. 45 of
  them have no gap that a user reaches; 16 have gaps that a user can reach (counted on
  2026-12-07).
- The admin pages of the admin menu on Rupal's admin theme: 141 of 141 pages render, with 0 axe
  violations and 0 JavaScript errors ([admin screenshots](docs/screenshots/rupal/admin/README.md)).
- Journeys in a browser (Playwright) for the admin theme, the front-end theme, the rich text
  editor and the demo site ([screenshots and results](docs/screenshots/rupal/README.md),
  [demo](docs/screenshots/rupal/demo/README.md)); the journeys runner
  (`scripts/rupal-ui/journeys.sh`): 10/10 journeys, 114/114 steps, 0 axe violations
  ([independence guide](docs/guides/independence.md) "The journeys runner").
- Write parity with PHP: the journeys in [`parity/journeys/`](parity/journeys/) save the same
  database rows as PHP Drupal for the same form submissions. JSON:API: 151 of 152 read requests
  equal to PHP (the 152nd answers 400 instead of PHP's 500 with SQL text), writes 73/73,
  uploads 31/31; REST 52/52 in JSON and 46/46 in XML.
- All 21 core recipes apply.
- Import of PHP sites: three test sites (standard with content, minimal, demo_umami) import
  with zero data loss, also on SQLite and PostgreSQL: `rupal import:verify` classifies every row
  of the PHP database as equal, converted by a documented lossless rule, or intentionally emptied
  (cache, router, sessions), and finds 0 lost rows (standard 1470 rows, minimal 563, demo_umami
  6115); every file is copied with an equal SHA-256. The imported sites are served on Rupal's
  themes and users log in with their PHP passwords ([import guide](docs/guides/import.md)).

### What does not work yet

- A route or a form action that Rupal does not implement answers **HTTP 501 Not
  Implemented**. The header `X-Rupal-Not-Implemented` names the route and
  `X-Rupal-Not-Implemented-Reason` the missing part. No page in scope of the last route crawls
  answers 501, but some actions on pages still do when used. The guide of each module in
  [`docs/guides/modules/`](docs/guides/modules/) names what it does not port.
- Large parts not ported: the Layout Builder UI (AJAX and off-canvas, inline
  blocks, field blocks, turning Layout Builder on), some migrate plugins, parts of workspaces,
  33 Views UI forms and some Views plugins, the dynamic configuration of CKEditor 5
  plugins, parts of Media and Media Library, some configuration import cases, content
  moderation over JSON:API relationships, the interface translation status. The rich text
  editor: tables, media embed, alignment and styles.
- Contrib modules and themes written in PHP do not run. A module must be ported to Rust
  ([contrib porting guide](docs/guides/contrib-porting.md)). Rupal's themes do not look like
  Olivero, Claro or Umami.
- Out of scope: `mailer`, `mysqli`, `package_manager`, `migrate_drupal` and
  `migrate_drupal_ui` (migrations from Drupal 7).
- No HTTPS awareness behind a TLS proxy (security finding S-05, below).
- Rupal was built and tested on Linux x86_64 only.

### Security

An agent reviewed the code twice ([first review](docs/security/review-2026-12.md),
[follow-up](docs/security/review-2026-12-follow-up.md)). It found 4 HIGH, 4 MEDIUM and 5 LOW
findings and fixed all of them except one: **S-05 (MEDIUM, open)**. Rupal does not read the
reverse proxy settings and does not know that a request came over HTTPS. Behind a TLS proxy the
session cookie has no `Secure` flag and the client IP is the proxy's. No person has reviewed the
code yet; that should happen before a release.

### Performance

Measured against PHP Drupal 12 with OPcache on the same data and host (13 pages, concurrency 1
and 8, 5 runs per side, median p50):

- Pages served from the page cache: 4 to 5 times faster (0.20-0.25x PHP's time).
- `/admin/content` (a full render): faster, 0.74x at one request at a time, 0.88x at 8.
- At one request at a time, the uncached front, `/node`, node and term pages and the logged-in
  front page and `/node` are level with PHP or faster (0.88-1.08x); the logged-in node and term
  pages are 10-13 % slower.
- At 8 concurrent requests every other page that Rupal builds is 15-27 % slower (p95 level,
  0.98-1.13x). The profile points at the allocator and thread hand-offs under concurrency.

The goal "median response time less than PHP Drupal with OPcache" is **not met**; the
owner moved it after 1.0.

### Tests and CI

The CI workflow (`.github/workflows/ci.yml`) runs the formatter, clippy and the tests on each
push and pull request. The local gate is `scripts/check.sh` (see [How to test](#how-to-test)).
The standalone workflow (`.github/workflows/standalone.yml`) runs by hand; the local strict
standalone check (`scripts/standalone-check.sh --strict`) passes 58/58 steps.

## Screenshots

All screenshots come from a site installed with `rupal site:install`, without Drupal files.

| Administration (`rupal_admin`) | Add an article (rich text editor) |
|---|---|
| ![The administration page](docs/screenshots/rupal/05-admin.png) | ![The node form](docs/screenshots/rupal/06-node-add-article.png) |
| **An article (`rupal_front`)** | **The demo site (`rupal_demo`)** |
| ![An article page](docs/screenshots/rupal/52-article-anonymous.png) | ![A recipe of the demo site](docs/screenshots/rupal/demo/03-recipe.png) |

## Quick start

These steps need no Drupal file and no PHP. They install the `standard` profile into SQLite,
serve it, and let you log in and add content.

### Prerequisites

- The Rust toolchain of [`rust-toolchain.toml`](rust-toolchain.toml) (1.97.0). With
  [rustup](https://rustup.rs), run `rustup toolchain install` in the checkout: it reads that
  file.
- A C compiler (gcc or clang) for the bundled C dependencies (SQLite, zlib, aws-lc).
- Git, and about 3 GB of free disk (the release build of `rupal` needs 1.5 GB in `target/`, plus
  the downloaded crates). A full `cargo test --workspace` needs much more.
- Optional: a MySQL 8.0, MariaDB 10.11 or PostgreSQL 18 server. SQLite needs no server: it is
  compiled into the binary.

### Build

```sh
git clone https://github.com/grzegorzbartman/rupal.git rupal
cd rupal
cargo build --release -p rupal-cli --bin rupal
export PATH="$PWD/target/release:$PATH"
rupal --version
```

A debug build (`cargo build -p rupal-cli --bin rupal`, binary `target/debug/rupal`) is faster to
build and slower to run.

### Install a site

A site is a folder with a `settings.toml`, the SQLite database and the file folders. The hash
salt is a secret of the site: it signs tokens, so make a random one and keep it.

```sh
mkdir -p ~/rupal-site && cd ~/rupal-site
mkdir -p files private tmp
cat > settings.toml <<EOF
hash_salt = "$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')"
file_public_path = "$PWD/files"
file_public_base_url = "/files"
file_private_path = "$PWD/private"
file_temp_path = "$PWD/tmp"

[databases.default.default]
driver = "sqlite"
database = "$PWD/rupal.sqlite"
EOF
export RUPAL_SETTINGS="$PWD/settings.toml"
rupal site:install standard --account-pass 'change-me-now' --site-name 'My Rupal site'
```

The install takes a few seconds. The account name is `admin`
(`--account-name`, `--account-mail`, `--site-mail` change the defaults). The site gets the
`rupal_front` and `rupal_admin` themes, the `article` and `page` content types and a front page
that lists the promoted content.

### Serve the site and log in

```sh
rupal serve --listen 127.0.0.1:8080
```

Open <http://127.0.0.1:8080/user/login> and log in as `admin` with the password from the install.
Then:

- <http://127.0.0.1:8080/admin>: the administration pages.
- <http://127.0.0.1:8080/node/add/article>: add an article. Fill in the title, choose a
  Category (a required field of Rupal's `article` type) and click "Save": the article shows on
  its own page.
- <http://127.0.0.1:8080/>: the front page lists the article.

`rupal serve` listens on `127.0.0.1:8088` without `--listen`. It serves the public files below
`/files` (`file_public_base_url`). It has no TLS listener: use it for local tests, and read
S-05 above before you put it behind a TLS proxy.

### Other profiles

- `rupal site:install minimal ...`: the smallest site (no views, no content types).
- `rupal site:install demo_umami ...`: Rupal's demo site, a food magazine with recipes and
  articles in English and Spanish (`/es`), on the `rupal_demo` theme
  ([demo guide](docs/guides/demo.md)). It
  needs `file_public_path` in the settings (the pictures are copied there).

Install each profile into its own site folder: `site:install` needs an empty database.

### MySQL, MariaDB or PostgreSQL

Create an empty database, then give its URL in `RUPAL_DATABASE_URL`. It overrides the database
of `settings.toml` for every command:

```sh
# MySQL or MariaDB:
export RUPAL_DATABASE_URL='mysql://user:password@127.0.0.1:3306/rupal'
# PostgreSQL:
export RUPAL_DATABASE_URL='postgres://user:password@127.0.0.1:5432/rupal'

rupal site:install standard --account-pass 'change-me-now' --site-name 'My Rupal site'
rupal serve --listen 127.0.0.1:8080
```

The other `RUPAL_*` variables: `RUPAL_HASH_SALT`, `RUPAL_SETTINGS`, `RUPAL_SITE_ROOT`,
`RUPAL_CONFIG_SYNC_DIRECTORY`, `RUPAL_UPLOAD_MAX_FILESIZE`, `RUPAL_POST_MAX_SIZE`. `rupal --help`
lists all commands.

### Container image

[`docker/Dockerfile`](docker/Dockerfile) builds a distroless image that holds only the `rupal`
binary. It runs as a non-root user and keeps the site (SQLite database and files) on the volume
`/var/lib/rupal` ([release guide](docs/guides/release.md)). The build compiles Rupal inside
Docker; the release guide also shows how to build behind a proxy and from a prebuilt binary.

```sh
docker build -f docker/Dockerfile -t rupal:dev .
salt=$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')
docker run --rm -e RUPAL_HASH_SALT=$salt -v rupal-data:/var/lib/rupal \
  rupal:dev site:install standard --account-pass 'change-me-now' --site-name 'My Rupal site'
docker run -d -p 8080:8080 -e RUPAL_HASH_SALT=$salt -v rupal-data:/var/lib/rupal rupal:dev
# The smoke test: --version, non-root, no Drupal files, minimal and standard installed and served.
scripts/release-image-smoke.sh rupal:dev
```

### Import a PHP Drupal 12 site

Stop the PHP site, copy its database, then run the import on the copy. The import keeps the
content and the configuration and moves the site to Rupal's themes
([import guide](docs/guides/import.md)):

```sh
# The copy of the database and the PHP site's hash salt. Rupal reads the literal values of
# settings.php but does not run PHP, so give the values of included files here.
export RUPAL_DATABASE_URL='mysql://user:pass@host:3306/db_copy'
export RUPAL_HASH_SALT='<the hash salt of the PHP site>'
# The report only: reads, never writes.
rupal --settings web/sites/default/settings.php import:php-site --dry-run --report report.md
# The import, then the site on Rupal.
rupal --settings web/sites/default/settings.php import:php-site --yes --copy-files /srv/rupal/web
rupal --settings web/sites/default/settings.php serve --site-root /srv/rupal/web
```

The hash salt must be the PHP site's. The report lists the problems, the modules that Rupal has
no crate for and what it does not convert. `rupal serve` refuses to start a site with an enabled
contrib or custom module that Rupal does not have (security finding S-02).

## How to test

| Command | What it does |
|---|---|
| `cargo test --workspace` | All unit and integration tests. Oracle tests skip when no Drupal source is present. |
| `scripts/check.sh` | The gate before each commit: `cargo fmt`, clippy with `-D warnings`, the tests, `cargo deny`; the default build first, then the `drupal-themes` build. It must end with "all checks passed". |
| `scripts/check.sh --standalone` | The tests inside `scripts/without-drupal.sh`: no Drupal source, no reference site, loopback network only. |
| `scripts/standalone-check.sh --strict` | A clean copy of the checkout, the tests, the build, then `site:install minimal` and `standard` on SQLite, `rupal serve` and HTTP steps (log in, admin pages, an article saved and viewed, log out), all without Drupal files. |
| `scripts/without-drupal.sh <command>` | Runs any command in a mount and network namespace where no Drupal file is visible. |
| `scripts/rupal-ui/site.sh <dir> <rupal>`, then `node scripts/screenshots-rupal.js --url <url>` | The browser journey of Rupal's UI with axe checks and screenshots (Playwright and Chromium). More journeys: [`docs/screenshots/rupal/README.md`](docs/screenshots/rupal/README.md). |

**Oracle tests.** Some tests compare Rupal with PHP Drupal 12.0.0-rc1: with the Drupal source
(`tmp/drupal`, or `RUPAL_DRUPAL_ROOT`) or with a PHP reference site in DDEV. They are opt-in.
`RUPAL_ORACLE=auto` (the default) skips them visibly when their input is missing, `require`
fails instead, `off` skips them always. The parity scripts against the PHP site need a build
with `--features drupal-themes`, a legacy path that renders Drupal's own themes.
The reference environment is in
[`reference/`](reference/); [`parity/README.md`](parity/README.md) describes the parity harness.

## Repository layout

| Path | Content |
|---|---|
| `crates/rupal-*` | Framework crates, one for each subsystem (database, config, entity, field, form, render, routing, HTTP, installer, import, ...). |
| `crates/rupal-cli` | The `rupal` binary. |
| `modules/<name>` | One crate for each Drupal core module (`rupal-module-<name>`). |
| `themes/<name>` | Rupal's themes: Jinja2 templates, CSS and JavaScript as data crates. |
| `docs/guides/` | A guide for each subsystem and module. |
| `docs/security/` | The security reviews. |
| `parity/` | The parity harness: scenarios and journeys against PHP Drupal. |
| `reference/` | The PHP reference environment (DDEV configuration, helper module). |
| `scripts/` | Checks, standalone check, release, screenshots and parity scripts. |
| `docker/` | The container image. |
| `fuzz/` | cargo-fuzz targets of the parsers. |
| `examples/contrib` | A contrib module outside the workspace. |

## Documentation

- [`docs/guides/`](docs/guides/): how each subsystem works. Start with
  [data-formats.md](docs/guides/data-formats.md), [independence.md](docs/guides/independence.md)
  and [contrib-porting.md](docs/guides/contrib-porting.md).

## Contributing

See [`CONTRIBUTING.md`](CONTRIBUTING.md). Write the test or the golden fixture first. Run
`scripts/check.sh` before each commit.

## License

Rupal is free software under the **GNU Affero General Public License, version 3 or later**
(`AGPL-3.0-or-later`, [`LICENSE`](LICENSE)). If you
run a modified Rupal for users over a network, you must offer them its source code.

Parts of the repository come from other projects and keep their licenses: Drupal's
transliteration tables and test fixtures (GPL-2.0-or-later), the Twig test suite (BSD-3-Clause),
htmx (0BSD), ProseMirror (MIT), the Inter font (OFL 1.1). See
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

Drupal is a registered trademark of Dries Buytaert. Rupal is not affiliated with or endorsed by
the Drupal project or the Drupal Association.
