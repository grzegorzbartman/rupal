# Guides

One Markdown guide for each Rupal subsystem and module. Agents read these before they change a crate.
Each crate and each module crate of the workspace has one row. Keep the table current.

## Cross-cutting guides

| Guide | Topic |
|---|---|
| [contrib-porting.md](contrib-porting.md) | How to port a Drupal contrib module: crate, hooks, services, plugins, routes, forms, theme, config, updates, tests; PHP → Rupal mapping |
| [data-formats.md](data-formats.md) | Data format rules as built: which tables and values are the same as PHP, PHP format, Rust format or not written  |

## Framework crates

| Guide | Crates |
|---|---|
| [module-model.md](module-model.md) | rupal-hook, rupal-service, rupal-plugin, rupal-macros, rupal-kernel, rupal (facade) |
| [component-utility.md](component-utility.md) | rupal-component (Utility: Html, Xss, Unicode, UrlHelper, NestedArray, Crypt) |
| [component.md](component.md) | rupal-component (Graph, Uuid, Transliteration, Gettext, Datetime, Diff) |
| [database.md](database.md) | rupal-database |
| [yaml.md](yaml.md) | rupal-yaml (and rupal-php-compat values) |
| [config.md](config.md) | rupal-config (storage, export, import, schema, config entities) |
| [import.md](import.md) | rupal-import, `rupal import:php-site` (import of a PHP Drupal 12 site: inventory, report, safe steps) |
| [cache-keyvalue.md](cache-keyvalue.md) | rupal-cache (storage), rupal-keyvalue, rupal-logger |
| [render.md](render.md) | rupal-render (render arrays, renderer, render cache, placeholders, element info, BigPipe), rupal-cache (cache contexts, VariationCache) |
| [files-tempstore.md](files-tempstore.md) | rupal-file, rupal-keyvalue (TempStore, PrivateKey, CSRF), rupal-http-client |
| [entity-typed-data.md](entity-typed-data.md) | rupal-typed-data, rupal-entity (definitions, table mapping, SQL load, save, validation, query) |
| [routing.md](routing.md) | rupal-routing (route model, routing.yml, compiler, provider, matcher, URL generation) |
| [theme.md](theme.md) | rupal-theme (theme registry, template discovery, suggestions, preprocess, theme manager, negotiation) |
| [field.md](field.md) | rupal-field (field type plugins, field definitions from config, storage schema, core formatters) |
| [assets.md](assets.md) | rupal-asset (library discovery, overrides, dependency resolution, CSS/JS asset lists, aggregation) |
| [session-auth.md](session-auth.md) | rupal-password, rupal-session (sessions, accounts, user authentication, flood) |
| [twig.md](twig.md) | rupal-twig (Twig conformance suite, sandbox policy and host objects) |
| [fuzzing.md](fuzzing.md) | fuzz/ (cargo-fuzz targets of the parsers, seeds, smoke run, findings) |
| [access.md](access.md) | rupal-access (AccessResult, permissions), rupal-entity `access` (entity/field access, node grants) |
| [form.md](form.md) | rupal-form (FormBuilder, FormState, validation, submission, form cache, form elements, AJAX, user login and password forms) |
| [http.md](http.md) | rupal-http (HTTP layer, static files, access checks), `rupal serve`, status parity |
| [page.md](page.md) | rupal-page, rupal-page-cache, rupal-module-system (page assembly, blocks, HTML response attachments, page caches), HTML parity |
| [menu.md](menu.md) | rupal-menu (menu links, menu_tree, tree manipulators, local tasks and actions, breadcrumbs), admin overview pages |
| [token.md](token.md) | rupal-token (Token service, token hooks) |
| [mail.md](mail.md) | rupal-mail (MailManager, mail format, backends), user mails |
| [installer.md](installer.md) | rupal-installer, `rupal site:install` (install pipeline, goldens, PHP-boots-on-Rupal-database check) |
| [cron.md](cron.md) | rupal-cron (`Cron::run()`, `hook_cron!`, `queue_worker!`), `/cron/{key}`, "Run cron", automated_cron's terminate run, `rupal core:cron` |
| [release.md](release.md) | Versions (`rupal --version`), `CHANGELOG.md`, `scripts/release.sh`, the release workflow, release binaries, the container image, the release feed entry |
| [update.md](update.md) | rupal-update, `rupal updatedb`, `rupal updatedb:status`, `rupal node:access-rebuild` (update registrations, order, bookkeeping, goldens) |
| [../../parity/README.md](../../parity/README.md) | rupal-parity (parity harness) |

## Module crates

| Guide | Crates |
|---|---|
| [modules/block.md](modules/block.md) | rupal-module-block (page variant, visibility, block admin UI) |
| [modules/field_ui.md](modules/field_ui.md) | rupal-module-field-ui (Field UI), node type forms, `rupal_field::crud` (field storage DDL, displays as config), Field UI journey |
| [modules/image.md](modules/image.md) | rupal-module-image (image styles, toolkit, derivatives, image widget) |
| [modules/jsonapi.md](modules/jsonapi.md) | rupal-module-jsonapi, rupal-module-serialization (JSON:API read side) |
| [modules/language.md](modules/language.md) | rupal-module-language (languages, negotiation, path prefixes, switcher block, language admin pages) |
| [modules/link.md](modules/link.md) | rupal-module-link (core module `link`) |
| [modules/menu_ui.md](modules/menu_ui.md) | rupal-module-menu-ui, rupal-module-menu-link-content (menu admin UI) |
| [modules/navigation.md](modules/navigation.md) | rupal-module-navigation, rupal-module-contextual (admin sidebar and top bar) |
| [modules/node.md](modules/node.md) | rupal-module-node, rupal-module-filter, rupal-module-image, rupal-field `entity_view` (node pages, view displays, text formats and filters, image styles), node HTML parity |
| [modules/update.md](modules/update.md) | rupal-module-update (Update Status: report, settings form, fetcher and queue, page top, requirements, cron, the Rupal release feed) |
| [modules/user.md](modules/user.md) | rupal-module-user (core module `user`: login, password, logout, user page, login block, reset, account forms) |
| [modules/views.md](modules/views.md) | rupal-module-views |
| [page.md](page.md) | rupal-module-system, rupal-module-big-pipe |
| [module-model.md](module-model.md) | rupal-module-rupal-parity (service decorator example), `spike_a`, `spike_b`, `spike_c` (spike S4 test modules) |
