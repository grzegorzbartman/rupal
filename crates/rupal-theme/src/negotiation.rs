//! Theme negotiation (`ThemeNegotiator`): the admin theme for admin routes
//! (`AdminNegotiator`, priority 0), else the default theme
//! (`DefaultNegotiator`). Other negotiators (`AjaxBasePageNegotiator`,
//! per-route `_theme`, user-chosen themes) are added by their modules.

use rupal_routing::Route;

/// A theme negotiator: returns a theme name or `None` to pass.
pub trait ThemeNegotiator: Send + Sync + std::fmt::Debug {
    /// `applies()` + `determineActiveTheme()`.
    fn determine(&self, route: Option<&Route>) -> Option<String>;
}

/// `system.theme` config values that negotiation reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeConfig {
    /// `system.theme:default`.
    pub default: String,
    /// `system.theme:admin` (empty: no admin theme).
    pub admin: String,
}

/// `AdminNegotiator`: the admin theme on `_admin_route` routes when the user
/// may `view the administration theme`.
#[derive(Debug, Clone)]
pub struct AdminNegotiator {
    /// The theme config.
    pub config: ThemeConfig,
    /// Whether the current user has `view the administration theme`.
    pub may_view_admin_theme: bool,
}

impl ThemeNegotiator for AdminNegotiator {
    fn determine(&self, route: Option<&Route>) -> Option<String> {
        let admin_route = route.is_some_and(Route::is_admin_route);
        (self.may_view_admin_theme && admin_route && !self.config.admin.is_empty())
            .then(|| self.config.admin.clone())
    }
}

/// `ThemeNegotiator::determineActiveTheme()`: the first negotiator that
/// returns a theme wins; else the default theme.
pub fn negotiate_theme(
    negotiators: &[&dyn ThemeNegotiator],
    route: Option<&Route>,
    config: &ThemeConfig,
) -> String {
    negotiators
        .iter()
        .find_map(|n| n.determine(route))
        .unwrap_or_else(|| config.default.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rupal_php_compat::{PhpArray, Value};
    use rupal_routing::RouteDefinition;

    fn route(path: &str, admin: bool) -> Route {
        let mut options = PhpArray::new();
        if admin {
            options.insert("_admin_route", Value::Bool(true));
        }
        Route::new(RouteDefinition {
            path: path.into(),
            options,
            ..RouteDefinition::default()
        })
        .unwrap_or_else(|_| unreachable!("valid route"))
    }

    #[test]
    fn admin_route_gets_admin_theme() {
        let config = ThemeConfig {
            default: "olivero".into(),
            admin: "default_admin".into(),
        };
        let admin = AdminNegotiator {
            config: config.clone(),
            may_view_admin_theme: true,
        };
        let n: [&dyn ThemeNegotiator; 1] = [&admin];
        assert_eq!(
            negotiate_theme(&n, Some(&route("/admin/content", true)), &config),
            "default_admin"
        );
        assert_eq!(
            negotiate_theme(&n, Some(&route("/node/1", false)), &config),
            "olivero"
        );
        let anonymous = AdminNegotiator {
            config: config.clone(),
            may_view_admin_theme: false,
        };
        let n: [&dyn ThemeNegotiator; 1] = [&anonymous];
        assert_eq!(
            negotiate_theme(&n, Some(&route("/admin/content", true)), &config),
            "olivero"
        );
        assert_eq!(negotiate_theme(&n, None, &config), "olivero");
    }
}
