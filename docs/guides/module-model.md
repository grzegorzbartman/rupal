# Module model: modules, hooks, services, plugins, install and uninstall

Crates: `rupal-hook` (hooks, module identity), `rupal-service` (service container),
`rupal-plugin` (plugin types and managers), `rupal-macros` (`#[hook]`, `#[service]`,
`#[plugin]`), `rupal-kernel` (`core.extension`, snapshots, install/uninstall), `rupal`
(facade: `rupal::hook`, `rupal::service`, `rupal::plugin`, `rupal::kernel`).

## Rules

- All modules are compiled into the binary. `core.extension` says which are enabled.
- Code that runs in a request takes **one** snapshot at the start and uses it to the end:
  `let snapshot = kernel.snapshot();`. Do not call `kernel.snapshot()` again in the same request.
- Never cache a hook list, a module list or anything derived from them outside a snapshot.
- Each module crate names its module once: `rupal_hook::module!("name", dependencies = [...]);`.
- The binary names each module crate once: `rupal_kernel::link_modules!(crate_a, crate_b);`.
  Without it the crate is not linked and boot fails with `NotCompiledIn`.

## Declare a hook

Put the hook in the crate that owns it (Drupal: the module with the `*.api.php`).

```rust
pub struct NodePresaveArgs<'a> { pub node: &'a mut Node }

rupal_hook::declare_hook! {
    /// `hook_node_presave()`.
    pub struct NodePresave: "node_presave" {
        context<'a> = NodePresaveArgs<'a>;   // what implementations get as &mut
        output = ();                         // what each implementation returns
    }
}
```

Keep the Drupal hook name (without `hook_`) in the string. Use `output = ()` for alter
hooks; use a value type for info hooks (the caller merges the outputs).

## Implement a hook

```rust
rupal_hook::module!("my_module", dependencies = ["node"]);

#[rupal_hook::hook(node::NodePresave)]
fn node_presave(args: &mut node::NodePresaveArgs<'_>) { /* ... */ }

#[rupal_hook::hook(node::NodePresave, order = first)]               // Order::First
#[rupal_hook::hook(node::NodePresave, order = last)]                // Order::Last
#[rupal_hook::hook(node::NodePresave, order = before(user, "x::f"))] // OrderBefore(modules, identifiers)
#[rupal_hook::hook(node::NodePresave, order = after(user))]          // OrderAfter
```

(One `#[hook]` for one function; the lines above show the options.)
The identifier of an implementation is `module_path::function`, for example `my_module::hooks::node_presave`.

Rules about implementations of other modules (they apply while your module is enabled):

```rust
rupal_hook::reorder_hook!(node::NodePresave, "other_module::node_presave", rupal_hook::Order::Last); // #[ReorderHook]
rupal_hook::remove_hook!(node::NodePresave, "other_module::node_presave");                           // #[RemoveHook]
```

## Invoke a hook

```rust
let hooks = snapshot.hooks();
hooks.invoke_all::<NodePresave>(&mut args);                   // invokeAll / alter: Vec<Output>
hooks.invoke_all_with::<HookInfo>(&mut args, |module, out| {}); // invokeAllWith, no allocation
hooks.invoke::<HookInstall>(module, &mut args);                 // one module
hooks.has_implementations::<NodePresave>();
```

## Order of implementations

Same as Drupal `HookCollectorPass`:

1. Module list order: weight, then name (`ModuleWeight::sort()`; negative weights sort by
   absolute value, a Drupal quirk).
2. Inside one module: by identifier (Drupal: file scan order).
3. Each implementation's own `order`, then `reorder_hook!` rules. `remove_hook!` removes.

## Services

Declare a service in the crate that owns it (Drupal: the module or `core/core.services.yml`).
The string is the Drupal service ID (metadata); the type after `=>` is what callers get.

```rust
pub trait TimeInterface: Send + Sync { fn request_time(&self) -> i64; }

rupal_service::declare_service! {
    /// `datetime.time`
    pub struct TimeService: "datetime.time" => dyn TimeInterface;
}
```

Provide, replace or decorate it in a module:

```rust
use rupal_service::{Inject, service};

#[service(TimeService)]                                // define (services.yml `class`)
fn time(stack: Inject<RequestStackService>) -> SystemTime { SystemTime::new(stack.0) }

#[service(TimeService, replace)]                       // a later module replaces the class
fn my_time() -> MyTime { MyTime }

#[service(TimeService, decorates)]                     // `decorates: datetime.time`
fn fixed_time(inner: Arc<dyn TimeInterface>, settings: Option<Inject<SettingsService>>) -> FixedTime { ... }

#[service(TimeService, decorates, priority = 10)]      // `decoration_priority: 10` (wraps first)
#[service(TimeService, module = "core")]               // a core service (always enabled)
```

Parameters are dependencies: `Inject<S>` (`@id`), `Option<Inject<S>>` (`@?id`). The
function returns `T`, `Result<T, E>` (`ServiceError: From<E>`) or `Arc<T>`.

Use a service:

```rust
let time = snapshot.services().get::<TimeService>()?;   // Arc<dyn TimeInterface>
snapshot.services().has::<TimeService>();
snapshot.services().registry().providers::<TimeService>(); // definition, then decorators inner to outer
snapshot.services().registry().service_ids();              // Drupal IDs, for debug output
```

Synthetic services (Drupal `synthetic: true`) are set by the kernel from runtime data:
`settings` comes from `Kernel::boot_with_settings(extension, Arc::new(settings))` and is in
every snapshot (`snapshot.services().get::<SettingsService>()`). Real example of a decorator:
`modules/rupal_parity` decorates the core `datetime.time` (`TimeService`).

Rules: services are made on first use and live as long as the snapshot. After an install
or uninstall, take the new snapshot to see the new services. Two modules that define the
same service without `replace` make the install fail (`AmbiguousDefinition`). Constructors
that need each other fail with `ServiceError::Circular`.

## Plugins

Declare a plugin type in the crate that owns it (Drupal: the plugin manager and the
attribute class). Name it like the PHP attribute class.

```rust
#[derive(Debug, Clone)]
pub struct FieldFormatterDefinition {           // the attribute fields
    pub label: Cow<'static, str>,
    pub field_types: &'static [&'static str],
}

pub trait Formatter: fmt::Debug { fn settings_summary(&self) -> Vec<String>; } // FormatterInterface

rupal_plugin::declare_plugin_type! {
    /// `plugin.manager.field.formatter`
    pub struct FieldFormatter: "field.formatter" {
        definition = FieldFormatterDefinition;
        instance = dyn Formatter;
        configuration = DisplayConfiguration;
        alter = FieldFormatterInfoAlter;          // optional: hook_field_formatter_info_alter
    }
}
```

Register a plugin in a module (see `modules/link/src/plugins.rs`):

```rust
#[plugin(FieldFormatter, id = "link", definition = FieldFormatterDefinition {
    label: Cow::Borrowed("Link"),
    field_types: &["link"],
    ..FieldFormatterDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct LinkFormatter { settings: LinkFormatterSettings }

impl CreatePlugin<FieldFormatter> for LinkFormatter {
    fn create(args: CreateArgs<'_, FieldFormatter>) -> Result<Self, PluginError> {
        // args.plugin_id, args.definition, args.configuration, args.services
    }
}
impl Formatter for LinkFormatter { ... }
```

A deriver (`#[plugin(Block, id = "system_menu_block", definition = ..., deriver = menus)]`)
returns `Derivative { id, definition }` values; the plugin IDs become `base:id`:

```rust
fn menus(args: DeriveArgs<'_, Block>) -> Result<Vec<Derivative<Block>>, PluginError> {
    let config = args.services.get::<ConfigFactoryService>()?;  // config and content via services
    ...
}
```

Use a plugin manager:

```rust
let formatters = snapshot.plugins::<FieldFormatter>();
formatters.definitions()?;                 // Arc<BTreeMap<PluginId, PluginDefinition<_>>>, sorted by ID
formatters.get_definition("link")?;        // .definition, .provider, .id()
formatters.create_instance("link", config)?; // Box<dyn Formatter>
formatters.clear_cached_definitions();     // after the config that a deriver reads changes
```

