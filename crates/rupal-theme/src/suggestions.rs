//! Theme hook suggestions: `ThemeManager::buildThemeHookSuggestions()`.
//!
//! Order (same as PHP): the `hook_theme_suggestions_HOOK()` results of the
//! modules (module order), then the hook itself when it has a base hook, then
//! the module alters `hook_theme_suggestions_alter()` and
//! `hook_theme_suggestions_HOOK_alter()` (per module, both hooks), then the
//! same alters of the active theme. The theme manager tries the suggestions
//! from the last to the first and takes the first one in the registry.

use std::collections::HashMap;
use std::sync::Arc;

use rupal_php_compat::{PhpArray, Value};

use crate::php::{arr, empty, to_string};

/// `hook_theme_suggestions_HOOK(array $variables): array`.
pub type SuggestionsFn = Arc<dyn Fn(&PhpArray) -> Vec<String> + Send + Sync>;
/// `hook_theme_suggestions_HOOK_alter(array &$suggestions, array $variables, $hook)`.
pub type SuggestionsAlterFn = Arc<dyn Fn(&mut Vec<String>, &PhpArray, &str) + Send + Sync>;

/// The suggestion hooks of the enabled modules and of the themes.
#[derive(Clone, Default)]
pub struct SuggestionsRegistry {
    /// base hook => (module, fn), in module order.
    hooks: HashMap<String, Vec<(String, SuggestionsFn)>>,
    /// `theme_suggestions` or `theme_suggestions_HOOK` => (extension, fn).
    module_alters: HashMap<String, Vec<(String, SuggestionsAlterFn)>>,
    /// The same for themes (theme name => alters).
    theme_alters: HashMap<String, Vec<(String, SuggestionsAlterFn)>>,
}

