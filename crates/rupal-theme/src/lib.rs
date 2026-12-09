//! Rupal theme system (`Drupal\Core\Theme`, Drupal 12.0.0-rc1).
//!
//! - [`Registry`]: `Registry::build()` from `hook_theme()` data of the
//!   modules and the theme chain, template discovery
//!   (`drupal_find_theme_templates()`), preprocess function lists,
//!   suggestion completion and registry alters.
//! - [`hook_theme`]: `hook_theme()` as typed data that each module crate
//!   registers ([`register_extension_theme!`]); [`hook_theme::RegistrySources`]
//!   makes the registry inputs from the registrations.
//! - [`suggestions`]: `hook_theme_suggestions_HOOK()` and the alters.
//! - [`preprocess`]: the ported preprocess callbacks (`initial preprocess`
//!   and `preprocess functions`), registered by name.
//! - [`negotiation`]: default theme or admin theme by `_admin_route`.
//! - [`TwigThemeManager`]: the `ThemeManager` of rupal-render: variables from
//!   the render element, preprocess, suggestions, template by suggestion,
//!   rendering with rupal-twig; render arrays inside variables are rendered
//!   by the renderer when the template prints them. Templates run on
//!   template threads: one per concurrent top-level render, nested templates
//!   re-entrantly on the same thread, with a limit
//!   ([`set_template_thread_limit`], [`template_thread_stats`]).
//!
//! - [`component`]: single-directory components (discovery, `replaces`
//!   negotiation, the `provider:name` templates, `#type component`) and
//!   [`icon`]: icon packs, extractors and `#type icon`.
//!
//! See `docs/guides/theme.md`.

mod bridge;
pub mod client;
pub mod component;
pub mod hook_theme;
pub mod icon;
mod manager;
pub mod negotiation;
mod php;
pub mod preprocess;
pub mod registry;
pub mod suggestions;
pub mod values;

pub use bridge::{
    TemplateBridgeCounts, TemplateThreadStats, reset_template_thread_max, set_inline_templates,
    set_template_thread_limit, template_thread_stats,
};
pub use manager::{ActiveTheme, TwigThemeManager};
pub use negotiation::{AdminNegotiator, ThemeConfig, ThemeNegotiator, negotiate_theme};
pub use preprocess::{PreprocessContext, PreprocessFn, PreprocessRegistry};
#[cfg(feature = "drupal-themes")]
pub use registry::discover_templates;
pub use registry::{
    ExtensionHooks, HookArguments, Registry, RegistryInput, TemplateFile, ThemeExtension,
    ThemeHook, find_theme_templates,
};
pub use suggestions::{SuggestionsAlterFn, SuggestionsFn, SuggestionsRegistry};

#[doc(hidden)]
pub mod __private {
    pub use inventory;
}