Rules: only plugins of enabled modules (and `core`) exist in a snapshot. Two enabled plugins
of one type with the same ID make the install fail; change other modules' definitions with
the plugin type's alter hook.

## Contrib modules and the facade

A contrib crate can depend on `rupal` alone and use `rupal::hook::module!`,
`#[rupal::hook::hook]`, `#[rupal::service::service]`, `#[rupal::plugin::plugin]`. The macros
read the crate's `Cargo.toml` to choose `::rupal_hook` or `::rupal::hook` paths.

## Install and uninstall

Kernel level (registries only, spike S4):

```rust
let kernel = Kernel::boot(CoreExtension::from_yaml(&yaml)?)?;
kernel.install(&["my_module"])?;   // adds dependencies, weight 0, new snapshot
kernel.uninstall(&["my_module"])?; // fails if an enabled module depends on it
```

Site level: `rupal_installer::module_installer` does what PHP's `ModuleInstaller` does
to the database, then the caller swaps the running site.

```sh
rupal pm:install menu_ui -y        # drush output; dependencies first (graph weight)
rupal pm:uninstall menu_ui menu_link_content link -y
```

| Step | Install (`install()`) | Uninstall (`uninstall()`) |
|---|---|---|
| Checks | module exists (PHP message), dependencies exist, the binary has every module (`is_available()`: `link_modules!` crates + `FRAMEWORK_MODULES`), no default config exists yet | validators: content, required, themes, database driver, profile, field types in use, filters in use (PHP messages) |
| Data | `Installer::install_modules()` per group (`container_rebuild_required` alone), then the module's `config/optional` and the `SiteOptional` config of other extensions | dependent config entities deleted (`user.role.*` fixed), `<module>.*` config, key store entries, entity type and `hook_schema()` tables, `core.extension`, post updates, cache bin tables, `system.schema` |
| After | all cache bins emptied | all cache bins emptied |

Then `HttpSite::rebuild_menu_links()` writes `menu_tree` (in place: `mlid`s kept,
`rupal_menu::links::write_rebuild_in_place()`). `rupal pm:*` does both.

`rupal serve` runs a `rupal_http::LiveSite`: one `HttpSite` per `core.extension` row behind an
`ArcSwap`. A request takes the current site once. The site is swapped when (a) the admin form
(`/admin/modules`, `/admin/modules/uninstall`: `modules/system/src/modules_page.rs`,
`uninstall_page.rs`) calls
`RequestServices::site_reload` after its install, or (b) the poll of the `core.extension` row
sees a change made by another process (`--extension-poll-ms`, default 1000, `0` = off). A new
site with an enabled module the binary does not have answers 503 to every request.

Proof scripts (scratch sites only, never the reference site):
`crates/rupal-installer/tests/fixtures/pm_parity.sh` (database deltas against PHP, goldens in
`tests/fixtures/pm/`), `pm_live.sh` (routes appear and disappear without a restart),
`pm_form.sh` (the admin form). Gaps.

## Contrib modules

See `examples/contrib/`, and the porting guide [contrib-porting.md](contrib-porting.md).
The contrib crate depends on the `rupal` facade (and on the modules whose hooks it
implements). The site adds the crate to `Cargo.toml`, adds it to `link_modules!`, builds,
and enables the module in `core.extension`.

## Form alters

`hook_form_alter()` and the form-specific alters are hooks too (`rupal_form::alter`):
implement `rupal_form::FormAlter` or the type that the crate of the form declares with
`rupal_form::declare_form_alter!`. The form builder merges the three hooks' implementations
per module in module order, then runs the active theme's alters (`theme_form_alter!`).
See [contrib-porting.md](contrib-porting.md) section 10.

## Not yet done

`hook_install`/`hook_uninstall` as typed hooks (the modules that need them have them as data in
rupal-installer), `HookDependsOnModule`. Theme hooks are done: `register_extension_theme!` ([theme.md](theme.md)). Services: tags and collectors, `shared: false`, parameters. Plugins: plugin collections, fallback IDs, a discovery cache across
processes, plugin managers as services.
