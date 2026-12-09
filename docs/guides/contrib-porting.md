# Port a Drupal contrib module to Rupal

This guide tells you how to port a contrib module of Drupal 12 to Rupal. It uses real code of
this repository. Each link gives a file and a line.

Other guides: [module-model.md](module-model.md), [data-formats.md](data-formats.md).

## 1. What a port is

A Drupal module has two parts:

- **Data files**: `*.info.yml`, `*.routing.yml`, `*.links.*.yml`, `*.permissions.yml`,
  `*.libraries.yml`, `config/install`, `config/optional`, `config/schema`, templates, CSS and JS.
- **PHP code**: hooks, services, plugins, controllers, forms, update functions.

Rupal does not run PHP and, reads no Drupal file. You write the PHP code again in
Rust, in one crate, and declare the definitions of the YAML files in that crate
(`rupal_extension::register!`). The crate is compiled into the site binary.
Templates, libraries and default config of a contrib module still come from the docroot
until phase 13 gives them a Rust home (13.3–13.10).

Rules:

1. Declare the info, routes, permissions, links and other definitions in Rust (section 4).
   Keep the module folder with its templates, libraries and config in the docroot for now.
2. Put all PHP behavior in one Rust crate. Do not translate PHP line by line. Keep the behavior.
3. Keep the Drupal names: module name, hook names, service IDs, plugin IDs, route names,
   template names, config keys.
4. Prove each part with a golden fixture from PHP Drupal 12.0.0-rc1 (section 16).
5. When a part is not ported, return a "not implemented" error. Do not return a silent
   empty result. rupal-http then answers 501 with `X-Rupal-Not-Implemented`.

Real examples:

| Example | What it shows |
|---|---|
| [examples/contrib](../../examples/contrib) | A contrib crate and a site binary outside the workspace: a hook, its own hook, a service decorator, its own service, a plugin. |
| [modules/rupal_parity](../../modules/rupal_parity/src/lib.rs) and [reference/modules/rupal_parity](../../reference/modules/rupal_parity) | One module as PHP and as Rust: a service decorator of `datetime.time`. |
| `modules/*` | Ports of core modules. They use every API in this guide. |

## 2. PHP → Rupal mapping

| PHP (Drupal 12) | Rupal | Section |
|---|---|---|
| Module folder, `mymodule.info.yml` | Crate `rupal-contrib-mymodule` with `rupal::hook::module!("mymodule", dependencies = [...])` and `rupal_extension::register!` with the info keys | 3, 4 |
| Enable the module (`drush en`) | Add the crate to the site `Cargo.toml`, name it in `link_modules!`, build, then set `core.extension` | 3 |
| `#[Hook('node_presave')]`, `mymodule_node_presave()` | `#[hook(HookType)] fn ...` | 5 |
| `#[Hook(order: Order::Last)]`, `#[ReorderHook]`, `#[RemoveHook]` | `order = last`, `reorder_hook!`, `remove_hook!` | 5 |
| `mymodule.api.php` (a new hook) | `declare_hook!` | 5 |
| `mymodule.services.yml`: `class`, `arguments`, `decorates`, a later module's definition | `declare_service!`, `#[service(S)]`, `Inject<S>`, `decorates`, `replace` | 6 |
| Plugin attribute class and plugin manager | `declare_plugin_type!` | 7 |
| `#[Block(...)]`, `#[FieldType]`, `#[FieldWidget]`, `#[FieldFormatter]`, `#[Constraint]` | `#[plugin(Block, id = "...", definition = ...)]` and the other plugin types | 7 |
| Route `_controller`, `_form`, `_entity_view`, `_entity_form` | A `Controller` plugin whose ID is the PHP callable (`Class.method`) | 8 |
| Controller that returns a `Response` (JSON, XML) | An `ApiController` plugin | 8 |
| `*.routing.yml`, `*.permissions.yml`, `*.links.*.yml` | `rupal_extension::Route`, `Permission`, `Definition` constants of the module's `Extension` | 4, 9 |
| `RouteSubscriber` (`alterRoutes()`), `route_callbacks` | The `RoutesAlter` hook | 9 |
| `FormBase`, `ConfigFormBase`, `ConfirmFormBase` | `impl FormInterface` (async), `FormState`, `FormCallbacks` | 10 |
| `#ajax` callbacks | `rupal_form::ajax`, `AjaxResponse` of rupal-render | 10 |
| `hook_theme()`, `template_preprocess_HOOK()`, `hook_preprocess_HOOK()` | `register_extension_theme!` plus the `RenderSetup` or `RegisterPreprocess` hook | 11 |
| `templates/*.html.twig` | The same files in the docroot (rupal-twig renders them) | 11 |
| `hook_element_info_alter()`, `#pre_render`, `#lazy_builder` | The `RenderSetup` and `RequestCallbacks` hooks | 11 |
| `config/install`, `config/optional` | `default_config/<module>.yml` + `rupal_config::default_config!` | 12 |
| `config/schema` | `rupal_config::config_schema!` declarations in `src/config_schema.rs` | 12 |
| Content entity type | Not open to contrib yet (section 13) | 13 |
| `hook_update_N()`, `hook_post_update_NAME()` | `rupal_update::hook_update_n!`, `post_update!` | 14 |
| `hook_tokens()`, `hook_token_info()` | `TokensHook`, `TokenInfoHook` | 15 |
| `hook_mail()`, `hook_mail_alter()` | `MailHook`, `MailAlter` | 15 |
| `*.libraries.yml`, `#attached` | The same file in the docroot; `#attached` in render arrays | 15 |
| `hook_views_data()` | `ViewsDataRegistration` | 15 |
| Kernel test, functional test | Golden fixture from PHP, parity scenario, browser journey | 16 |

