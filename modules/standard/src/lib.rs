//! Rupal port of the Drupal core install profile `standard`: `WelcomeController::welcome()`, the front page `/admin/welcome` of
//! a fresh Standard install.
//!
//! The rest of the profile lives elsewhere: `standard_install()` in
//! `rupal-installer`, the access callback `WelcomeController::access()`
//! (state `standard.show_welcome`) in `rupal-http` (`menu::custom_access`),
//! `hook_theme()` (`standard_welcome_page`) in `rupal-theme`'s recorded
//! registrations.

rupal_hook::module!("standard");

use std::borrow::Cow;

use rupal_page::controller::{Controller, ControllerDefinition, HtmlController, MainContent};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

/// `WelcomeController::welcome()`.
#[plugin(Controller, id = "Drupal\\standard\\Controller\\WelcomeController.welcome", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\standard\\Controller\\WelcomeController::welcome"),
})]
#[derive(Debug)]
pub struct Welcome;

impl CreatePlugin<Controller> for Welcome {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// The render array of `welcome()`.
#[must_use]
pub fn welcome_page() -> PhpArray {
    let mut libraries = PhpArray::new();
    libraries.push(Value::str("standard/welcome_page"));
    let mut attached = PhpArray::new();
    attached.insert("library", Value::Array(libraries));
    let mut a = PhpArray::new();
    a.insert("#theme", Value::str("standard_welcome_page"));
    a.insert("#attached", Value::Array(attached));
    a
}

impl HtmlController for Welcome {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Ok(MainContent {
            element: Element::from_php(&welcome_page())?,
            title: None,
            parameters: Vec::new(),
        })
    }
}

// Config schema and default config of the module.
rupal_config::default_config!("standard", include_str!("../default_config/standard.yml"));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn welcome_page_is_the_theme_hook_with_the_library() {
        let e = Element::from_php(&welcome_page()).unwrap();
        assert_eq!(
            e.get_prop("#theme")
                .and_then(|v| v.as_str().map(str::to_owned)),
            Some("standard_welcome_page".to_owned())
        );
        assert!(e.has_prop("#attached"));
    }
}
