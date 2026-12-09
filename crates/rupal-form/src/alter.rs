//! `hook_form_alter()`, `hook_form_BASE_FORM_ID_alter()` and
//! `hook_form_FORM_ID_alter()` as typed hooks.
//!
//! - [`FormAlter`] is `hook_form_alter()` (all forms).
//! - A form-specific alter is its own hook type, declared by the crate that
//!   owns the form with [`declare_form_alter!`](crate::declare_form_alter)
//!   (`form_node_form_alter`). Its name is the PHP hook name.
//! - Themes have no hook registry: a theme alter is a function registered
//!   for a theme and a hook name with
//!   [`theme_form_alter!`](crate::theme_form_alter).
//!
//! [`invoke_form_alters`] is `FormBuilder::prepareForm()`'s
//! `moduleHandler->alter($hooks, ...)` then `themeManager->alter($hooks, ...)`:
//! module implementations of the three hooks are grouped by module in module
//! list order (`ModuleHandler::getCombinedListeners()`; inside one module:
//! `form`, base form, form ID), then the theme chain's implementations
//! (`ThemeManager::alterForTheme()`: per theme `form`, base form, form ID).

use std::any::Any;
use std::fmt;

use rupal_hook::{Hook, HookRegistry, ModuleName};
use rupal_php_compat::PhpArray;

use crate::builder::{FormContext, FormInterface};
use crate::state::FormState;

/// What a form alter implementation gets (`&$form, $form_state, $form_id`).
pub struct FormAlterArgs<'a> {
    /// `$form`.
    pub form: &'a mut PhpArray,
    /// `$form_state`.
    pub state: &'a mut FormState,
    /// `$form_id`.
    pub form_id: &'a str,
    /// `$form_state->getFormObject()`.
    pub form_object: &'a dyn FormInterface,
    /// The form services of the request (request, user, active theme).
    pub ctx: &'a FormContext,
}

impl<'a> FormAlterArgs<'a> {
    /// `$form_state->getFormObject()` as its concrete type (`instanceof`);
    /// `None` for another class or a form that does not expose itself
    /// ([`FormInterface::as_any`]). The reference does not borrow `self`,
    /// so the implementation can change `form` while it reads the object.
    #[must_use]
    pub fn form_object<T: Any>(&self) -> Option<&'a T> {
        self.form_object.as_any()?.downcast_ref::<T>()
    }

    /// `$form_state->getBuildInfo()['base_form_id']`.
    #[must_use]
    pub fn base_form_id(&self) -> Option<String> {
        self.form_object.base_form_id()
    }
}

impl fmt::Debug for FormAlterArgs<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FormAlterArgs")
            .field("form_id", &self.form_id)
            .finish_non_exhaustive()
    }
}

rupal_hook::declare_hook! {
    /// `hook_form_alter()`.
    pub struct FormAlter: "form_alter" {
        context<'a> = FormAlterArgs<'a>;
        output = ();
    }
}

/// The function type of every form alter implementation.
pub type FormAlterCallback = for<'a, 'b> fn(&'b mut FormAlterArgs<'a>);

/// One module implementation of a form alter hook.
#[derive(Debug, Clone, Copy)]
pub struct FormAlterListener {
    /// The module.
    pub module: ModuleName,
    /// `module_path::function`.
    pub identifier: &'static str,
    /// The function.
    pub callback: FormAlterCallback,
}

/// The ordered implementations of one form alter hook type.
pub fn listeners<H: Hook<Callback = FormAlterCallback>>(
    hooks: &HookRegistry,
) -> Vec<FormAlterListener> {
    hooks
        .implementations::<H>()
        .map(|imp| FormAlterListener {
            module: imp.module,
            identifier: imp.identifier,
            callback: imp.callback,
        })
        .collect()
}

/// A form-specific alter hook type, found by its PHP name
/// ([`declare_form_alter!`](crate::declare_form_alter) submits it).
#[derive(Debug)]
pub struct FormIdAlterHook {
    /// The hook name (`form_node_form_alter`).
    pub name: &'static str,
    /// Its ordered implementations.
    pub listeners: fn(&HookRegistry) -> Vec<FormAlterListener>,
}

