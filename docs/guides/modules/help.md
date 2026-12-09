# help

Crate `modules/help` (`rupal-module-help`). PHP: `core/modules/help/src/{Controller/HelpController.php,
Plugin/Block/HelpBlock.php,Plugin/HelpSection/*,HelpTopicDiscovery.php,Hook/HelpHooks.php}`.

## `hook_help()` for module crates

`hook_help()` is the typed hook `rupal_page::help::Help`. Implement it in the module's own crate:

```rust
use rupal_page::help::{Help, HelpArgs, HelpOutput};

#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.my_module" => Some(format!("<p>See <a href=\"{}\">x</a>.</p>", args.url("/admin/x"))),
        "my_module.admin" => Some("<p>...</p>".into()),
        _ => None,
    })
}
```

- `args.url(path)` is `Url::fromRoute(...)->toString()` for a route without parameters (the
  path in the URL language); `args.module_exists()`, `args.raw()` (raw route parameter),
  `args.ctx` (config, account, docroot).
- Return `Err(PageError::NotImplemented(..))` when the text needs something Rupal does not have
  (a loaded entity, a service). The block or the help page then answers 501. Never return a
  text that is different from PHP's.
- When you port a module's `help.page.<module>` text, remove nothing else: the module help
  page `/admin/help/<module>` turns from 501 into the page. When you port a route's text of a
  module whose routes are in `UNPORTED_HELP_ROUTES` (`modules/help/src/block.rs`), remove
  those routes from the list.

## Pages

| Route | PHP | Rupal |
|---|---|---|
| `help.main` `/admin/help` | `HelpController::helpMain()`: sections `help_topics` (weight -10) and `hook_help` | `controller::HelpMain`; `#cache` contexts `user.permissions`, tags `core.extension` (topic plugins) |
| `help.page` `/admin/help/{name}` | `helpPage()`: title = module name, `invoke($name, 'help', ["help.page.$name"])`, admin links (`ModuleAdminLinksHelper`), permissions link | `controller::HelpPage`; 404 for a module without `hook_help()`; 501 when the module has no Rupal implementation |
| `help.help_topic` `/admin/help/topic/{id}` | `HelpTopicPluginController` | Rupal themes: `controller::HelpTopicPage` renders Rupal's own topic; Drupal themes: 501 |

- Module overview list: `HOOK_HELP_MODULES` (the 63 core modules with `#[Hook('help')]`; test
  `hook_help_modules_match_core` against `RUPAL_DRUPAL_ROOT`) ∩ enabled modules, minus
  layout_builder when navigation is enabled (`NavigationHooks` `#[RemoveHook]`), sorted by the
  info file `name` (`ksort()`).
- Help topics, Rupal themes: Rupal's own topics, Rust declarations in
  `src/topics/defs.rs` (`Topic { id, label, top_level, related, body }`, the body a list of
  `H2`/`P`/`Ul`/`Ol` parts, one translatable string each). The provider (ID before the first
  `.`) is `core` or the module the topic needs. Links: `<a href="route:NAME">` (a route
  without parameters; plain text when it is missing or not accessible) and
  `<a href="topic:ID">`. The test `topics_are_valid` checks IDs, providers, related topics and
  link targets. The topic page (`help-topic.html.jinja`) lists the related topics both ways.
- Help topics, Drupal themes (the legacy path): `legacy::definitions()` reads the YAML front
  matter of `core/help_topics`, `<module>/help_topics`, `<theme>/help_topics` (enabled modules,
  installed themes); the provider is the ID before the first `.` and must exist. The only file
  of the module that reads the docroot is `src/legacy.rs` (guard: `modules/help/src/topics/` is
  in the Rupal-theme path rule).
- Both lists: top-level topics sorted with `strnatcasecmp()` then by ID.

### Writing a help topic

Add a `Topic` to `TOPICS` in `src/topics/defs.rs`: own words, short paragraphs, links to the
pages the reader needs (`route:` names a route of `rupal-extension` without parameters), the
provider prefix of the module that must be enabled. Then refresh the string catalog
(`RUPAL_CATALOG_UPDATE=1 cargo test -p rupal-cli --test catalog`).

## Help block

`block::HelpBlock` (`help_block`, placeholder, cache context `route`): empty on 4xx pages;
501 on `UNPORTED_HELP_ROUTES` and `layout_builder.navigation.*`; else the non-empty texts of
the implementations in module order, each as `#markup`.

In a Rupal theme `hook_help()` texts follow Rupal's product wording: `HelpArgs::rupal_theme()`
chooses Rupal's text, `HelpArgs::drupal_docs()` leaves out PHP's "For more information, see the
online documentation ..." sentence with its drupal.org link; the help module's own texts
(`help.main`, `help.page.help`, `help.help_topic`) are Rupal's and go through `t()`.

Ported texts: help (`help.main`, `help.page.help`; `help.help_topic` in Rupal themes), dblog (`dblog.overview`,
`help.page.dblog`), system (the admin routes, not `help.page.system`), block
(`block.admin_display*`, `help.page.block`), node (type and display pages, `node.add`,
`help.page.node`; `entity.node.edit_form` with node type help texts: 501), user
(`user.admin_create`), menu_ui, language; `help.page.*` of automated_cron, big_pipe, basic_auth,
serialization and link (golden `crates/rupal-cli/tests/help_texts_golden.rs`).

## Parity

`parity/scenarios-html-admin-full/020-dblog-help.yml` (with `scripts/parity-html-admin.sh`):
`/admin/help`, `/admin/help/node`, `/admin/help/block`, `/admin/help/help`, `/admin/help/dblog`,
`/admin/help/block_content`:
full HTML, cache headers and assets equal (2026-12-02).

## Gaps

- No module help page answers 501 (config, field_ui, filter, image, language,
  system, taxonomy and user, the last eight module crates; the `UNPORTED` list of
  `crates/rupal-cli/tests/help_pages_walk.rs` is empty and stays a ratchet for new module crates).
  The modules without a crate (breakpoint, dynamic_page_cache, field, mysql, options, page_cache,
  path, pgsql, sqlite, text, with datetime and datetime_range) have their text (`modules/system/src/core_help.rs`); the 21 module crates too.
  layout_builder's text on the Layout Builder UI routes is not ported. Route texts that read a
  route parameter (image's effect forms, the block forms, a theme's settings) have no golden.
- A hook of a module without a crate (`#[hook(Help, module = "path")]`) is not in the registry
  snapshot (`Kernel::boot_available` drops crate-less modules); the help module calls such
  implementations by name (`rupal_hook::implementations_of()`). No other hook is registered this
  way.
- Drupal's topic pages on the legacy path (501) and the help search (`search` module is out of
  scope for now).
- Most `hook_help()` texts are plain strings, not `t()`: not translated, not in the catalog.
- The theme registry data of the help module is still the stand-in in
  `crates/rupal-theme/src/hook_theme/recorded.rs`.
