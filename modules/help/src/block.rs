//! `HelpBlock` (`help_block`): the `hook_help()` texts of the route.

use std::borrow::Cow;
use std::sync::Arc;

use rupal_hook::Hook;
use rupal_page::blocks::{Block, BlockBuildContext, BlockDefinition, BlockKind, BlockPlugin};
use rupal_page::help::{Help, HelpArgs};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

/// The routes for which a `hook_help()` implementation of a module without
/// a Rupal implementation returns text on the reference site (the `case`
/// labels and `$route_name ==` tests of the `#[Hook('help')]` methods of
/// config, field, filter, help topics, image, path, taxonomy, user and
/// node). The help block answers 501 on them. `layout_builder.navigation.*`
/// (navigation) is a prefix.
pub const UNPORTED_HELP_ROUTES: &[&str] = &["help.help_topic"];

/// The request's hook registry.
fn snapshot() -> Result<Arc<rupal_kernel::RegistrySnapshot>, PageError> {
    rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot))
        .ok_or_else(|| PageError::Setup("hook_help() outside a request".into()))
}

/// `invokeAllWith('help', ...)` for `$route_name`: the non-empty texts of
/// the enabled modules' implementations, in module order.
///
/// # Errors
///
/// The first error of an implementation.
pub fn invoke_help(ctx: &PageContext, route_name: &str) -> Result<Vec<String>, PageError> {
    let snapshot = snapshot()?;
    let mut args = HelpArgs { route_name, ctx };
    let mut out = Vec::new();
    for result in snapshot.hooks().invoke_all::<Help>(&mut args) {
        if let Some(text) = result?
            && !text.is_empty()
        {
            out.push(text);
        }
    }
    for module in crate_less_modules(ctx, &snapshot) {
        for imp in rupal_hook::implementations_of::<Help>(module) {
            if let Some(text) = Help::call(imp.callback, &mut args)?
                && !text.is_empty()
            {
                out.push(text);
            }
        }
    }
    Ok(out)
}

/// The enabled modules without a Rupal crate, in the site's module order:
/// `Kernel::boot_available` leaves them out of the snapshot, so their
/// `hook_help()` implementations (registered in another crate with
/// `module = "..."`) are called by name.
fn crate_less_modules<'a>(
    ctx: &'a PageContext,
    snapshot: &'a rupal_kernel::RegistrySnapshot,
) -> impl Iterator<Item = &'a str> + 'a {
    ctx.modules
        .iter()
        .map(String::as_str)
        .filter(|m| !snapshot.module_exists(m))
}

/// `invoke($module, 'help', [$route_name, $route_match])`: the text of one
/// module (`None`: the module has no Rupal implementation).
///
/// # Errors
///
/// The error of the implementation.
pub fn invoke_module_help(
    ctx: &PageContext,
    module: &str,
    route_name: &str,
) -> Result<Option<Option<String>>, PageError> {
    let snapshot = snapshot()?;
    let mut args = HelpArgs { route_name, ctx };
    let mut found = None;
    let mut error = None;
    snapshot
        .hooks()
        .invoke_all_with::<Help>(&mut args, |m, result| {
            if m.as_str() != module || error.is_some() {
                return;
            }
            match result {
                Ok(text) => found = Some(text),
                Err(e) => error = Some(e),
            }
        });
    if found.is_none() && error.is_none() && crate_less_modules(ctx, &snapshot).any(|m| m == module)
    {
        for imp in rupal_hook::implementations_of::<Help>(module) {
            found = Some(Help::call(imp.callback, &mut args)?);
        }
    }
    match error {
        Some(e) => Err(e),
        None => Ok(found),
    }
}

/// `HelpBlock`.
#[plugin(Block, id = "help_block", definition = BlockDefinition {
    admin_label: Cow::Borrowed("Help"),
    provider: Cow::Borrowed("help"),
    kind: BlockKind::Normal,
})]
#[derive(Debug)]
pub struct HelpBlock;

impl CreatePlugin<Block> for HelpBlock {
    fn create(_args: CreateArgs<'_, Block>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl BlockPlugin for HelpBlock {
    fn create_placeholder(&self) -> bool {
        true
    }

    fn build(&self, ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        // Do not show on a 403 or 404 page.
        if ctx.page.request.status >= 400 {
            return Ok(Element::new());
        }
        let route = ctx.page.request.route.as_str();
        // The help module's own text of a Rupal help topic page is ported.
        let rupal_topic =
            route == "help.help_topic" && rupal_template::is_rupal_theme(&ctx.page.theme);
        if UNPORTED_HELP_ROUTES.contains(&route) && !rupal_topic {
            return Err(PageError::NotImplemented(format!(
                "block help_block on route {route}: hook_help() of a module without a Rupal port"
            )));
        }
        let mut build = PhpArray::new();
        for text in invoke_help(ctx.page, route)? {
            let mut item = PhpArray::new();
            item.insert("#markup", Value::str(&text));
            build.push(Value::Array(item));
        }
        Ok(Element::from_php(&build)?)
    }

    fn cache_contexts(&self) -> Vec<String> {
        vec!["route".into()]
    }
}