inventory::collect!(FormIdAlterHook);

/// A theme's form alter (`hook_form_alter()` and the form-specific alters
/// of a theme; [`theme_form_alter!`](crate::theme_form_alter) submits it).
#[derive(Debug)]
pub struct ThemeFormAlter {
    /// The theme machine name.
    pub theme: &'static str,
    /// The hook name (`form_alter`, `form_node_form_alter`).
    pub hook: &'static str,
    /// `module_path::function` (order inside one theme and hook).
    pub identifier: &'static str,
    /// The function.
    pub callback: FormAlterCallback,
}

inventory::collect!(ThemeFormAlter);

/// Declares a `hook_form_FORM_ID_alter()` or `hook_form_BASE_FORM_ID_alter()`
/// hook type. Implement it with `#[hook(Type)]` like any hook.
///
/// ```ignore
/// rupal_form::declare_form_alter! {
///     /// `hook_form_node_form_alter()` (base form ID `node_form`).
///     pub struct FormNodeFormAlter: "form_node_form_alter";
/// }
/// ```
#[macro_export]
macro_rules! declare_form_alter {
    ($(#[$meta:meta])* $vis:vis struct $ty:ident : $name:literal;) => {
        $crate::__rupal_hook::declare_hook! {
            $(#[$meta])*
            $vis struct $ty: $name {
                context<'a> = $crate::alter::FormAlterArgs<'a>;
                output = ();
            }
        }
        $crate::__inventory::submit! {
            $crate::alter::FormIdAlterHook {
                name: $name,
                listeners: $crate::alter::listeners::<$ty>,
            }
        }
    };
}

/// Registers a theme's form alter: `theme_form_alter!("default_admin",
/// "form_node_form_alter", path::to::function);`.
#[macro_export]
macro_rules! theme_form_alter {
    ($theme:literal, $hook:literal, $f:path) => {
        $crate::__inventory::submit! {
            $crate::alter::ThemeFormAlter {
                theme: $theme,
                hook: $hook,
                identifier: concat!(module_path!(), "::", stringify!($f)),
                callback: $f,
            }
        }
    };
}

/// Calls the form alters of `hooks` (`form`, `form_<base>`, `form_<id>`):
/// modules (when the context has the request's hook registry), then the
/// theme chain of the context.
pub fn invoke_form_alters(hooks: &[String], args: &mut FormAlterArgs<'_>) {
    let ctx = args.ctx;
    if let Some(snapshot) = &ctx.hooks {
        let registry = snapshot.hooks();
        let mut lists: Vec<Vec<FormAlterListener>> = Vec::new();
        for (i, hook) in hooks.iter().enumerate() {
            let name = format!("{hook}_alter");
            let list: Vec<FormAlterListener> = if i == 0 && name == FormAlter::NAME {
                listeners::<FormAlter>(registry)
            } else {
                inventory::iter::<FormIdAlterHook>
                    .into_iter()
                    .filter(|h| h.name == name)
                    .flat_map(|h| (h.listeners)(registry))
                    .collect()
            };
            if !list.is_empty() {
                lists.push(list);
            }
        }
        let combined: Vec<FormAlterListener> = if lists.len() <= 1 {
            lists.into_iter().flatten().collect()
        } else {
            // getCombinedListeners(): grouped by module in module list
            // order, each listener once.
            let mut out: Vec<FormAlterListener> = Vec::new();
            for module in snapshot.module_list() {
                for list in &lists {
                    for l in list.iter().filter(|l| l.module == *module) {
                        if !out.iter().any(|o| o.identifier == l.identifier) {
                            out.push(*l);
                        }
                    }
                }
            }
            out
        };
        for l in combined {
            (l.callback)(args);
        }
    }
    for theme in &ctx.theme_chain {
        for hook in hooks {
            let name = format!("{hook}_alter");
            let mut alters: Vec<&ThemeFormAlter> = inventory::iter::<ThemeFormAlter>
                .into_iter()
                .filter(|a| a.theme == theme.as_str() && a.hook == name)
                .collect();
            alters.sort_by_key(|a| a.identifier);
            for a in alters {
                (a.callback)(args);
            }
        }
    }
}