## 3. Make the crate and link it

### 3.1 The crate

Make a crate outside the Rupal workspace, like `examples/contrib/hello_contrib`.

1. Name the crate `rupal-contrib-<module>`. The module name can differ from the crate name
   ([hello_contrib/Cargo.toml](../../examples/contrib/hello_contrib/Cargo.toml)).
2. Add the `rupal` facade as a dependency. Use the same version as the site.
3. Add each module crate whose hooks, services or plugin types you use (here: `spike_a`).
4. Add the framework crates that your code needs (`rupal-page`, `rupal-form`, `rupal-update`, ...).
5. Copy the lints of the workspace: `unsafe_code = "forbid"`, `unwrap_used = "deny"`,
   `expect_used = "deny"` ([examples/contrib/Cargo.toml](../../examples/contrib/Cargo.toml)).

Name the module once, in `lib.rs`
([hello_contrib/src/lib.rs:15](../../examples/contrib/hello_contrib/src/lib.rs#L15)):

```rust
rupal::hook::module!("contrib_hello", dependencies = ["spike_a"]);
```

`module!` names the module for the hook, service and plugin registries: the machine name and
`dependencies` ([rupal-hook/src/module.rs:98](../../crates/rupal-hook/src/module.rs#L98)). The
kernel installs the dependencies with the module. The info file itself (`name`, `type`,
`package`, `configure`, `version`, `dependencies`, ...) and the other definitions are an
`rupal_extension::Extension` constant that the crate registers (section 4).

The macros read your `Cargo.toml`. They emit `::rupal::...` paths when the crate depends on
the facade only, and `::rupal_hook::...` paths when it depends on `rupal-hook`.

### 3.2 The site binary

Do these steps in the crate of the site binary (`rupal-cli` or your own binary):

1. Add the crate to `Cargo.toml`.
2. Name the crate once in the code with `link_modules!`
   ([examples/contrib/site/src/main.rs:13](../../examples/contrib/site/src/main.rs#L13),
   [rupal-cli/src/main.rs:9](../../crates/rupal-cli/src/main.rs#L9)).
3. Build the binary again.
4. Enable the module: `module: { mymodule: 0 }` in `core.extension`, or `kernel.install(&["mymodule"])`.

```rust
rupal_kernel::link_modules!(spike_a, rupal_contrib_hello);
```

If you forget step 2, the linker drops the crate. Boot then fails with `NotCompiledIn`.
A test binary must name the crates too: `use rupal_contrib_x as _;`.

## 4. Definitions in Rust

Rupal reads no `*.info.yml`, `*.routing.yml`, `*.permissions.yml`, `*.links.*.yml`,
`*.breakpoints.yml`, `*.ckeditor5.yml`, `*.icons.yml`, `*.component.yml` or `*.services.yml`.
Each extension is one `rupal_extension::Extension` constant
([rupal-extension/src/lib.rs](../../crates/rupal-extension/src/lib.rs)). Core's 75 are in
`crates/rupal-extension/src/defs/<name>.rs` (read one as the example, `node.rs`). A contrib crate
registers its own next to `module!`
([modules/rupal_parity/src/lib.rs](../../modules/rupal_parity/src/lib.rs)):

```rust
use rupal_extension::Val::{List, Str};
use rupal_extension::{Extension, ExtensionKind, ExtensionPath, Permission, Route};

const EXTENSION: Extension = Extension::new(
    "mymodule",
    ExtensionKind::Module,
    ExtensionPath::Root("modules/contrib/mymodule"),
    &[
        ("name", Str("My module")),
        ("type", Str("module")),
        ("package", Str("Other")),
        ("dependencies", List(&[Str("drupal:node")])),
    ],
)
.with_routes(&[Route {
    name: "mymodule.page",
    path: "/mymodule",
    defaults: &[("_controller", Str(r"\Drupal\mymodule\Controller\Page::view"))],
    requirements: &[("_permission", "access content")],
    ..Route::DEFAULT
}])
.with_permissions(&[Permission {
    name: "administer mymodule",
    title: "Administer my module",
    description: None,
    restrict_access: true,
}]);
rupal_extension::register!(EXTENSION);
```

The values are the YAML values as PHP decodes them: `Val` maps keep their key order, numeric
string keys become integer keys, requirements are strings. Keep Drupal's names (route names,
permission machine names, link IDs). Readers:

| Definition | Reader |
|---|---|
| info | `rupal_extension::find()`: installer `ExtensionList`, `/admin/modules`, update status, themes |
| routes | `RouteTable::build_with()` ([rupal-http/src/routes.rs](../../crates/rupal-http/src/routes.rs)) |
| menu links, local tasks, local actions | rupal-menu (`Extension::declared()`, `declared_definitions()`) |
| permissions | the Views permission stand-in, help, recipes, `/admin/modules`. Access checks read the role config (`user.role.*`). |
| breakpoints, CKEditor 5 plugins, icon packs, components | responsive_image, ckeditor5, rupal-theme, rupal-asset |
| cache bins | the module uninstaller (`removeCacheBins()`) |
| `hook_help()`, `#[RemoveHook]` | `/admin/modules` (`HelpHook`, `RemovedHook`) |

Still in the docroot (phase 13.4–13.10): `<module>.libraries.yml` (rupal-asset),
`templates/*.html.twig` (rupal-theme). `config/install`, `config/optional` and `config/schema` are
not read: the crate ships its default config and declares its schema in Rust (section 12).
Services are Rust (section 6).

## 5. Hooks

### 5.1 Implement a hook

Put `#[hook(HookType)]` on a free function. The function gets the hook context as `&mut` and
returns the hook output. No closures and no state: get state from the context or from services.

```rust
#[hook(SpikeAlter, order = last)]            // #[Hook('spike_alter', order: Order::Last)]
fn spike_alter(log: &mut SpikeLog) {
    log.calls.push("contrib_hello");
}
```

Source: [hello_contrib/src/lib.rs:18](../../examples/contrib/hello_contrib/src/lib.rs#L18).
Order options: `order = first`, `last`, `before(module, "module::function")`, `after(module)`.
Change the implementation of another module with `reorder_hook!` and `remove_hook!`
([modules/spike_c/src/lib.rs:18](../../modules/spike_c/src/lib.rs#L18)). The rules apply only
while your module is enabled. Order inside one module is by function identifier (Drupal: file
scan order), see [module-model.md](module-model.md).

### 5.2 Hook types that exist

Only these hooks exist as Rust types now. A PHP hook that is not here has no dispatch in Rupal.

| PHP hook | Rust type | Declared in | Real implementation |
|---|---|---|---|
| `hook_page_attachments()` | `rupal_page::hooks::PageAttachments` | [rupal-page/src/hooks.rs:48](../../crates/rupal-page/src/hooks.rs#L48) | [modules/system/src/lib.rs:43](../../modules/system/src/lib.rs#L43), [modules/big_pipe/src/lib.rs:18](../../modules/big_pipe/src/lib.rs#L18) |
| `hook_page_attachments_alter()` | `PageAttachmentsAlter` | [hooks.rs:57](../../crates/rupal-page/src/hooks.rs#L57) | contrib API (A); default_admin's alter is theme code in `rupal-page/src/themes.rs` |
| `hook_page_top()` | `PageTop` | [hooks.rs:193](../../crates/rupal-page/src/hooks.rs#L193) | [modules/navigation/src/lib.rs:81](../../modules/navigation/src/lib.rs#L81) |
| `RenderEvents::SELECT_PAGE_DISPLAY_VARIANT` | `SelectPageDisplayVariant` | [hooks.rs:129](../../crates/rupal-page/src/hooks.rs#L129) | [modules/block/src/lib.rs:38](../../modules/block/src/lib.rs#L38) |
| `RoutingEvents::DYNAMIC` and `ALTER` (route subscribers) | `RoutesAlter` (`rupal_routes_alter`) | [hooks.rs:219](../../crates/rupal-page/src/hooks.rs#L219) | [modules/views/src/routes.rs:247](../../modules/views/src/routes.rs#L247), [modules/jsonapi/src/routes.rs:137](../../modules/jsonapi/src/routes.rs#L137) |
| Rupal only: element types, `#pre_render`, preprocess, theme suggestions | `RenderSetup` (`rupal_render_setup`) | [hooks.rs:163](../../crates/rupal-page/src/hooks.rs#L163) | [modules/filter/src/lib.rs:229](../../modules/filter/src/lib.rs#L229) |
| Rupal only: preprocess callbacks by name | `RegisterPreprocess` (`rupal_register_preprocess`) | [hooks.rs:111](../../crates/rupal-page/src/hooks.rs#L111) | [modules/system/src/admin.rs:356](../../modules/system/src/admin.rs#L356) |
| Rupal only: `#lazy_builder` callbacks that need request services | `RequestCallbacks` (`rupal_request_callbacks`) | [hooks.rs:86](../../crates/rupal-page/src/hooks.rs#L86) | [modules/user/src/block.rs:156](../../modules/user/src/block.rs#L156) |
| `hook_form_alter()` | `rupal_form::FormAlter` | [rupal-form/src/alter.rs](../../crates/rupal-form/src/alter.rs) | [modules/field_ui/src/form_alter.rs](../../modules/field_ui/src/form_alter.rs) |
| `hook_form_FORM_ID_alter()`, `hook_form_BASE_FORM_ID_alter()` | declared per form with `rupal_form::declare_form_alter!` (`rupal_module_node::FormNodeFormAlter`, `FormNodeTypeFormAlter`) | [modules/node/src/lib.rs](../../modules/node/src/lib.rs) | [modules/menu_ui/src/form_alters.rs](../../modules/menu_ui/src/form_alters.rs) |
| `hook_tokens()` | `rupal_token::TokensHook` | [rupal-token/src/lib.rs:352](../../crates/rupal-token/src/lib.rs#L352) | [modules/system/src/tokens.rs:11](../../modules/system/src/tokens.rs#L11), [modules/node/src/tokens.rs:58](../../modules/node/src/tokens.rs#L58) |
| `hook_tokens_alter()` | `TokensAlter` | [rupal-token/src/lib.rs:384](../../crates/rupal-token/src/lib.rs#L384) | contrib API (A) |
| `hook_token_info()` | `TokenInfoHook` | [rupal-token/src/lib.rs:433](../../crates/rupal-token/src/lib.rs#L433) | contrib API (B) |
| `hook_mail()` | `rupal_mail::MailHook` | [rupal-mail/src/lib.rs:168](../../crates/rupal-mail/src/lib.rs#L168) | [modules/user/src/mail.rs:46](../../modules/user/src/mail.rs#L46) |
| `hook_mail_alter()` | `MailAlter` | [rupal-mail/src/lib.rs:183](../../crates/rupal-mail/src/lib.rs#L183) | contrib API (A) |
| `hook_node_grants()` | `rupal_entity::access::NodeGrants` | [rupal-entity/src/access.rs:92](../../crates/rupal-entity/src/access.rs#L92) | [crates/rupal-entity/tests/live_access.rs:35](../../crates/rupal-entity/tests/live_access.rs#L35) (test module) |
| `hook_node_access_records()` | `NodeAccessRecords` | [rupal-entity/src/access.rs:100](../../crates/rupal-entity/src/access.rs#L100) | [crates/rupal-entity/tests/live_access.rs:48](../../crates/rupal-entity/tests/live_access.rs#L48) (test module) |
| Services tagged `config.factory.override` | `rupal_config::ConfigFactoryOverrides` | [rupal-config/src/factory.rs:125](../../crates/rupal-config/src/factory.rs#L125) | contrib API (C); test module [rupal-config/tests/override_parity.rs:263](../../crates/rupal-config/tests/override_parity.rs#L263) |
| `hook_<plugin type>_info_alter()` | the `alter = ...` hook of a plugin type | `declare_plugin_type!` | [modules/spike_c/src/lib.rs:45](../../modules/spike_c/src/lib.rs#L45) |

"Contrib API" rows: Rupal invokes the hook, no ported core module implements it (checked
against Drupal 12.0.0-rc1 core):

- (A) No core module implements it in PHP either (`hook_page_attachments_alter()`: only the
  default_admin theme; `hook_tokens_alter()`, `hook_mail_alter()`: none). The hook is there for
  contrib modules.
- (B) Seven core modules implement `hook_token_info()` (file, node, user, views, system,
  taxonomy, comment), but nothing in Rupal reads `Token::info()` yet (the token browser and the
  token help of the admin forms are not ported). Port a module's token info when a consumer
  comes; `hook_tokens()` (the replacements) is ported.
- (C) In core only the language module adds a config override (`language.config_factory_override`);
  it belongs to the language module port.

Hooks with a `rupal_` name have no PHP equivalent. PHP finds that code through the container
and the theme registry. Rupal asks the modules once per page.

### 5.3 Declare a new hook

A contrib module can declare its own hook (Drupal: `mymodule.api.php`). Other modules then
depend on your crate and implement it.

```rust
rupal::hook::declare_hook! {
    /// `hook_contrib_hello_info()`.
    pub struct HelloInfo: "contrib_hello_info" {
        context<'a> = HelloInfoArgs<'a>;   // what each implementation gets as &mut
        output = String;                   // what each implementation returns
    }
}
```

Source: [hello_contrib/src/lib.rs:67](../../examples/contrib/hello_contrib/src/lib.rs#L67).
Invoke it with one snapshot: `snapshot.hooks().invoke_all::<HelloInfo>(&mut args)`
([site/src/main.rs:119](../../examples/contrib/site/src/main.rs#L119)). Use `output = ()` for
an alter hook.

## 6. Services

Write each entry of `mymodule.services.yml` as Rust:

| `services.yml` | Rust |
|---|---|
| A new service ID with an interface | `declare_service! { pub struct BannerService: "contrib_hello.banner" => dyn Banner; }` ([hello_contrib/src/lib.rs:88](../../examples/contrib/hello_contrib/src/lib.rs#L88)) |
| `class:` and `arguments: ['@other']` | `#[service(BannerService)] fn banner(greeter: Inject<GreeterService>) -> GreeterBanner` ([hello_contrib/src/lib.rs:102](../../examples/contrib/hello_contrib/src/lib.rs#L102)) |
| `@?other` (optional) | `Option<Inject<S>>` |
| `decorates: other` | `#[service(S, decorates)] fn f(inner: Arc<dyn Trait>) -> T` ([hello_contrib/src/lib.rs:32](../../examples/contrib/hello_contrib/src/lib.rs#L32), [modules/rupal_parity/src/lib.rs:60](../../modules/rupal_parity/src/lib.rs#L60)) |
| `decoration_priority: 10` | `#[service(S, decorates, priority = 10)]` |
| Same service ID in a later module | `#[service(S, replace)]` ([modules/spike_c/src/lib.rs:39](../../modules/spike_c/src/lib.rs#L39)) |

Get a service from the snapshot: `snapshot.services().get::<BannerService>()?`. Services live
as long as the snapshot. The services of a module exist only while the module is enabled
([site/src/main.rs:119](../../examples/contrib/site/src/main.rs#L119)).

Most request code does not use the container. Controllers get `RequestServices`
(database, session, CSRF, time) from the request (section 8).

## 7. Plugins

Register a plugin with `#[plugin(Type, id = "...", definition = ...)]` on a struct. Implement
`CreatePlugin<Type>` and the instance trait of the type. Plugin types that exist:

| Plugin type (PHP) | Rust type | Declared in | Real plugin |
|---|---|---|---|
| Block (`#[Block]`) | `rupal_page::blocks::Block` | [rupal-page/src/blocks.rs:92](../../crates/rupal-page/src/blocks.rs#L92) | [modules/user/src/block.rs:33](../../modules/user/src/block.rs#L33) |
| HTML controller (`_controller`, `_form`) | `rupal_page::controller::Controller` | [rupal-page/src/controller.rs:82](../../crates/rupal-page/src/controller.rs#L82) | [modules/system/src/controller.rs:20](../../modules/system/src/controller.rs#L20) |
| Response controller | `rupal_page::api::ApiController` | [rupal-page/src/api.rs:89](../../crates/rupal-page/src/api.rs#L89) | [modules/jsonapi/src/lib.rs:32](../../modules/jsonapi/src/lib.rs#L32) |
| Page display variant (`#[PageDisplayVariant]`) | `rupal_page::variant::DisplayVariant` | [rupal-page/src/variant.rs:110](../../crates/rupal-page/src/variant.rs#L110) | [modules/block/src/lib.rs:104](../../modules/block/src/lib.rs#L104) |
| Field type (`#[FieldType]`) | `rupal_entity::plugin::FieldType` | [rupal-entity/src/plugin.rs:25](../../crates/rupal-entity/src/plugin.rs#L25) | [rupal-field/src/field_types.rs:137](../../crates/rupal-field/src/field_types.rs#L137) |
| Field widget (`#[FieldWidget]`) | `rupal_field::widget::FieldWidget` | [rupal-field/src/widget.rs:186](../../crates/rupal-field/src/widget.rs#L186) | [rupal-field/src/widget.rs:975](../../crates/rupal-field/src/widget.rs#L975), [modules/link/src/plugins.rs:99](../../modules/link/src/plugins.rs#L99) |
| Field formatter (`#[FieldFormatter]`) | `rupal_entity::plugin::FieldFormatter` | [rupal-entity/src/plugin.rs:79](../../crates/rupal-entity/src/plugin.rs#L79) | [modules/link/src/plugins.rs:139](../../modules/link/src/plugins.rs#L139) |
| Validation constraint (`#[Constraint]`) | `rupal_typed_data::validation::Constraint` | [rupal-typed-data/src/validation.rs:67](../../crates/rupal-typed-data/src/validation.rs#L67) | [modules/link/src/plugins.rs:235](../../modules/link/src/plugins.rs#L235) |

A field widget is one `#[plugin(FieldWidget)]` (`rupal_field::widget`). Its definition holds
the attribute fields and `behavior: Some(&MyWidget)`, a `&'static dyn WidgetBehavior` with
`formElement()`, `massageFormValues()` and `defaultSettings()`; entity forms use it. The
instance (`Widget`) gives `settingsSummary()`. `behavior: None` registers a widget whose form
is not ported (entity forms skip it).

```rust
#[plugin(Block, id = "user_login_block", definition = BlockDefinition {
    admin_label: Cow::Borrowed("User login"),
    provider: Cow::Borrowed("user"),
    kind: BlockKind::Normal,
})]
#[derive(Debug)]
pub struct UserLoginBlock;

impl CreatePlugin<Block> for UserLoginBlock {
    fn create(_args: CreateArgs<'_, Block>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}
```

Two plugins of one type with the same ID make the install fail. Change the definitions of
other modules with the alter hook of the plugin type. Derivers: `deriver = my_fn`
([module-model.md](module-model.md)). A contrib module can declare its own plugin type with
`declare_plugin_type!` ([modules/spike_a/src/plugins.rs:35](../../modules/spike_a/src/plugins.rs#L35)).

These PHP plugin types are **not** open to contrib crates yet. Their IDs are a closed list in
one crate:

| PHP plugin type | Where the closed list is |
|---|---|
| Views handlers and plugins (fields, filters, sorts, areas, styles, ...) | [modules/views/src/plugins.rs:10](../../modules/views/src/plugins.rs#L10) (`PORTED`), behavior in `handlers.rs` |
| Block visibility conditions (`#[Condition]`) | [modules/block/src/conditions.rs:14](../../modules/block/src/conditions.rs#L14) |
| Actions (`#[Action]`) | [modules/node/src/actions.rs](../../modules/node/src/actions.rs) (`NodeActionPlugin`) |
| Mail backends (`#[Mail]`) | `MailManager::register()` ([mail.md](mail.md)) |
| Field type storage (columns, schema, properties) | the static table `FIELD_TYPES` in [rupal-entity/src/field_type.rs](../../crates/rupal-entity/src/field_type.rs) |

## 8. Controllers

A route default `_controller`, `_form`, `_entity_view`, `_entity_list` or `_entity_form`
selects a `Controller` plugin. The plugin ID is the PHP callable with `::` changed to `.` and
without the leading backslash (`route_controller_id()`,
[rupal-page/src/controller.rs:103](../../crates/rupal-page/src/controller.rs#L103)).

1. Declare the route in the module's `Extension` (section 4).
2. Register a `Controller` plugin with the same callable.
3. Implement `HtmlController`. Return a render array in `MainContent`, or implement `handle()`
   for forms, redirects and database access.

```rust
#[plugin(Controller, id = "Drupal\\system\\Controller\\Http4xxController.on4xx", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\system\\Controller\\Http4xxController::on4xx"),
})]
```

Source: [modules/system/src/controller.rs:20](../../modules/system/src/controller.rs#L20).
`handle()` gets a `ControllerRequest` with `RequestServices` (connection, session, session
manager, CSRF generator, time) and returns `ControllerResponse` (a page, a redirect or a
response). Example with a form: [modules/user/src/controllers.rs:254](../../modules/user/src/controllers.rs#L254).

A controller that returns a complete response (JSON, XML, a file) is an `ApiController` plugin
([modules/jsonapi/src/lib.rs:32](../../modules/jsonapi/src/lib.rs#L32)). It builds its own
errors. rupal-http calls it before the HTML page pipeline.

A route without a plugin answers 501 with `X-Rupal-Not-Implemented: <route>`. Use this to find
the controllers that you must port.

## 9. Routes

Static routes are declarations (section 4). rupal-http builds the table from the declared
routes of each enabled module.

Dynamic routes and route alters (`RouteSubscriber`, `route_callbacks:`) use the `RoutesAlter`
hook. The hook runs once when rupal-http builds the route table. To read config objects in
the hook, register their prefix:

```rust
inventory::submit! {
    rupal_page::hooks::RouteConfigPrefix("views.view.")
}

#[rupal_hook::hook(rupal_page::hooks::RoutesAlter)]
pub fn routes_alter(args: &mut rupal_page::hooks::RoutesAlterArgs<'_>) {
    // args.config: the config objects of the prefixes; args.collection: the routes.
}
```

Source: [modules/views/src/routes.rs:242](../../modules/views/src/routes.rs#L242). Your crate
needs `inventory` as a dependency for `inventory::submit!`.

PHP `#[Route]` attributes on controller classes: declare them as `Route` constants with
`source: RouteSource::Attribute` (section 4), or add them in `RoutesAlter`. Core's attribute
routes are in `crates/rupal-extension/src/defs/<module>.rs`.

Access checks: `_permission`, `_access`, `_csrf_token`, `_entity_access` and the other core
checks run in rupal-http. A route with an unported check answers 501. `_custom_access`
callables are not open to contrib crates yet.

## 10. Forms

Implement `rupal_form::FormInterface`
([rupal-form/src/builder.rs:34](../../crates/rupal-form/src/builder.rs#L34)). The methods are
async. The form is a PHP-shaped array (`PhpArray`), like in PHP.

| PHP | Rust |
|---|---|
| `getFormId()` | `fn form_id(&self) -> String` |
| `buildForm()` | `async fn build_form(&self, form, state, ctx) -> Result<PhpArray>` |
| `validateForm()` | `async fn validate_form(...)` (default: nothing) |
| `submitForm()` | `async fn submit_form(...)` |
| `'#submit' => ['::otherSubmit']` | `async fn call_method(&self, "otherSubmit", ...)` |
| `$form_state->setRedirect()` | `state.set_redirect("<front>", PhpArray::new())` |
| `$this->messenger()` | `ctx.messenger` (`SessionMessenger` on pages) |

Real form: [modules/user/src/logout.rs:73](../../modules/user/src/logout.rs#L73)
(`ConfirmFormBase`). Show it from a controller with `rupal_page::form::form_page()`
([rupal-page/src/form.rs:240](../../crates/rupal-page/src/form.rs#L240)). To add callbacks or
alters first, make the `FormContext` of the request with `rupal_page::form::form_context()`
and run the form with `rupal_page::form::run_form()`
([modules/node/src/form.rs:1682](../../modules/node/src/form.rs#L1682)).

Callbacks by name (`#process`, `#value_callback`, `#element_validate`, `#validate`, `#submit`
that are not `::method`, `#machine_name` `exists`) are trusted callbacks. Register them in
`FormCallbacks` ([rupal-form/src/builder.rs:196](../../crates/rupal-form/src/builder.rs#L196)).
An unknown name is an error, never PHP's string-to-code call.

AJAX: `#ajax` works like PHP (`rupal_form::ajax`,
[rupal-form/src/ajax.rs](../../crates/rupal-form/src/ajax.rs)). The AJAX callback returns
a render array or an `AjaxResponse` with commands (rupal-render `ajax`). Only the core
callbacks are ported. Test an AJAX form with a browser journey (section 16).

Form alters are typed hooks. `hook_form_alter()` is `rupal_form::FormAlter`. A
form-specific alter (`hook_form_FORM_ID_alter()`, `hook_form_BASE_FORM_ID_alter()`) is a hook
type that the crate of the form declares, for example
`rupal_module_node::FormNodeFormAlter` ("form_node_form_alter"):

```rust
#[rupal_hook::hook(rupal_module_node::FormNodeFormAlter)]
pub fn form_node_form_alter(args: &mut rupal_form::FormAlterArgs<'_>) {
    // $form_state->getFormObject() instanceof NodeForm
    let Some(node_form) = args.form_object::<rupal_module_node::form::NodeForm>() else {
        return;
    };
    // args.form, args.state, args.form_id, args.ctx (request, user)
}
```

Source: [modules/menu_ui/src/form_alters.rs](../../modules/menu_ui/src/form_alters.rs).
Declare the alter of your own form with
`rupal_form::declare_form_alter! { pub struct FormMyFormAlter: "form_my_form_alter"; }` and
return `Some(self)` from `FormInterface::as_any()` if alters should read the form object. The
order is PHP's: the three hooks' implementations grouped by module in module order, then the
active theme's alters (`rupal_form::theme_form_alter!`). Alters are synchronous: load what
they need before the build (the node form loads menu_ui's parent options).

## 11. Theme hooks and templates

### 11.1 `hook_theme()`

Register the `hook_theme()` data and the preprocess hooks of the module. The registry is data,
not reflection.

```rust
rupal_theme::register_extension_theme!(module "link", registration);

pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: vec![ThemeHookDef::new("link_formatter_link_separate")
            .variables([("title", Value::Null), ("url_title", Value::Null), ("url", Value::Null)])
            .initial_preprocess("Drupal\\link\\Hook\\LinkThemeHooks:preprocessLinkFormatterLinkSeparate")],
        preprocess: vec![],       // the preprocess_HOOK hooks the module implements
        registry_alter: None,     // hook_theme_registry_alter()
    }
}
```

Source: [modules/link/src/hook_theme.rs:11](../../modules/link/src/hook_theme.rs#L11). Keep the
key order of the PHP `hook_theme()` array: the registry keeps it. Two registrations for one
extension are an error. Core keeps stand-ins for modules without a registration in
`crates/rupal-theme/src/hook_theme/recorded.rs`.

### 11.2 Preprocess callbacks

The registry names each preprocess callback (`initial preprocess`, `preprocess functions`).
Register the Rust function under the same name in the `RenderSetup` or `RegisterPreprocess`
hook:

```rust
#[rupal_hook::hook(RegisterPreprocess)]
pub fn register_preprocess(args: &mut PreprocessRegistration<'_>) {
    args.registry.register(
        "Drupal\\system\\Theme\\SystemAdminThemePreprocess:preprocessAdminPage",
        |v, _| preprocess_admin_page(v),
    );
}
```

Source: [modules/system/src/admin.rs:356](../../modules/system/src/admin.rs#L356). A name with
no registered callback is recorded as missing, and the render golden test fails on it.

### 11.3 Templates, element types and lazy builders

- Keep the `templates/*.html.twig` files in the module folder. rupal-twig renders them. Read
  [twig.md](twig.md) for the Twig features that rupal-twig supports.
- Register element types (`hook_element_info()`), `#pre_render` callbacks and theme
  suggestions in `RenderSetup`
  ([modules/filter/src/lib.rs:229](../../modules/filter/src/lib.rs#L229)).
- Register `#lazy_builder` callbacks that need the request (database, session) in
  `RequestCallbacks` ([modules/user/src/block.rs:156](../../modules/user/src/block.rs#L156)).
- Give each callback the PHP name (`Class::method`). An unknown name is
  `RenderError::UntrustedCallback`.

## 12. Config

Rupal reads no `config/` folder. The crate ships both parts itself:

- **Default config**: one YAML document `default_config/<module>.yml` with the keys `install`
  (PHP's `config/install`) and `optional` (`config/optional`), each a mapping of config name
  => data in file name order. Register it in `lib.rs`:
  `rupal_config::default_config!("mymodule", include_str!("../default_config/mymodule.yml"));`.
  The installer adds `_core.default_config_hash` from this data as PHP does.
- **Config schema**: one `rupal_config::config_schema! { provider: "mymodule", kind: Module,
  file: "mymodule.schema", types: { ... } }` for each schema file, in `src/config_schema.rs`
  (syntax: [rupal-config/src/schema/declare.rs](../../crates/rupal-config/src/schema/declare.rs)).
- **Update facts**: the installer stores the schema version and the existing post updates from
  the `rupal_update` registrations (section 14), not from `.install` files.
- The registrations are `inventory` items: link the crate (`link_modules!`).

- Read config through `ConfigFactory` or the cached storage (`DatabaseStorage::cached()`).
  Config entities keep the key order of the PHP rows.
- After a config save, invalidate the same cache tags as PHP (`config:<name>`, list tags).
- `rupal site:install` installs the config of the profile modules. Module install from
  the Extend page or a CLI command is not ported yet: `kernel.install()` changes only the
  registries.

## 13. Entities and fields

The content entity types are a fixed list in rupal-entity (`entity_types()`,
[rupal-entity/src/entity_type.rs:83](../../crates/rupal-entity/src/entity_type.rs#L83)). A
contrib crate cannot add an entity type yet. Use the core entity types and these APIs:

- Load, create and save: `rupal_entity::sql::SqlContentEntityStorage`, `rupal_entity::save`
  ([entity-typed-data.md](entity-typed-data.md)).
- Entity query: `rupal_entity::query::EntityQuery`.
- Configurable fields: `rupal_field::crud` (field storage DDL, displays) ([field.md](field.md)).
- Access: `rupal_entity::access` and the node grant hooks ([access.md](access.md)).

## 14. Updates

Register each `hook_update_N()` and `hook_post_update_NAME()` in `src/updates.rs` of the crate
([modules/system/src/updates.rs:6](../../modules/system/src/updates.rs#L6), [update.md](update.md)):

```rust
rupal_update::update_last_removed!("mymodule", 10000);
rupal_update::hook_update_n!("mymodule", 10001, "Add the foo table.", mymodule_update_10001);
rupal_update::hook_update_n!("mymodule", 10002, "Not ported yet.", not_implemented);
rupal_update::post_update!("mymodule", "fix_bar", "Fix the bar config.", mymodule_post_update_fix_bar);
```

- Copy the description exactly as PHP computes it from the doc comment.
- Keep the numbers of the PHP functions. `rupal updatedb` and `drush updatedb` must agree.
- Write bookkeeping rows in PHP format. `UpdateContext::php_state` does this.
- `hook_install()`, `hook_uninstall()` and `hook_schema()` are not open to contrib crates yet.
  They are in rupal-installer for the minimal profile modules
  ([rupal-installer/src/modules.rs:32](../../crates/rupal-installer/src/modules.rs#L32)).

## 15. Tokens, mail, libraries, Views data

**Tokens.** Implement `TokensHook`. Read config, URLs and the current user only through
`args.service.env()` (`TokenEnvironment`). Load entities before the replacement. Add the cache
tags of each value to `args.metadata`
([modules/system/src/tokens.rs:11](../../modules/system/src/tokens.rs#L11), [token.md](token.md)).

**Mail.** Implement `MailHook` for the mails of your module. `MailManager::mail()` calls only
the `hook_mail()` of the sending module, then all `MailAlter` implementations
([modules/user/src/mail.rs:46](../../modules/user/src/mail.rs#L46), [mail.md](mail.md)).

**Libraries.** Keep `<module>.libraries.yml` and the CSS and JS files. Attach them with
`#attached` in render arrays or with `PageAttachmentsArgs::library()`. Aggregation gives the
same URLs and bodies as PHP. `hook_library_info_alter()` and `hook_js_settings_alter()`
are not open to contrib crates yet (`rupal_asset::AssetHooks`, [assets.md](assets.md)).

**Views data.** Submit a `ViewsDataRegistration { module, build }` with `inventory::submit!`
([modules/views/src/data.rs:119](../../modules/views/src/data.rs#L119)). Only the handler IDs of
`plugins::PORTED` work (section 7).

## 16. Tests

Prove each part against PHP Drupal 12.0.0-rc1. Use the level that fits:

| Level | What | Example |
|---|---|---|
| Golden fixture | A PHP script runs the PHP code on the reference site (`drush php:script`) and writes JSON. A Rust test reads the JSON. Store it in `tests/fixtures/` of the crate. | `crates/rupal-theme/tests/fixtures/generate.sh`, `crates/rupal-token/tests/fixtures/token_corpus.php` |
| Registry check | The Rust registrations equal the PHP source (numbers, names, descriptions). | `crates/rupal-cli/tests/update_registry.rs` |
| HTML parity | `rupal serve` and PHP serve the same pages. The harness normalizes and compares them. | `parity/scenarios-html/*.yml`, `scripts/parity-html.sh`, `scripts/parity-html-admin.sh` ([page.md](page.md)) |
| Database parity | The same actions on PHP and Rupal give the same rows. | `crates/rupal-installer/tests/parity.rs`, `crates/rupal-update/tests/fixtures/parity.sh` |
| Browser journey | Playwright does a user task (forms, AJAX, uploads) on both sides. Python scripts compare pages and rows. | `parity/journeys/<module>/` (README in each folder) |
| Contrib smoke test | The module installs and uninstalls at runtime. Its hooks, services and plugins follow. | [examples/contrib/site/src/main.rs](../../examples/contrib/site/src/main.rs) |

Rules:

1. Write the fixture or the test first. Then write the code.
2. Run PHP only in DDEV (PHP 8.5). Run Drush as user `dev`.
3. Use a scratch database or a scratch site for tests that write. Do not write to the shared
   reference site without cleanup.
4. Read [data-formats.md](data-formats.md) before you write a row that PHP also reads.
5. Run the test of the contrib example:
   `cargo test --manifest-path examples/contrib/Cargo.toml`.

## 17. Checklist for one module

1. List the data files and the PHP classes of the module (`find`, `scripts/drupal-counts.sh`).
2. Make the crate, `module!`, and the `link_modules!` line (section 3).
3. Port the services and the hooks (sections 5 and 6).
4. Port the plugins (section 7). Check the closed lists.
5. Port the controllers and forms of each route (sections 8 to 10). Use the 501 answers as a list.
6. Register the theme data and the preprocess callbacks (section 11).
7. Register the updates (section 14).
8. Add golden fixtures and one parity scenario or journey (section 16).
9. Write a guide in `docs/guides/modules/<module>.md`.

## 18. Gaps for contrib modules

These parts are not open to a crate outside the workspace yet:

- Content entity types (fixed list in rupal-entity) and field type storage (`FIELD_TYPES`).
- `hook_install()`, `hook_uninstall()`, `hook_schema()`, `hook_requirements()` (except the
  update phase), module install with config from a CLI command or the UI.
- `hook_entity_*()` hooks as typed hooks.
- Views handlers, conditions, actions, mail backends (closed lists).
- `hook_library_info_alter()`, `hook_js_settings_alter()`, `hook_help()`, `_custom_access`.
- One version for all `rupal-*` crates is not published yet. Use path or git dependencies with
  one revision for the site and all modules.
