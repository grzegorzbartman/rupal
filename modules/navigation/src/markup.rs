//! Template data of the navigation module. The markup itself comes from
//! PHP's templates and single-directory components: `layouts/navigation.html.twig`,
//! `block--navigation.html.twig`, `navigation-menu.html.twig`,
//! `top-bar-page-actions.html.twig`, default_admin's `navigation/top-bar.html.twig`
//! and `navigation/breadcrumb.html.twig`, `navigation:toolbar-button`,
//! `navigation:title`, `navigation:badge` and the `navigation` icon pack.

use rupal_php_compat::{PhpArray, Value};

/// An icon of the `navigation` pack: `{pack_id, icon_id, settings}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    /// `icon_id`.
    pub id: String,
    /// `settings.class`.
    pub class: String,
    /// `settings.size`.
    pub size: u32,
}

impl Icon {
    /// The `icon` item variable of `navigation-menu.html.twig`
    /// (`NavigationMenuLinkTree::build()`: `pack_id`, `icon_id`, `settings`).
    pub fn to_php(&self) -> Value {
        let mut settings = PhpArray::new();
        settings.insert("class", Value::str(&self.class));
        settings.insert("size", Value::Int(i64::from(self.size)));
        let mut a = PhpArray::new();
        a.insert("pack_id", Value::str("navigation"));
        a.insert("icon_id", Value::str(&self.id));
        a.insert("settings", Value::Array(settings));
        Value::Array(a)
    }

    /// An icon with the toolbar button defaults (`toolbar-button__icon`, 20).
    pub fn button(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            class: "toolbar-button__icon".into(),
            size: 20,
        }
    }
}

/// Twig `|clean_class` (`Html::getClass()`).
pub fn clean_class(s: &str) -> String {
    rupal_component::html::get_class(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_variable_has_the_tree_defaults() {
        let Value::Array(a) = Icon::button("navigation-content").to_php() else {
            panic!("array");
        };
        assert_eq!(a.get("pack_id"), Some(&Value::str("navigation")));
        assert_eq!(a.get("icon_id"), Some(&Value::str("navigation-content")));
    }
}