impl std::fmt::Debug for SuggestionsRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SuggestionsRegistry")
            .field("hooks", &self.hooks.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl SuggestionsRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `hook_theme_suggestions_HOOK()` of a module.
    pub fn hook(
        &mut self,
        base_hook: &str,
        module: &str,
        f: impl Fn(&PhpArray) -> Vec<String> + Send + Sync + 'static,
    ) -> &mut Self {
        self.hooks
            .entry(base_hook.to_owned())
            .or_default()
            .push((module.to_owned(), Arc::new(f)));
        self
    }

    /// Adds a module alter for `theme_suggestions` (all hooks) or
    /// `theme_suggestions_HOOK`.
    pub fn module_alter(
        &mut self,
        alter_hook: &str,
        module: &str,
        f: impl Fn(&mut Vec<String>, &PhpArray, &str) + Send + Sync + 'static,
    ) -> &mut Self {
        self.module_alters
            .entry(alter_hook.to_owned())
            .or_default()
            .push((module.to_owned(), Arc::new(f)));
        self
    }

    /// Adds a theme alter.
    pub fn theme_alter(
        &mut self,
        alter_hook: &str,
        theme: &str,
        f: impl Fn(&mut Vec<String>, &PhpArray, &str) + Send + Sync + 'static,
    ) -> &mut Self {
        self.theme_alters
            .entry(alter_hook.to_owned())
            .or_default()
            .push((theme.to_owned(), Arc::new(f)));
        self
    }

    /// `buildThemeHookSuggestions($hook, $info_base_hook, $variables)`.
    /// `module_order` is the module list (alter order), `theme` the active
    /// theme name.
    pub fn build(
        &self,
        hook: &str,
        info_base_hook: Option<&str>,
        variables: &PhpArray,
        module_order: &[String],
        theme: &str,
    ) -> Vec<String> {
        let base = info_base_hook.unwrap_or(hook);
        let mut suggestions: Vec<String> = Vec::new();
        if let Some(list) = self.hooks.get(base) {
            let mut sorted: Vec<&(String, SuggestionsFn)> = list.iter().collect();
            sorted.sort_by_key(|(m, _)| {
                module_order
                    .iter()
                    .position(|x| x == m)
                    .unwrap_or(usize::MAX)
            });
            for (_, f) in sorted {
                suggestions.extend(f(variables));
            }
        }
        if info_base_hook.is_some() {
            suggestions.push(hook.to_owned());
        }
        let alter_hooks = [
            "theme_suggestions".to_owned(),
            format!("theme_suggestions_{base}"),
        ];
        // ModuleHandler::alter() with two hooks: per module, the
        // implementations of both hooks in module order.
        let mut module_impls: Vec<(usize, usize, &SuggestionsAlterFn)> = Vec::new();
        for (i, h) in alter_hooks.iter().enumerate() {
            for (m, f) in self.module_alters.get(h).into_iter().flatten() {
                let pos = module_order
                    .iter()
                    .position(|x| x == m)
                    .unwrap_or(usize::MAX);
                module_impls.push((pos, i, f));
            }
        }
        module_impls.sort_by_key(|(pos, i, _)| (*pos, *i));
        for (_, _, f) in module_impls {
            f(&mut suggestions, variables, base);
        }
        for h in &alter_hooks {
            for (t, f) in self.theme_alters.get(h).into_iter().flatten() {
                if t == theme {
                    f(&mut suggestions, variables, base);
                }
            }
        }
        suggestions
    }

    /// The suggestion hooks of the core modules and themes of the reference
    /// site (system, block, default_admin).
    pub fn with_core() -> Self {
        let mut r = Self::new();
        r.hook("region", "system", |v| {
            let region = arr(v, "elements").and_then(|e| e.get("#region")).cloned();
            match region {
                Some(x) if !empty(Some(&x)) => vec![format!("region__{}", to_string(&x))],
                _ => Vec::new(),
            }
        });
        r.hook("field", "system", |v| {
            let el = arr(v, "element").cloned().unwrap_or_default();
            let g = |k: &str| el.get(k).map(to_string).unwrap_or_default();
            let (t, n, e, b) = (
                g("#field_type"),
                g("#field_name"),
                g("#entity_type"),
                g("#bundle"),
            );
            vec![
                format!("field__{t}"),
                format!("field__{n}"),
                format!("field__{e}__{b}"),
                format!("field__{e}__{n}"),
                format!("field__{e}__{n}__{b}"),
            ]
        });
        r.hook("block", "block", |v| {
            let el = arr(v, "elements").cloned().unwrap_or_default();
            let mut s = Vec::new();
            let provider = arr(&el, "#configuration")
                .and_then(|c| c.get("provider"))
                .map(to_string)
                .unwrap_or_default();
            s.push(format!("block__{provider}"));
            let plugin = el.get("#plugin_id").map(to_string).unwrap_or_default();
            let mut suggestion = "block".to_owned();
            for part in plugin.split(':') {
                if part.is_empty() || part == "0" {
                    break;
                }
                suggestion.push_str("__");
                suggestion.push_str(&part.replace('-', "_"));
                s.push(suggestion.clone());
            }
            if !empty(el.get("#id")) {
                s.push(format!(
                    "block__{}",
                    el.get("#id").map(to_string).unwrap_or_default()
                ));
            }
            s
        });
        r.theme_alter("theme_suggestions_details", "default_admin", |s, v, _| {
            if arr(v, "element").is_some_and(|e| !empty(e.get("#vertical_tab_item"))) {
                s.push("details__vertical_tabs".to_owned());
            }
        });
        r.theme_alter(
            "theme_suggestions_form_element",
            "default_admin",
            |s, v, _| {
                if let Some(t) = arr(v, "element").and_then(|e| e.get("#type"))
                    && !empty(Some(t))
                {
                    s.push(format!("form_element__{}", to_string(t)));
                }
            },
        );
        r.theme_alter("theme_suggestions_table", "default_admin", |s, v, _| {
            let has = match arr(v, "attributes").and_then(|a| a.get("class")) {
                Some(Value::Array(c)) => c
                    .iter()
                    .any(|(_, x)| to_string(x) == "field-multiple-table"),
                _ => false,
            };
            if has {
                s.push("table__simple".to_owned());
            }
        });
        r
    }
}
