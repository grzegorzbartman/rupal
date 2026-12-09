//! Routes of views (`ViewsRouteSubscriber`): `PathPluginBase::
//! collectRoutes()` adds `view.<id>.<display>` for each enabled page and
//! feed display; `alterRoutes()` lets a view take over an existing route with
//! the same path (`system.admin_content`, `entity.user.collection`, ...).

use rupal_php_compat::{PhpArray, Value};
use rupal_routing::{Route, RouteCollection, RouteDefinition, RouteName};

use crate::config::{DisplayConfig, ViewConfig};

/// A path display of an enabled view.
#[derive(Debug, Clone)]
pub struct ViewRoute {
    /// The route name (`view.<id>.<display>` or the display's `route_name`).
    pub name: String,
    /// `getPath()`: the path without a default tab's last part, no `/`.
    pub view_path: String,
    /// The route of `getRoute()`.
    pub route: Route,
}

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

/// `isDefaultTabPath()`.
fn is_default_tab_path(display: &DisplayConfig<'_>) -> bool {
    let menu = display.option_array("menu");
    let tab = display.option_array("tab_options");
    text(menu.get("type")) == "default tab" && {
        let t = text(tab.get("type"));
        !t.is_empty() && t != "none"
    }
}

/// `PathPluginBase::getRoute()` (+ `Page::getRoute()`).
fn get_route(view: &ViewConfig, display: &DisplayConfig<'_>, plugin: &str) -> Option<Route> {
    let show_admin_links = display
        .option("show_admin_links")
        .is_none_or(rupal_typed_data::php::to_bool);
    let mut defaults = PhpArray::new();
    defaults.insert(
        "_controller",
        Value::str("Drupal\\views\\Routing\\ViewPageController::handle"),
    );
    defaults.insert(
        "_title_callback",
        Value::str("Drupal\\views\\Routing\\ViewPageController::getTitle"),
    );
    defaults.insert("view_id", Value::str(&view.id));
    defaults.insert("display_id", Value::str(&display.id));
    defaults.insert(
        "_view_display_show_admin_links",
        Value::Bool(show_admin_links),
    );

    let path = text(display.option("path"));
    let total_arguments = display.option_array("arguments").len();
    let mut counter = 0;
    let mut argument_map = PhpArray::new();
    let mut bits: Vec<String> = path.split('/').map(str::to_owned).collect();
    for bit in &mut bits {
        if bit == "%" {
            let id = format!("arg_{counter}");
            counter += 1;
            *bit = format!("{{{id}}}");
            argument_map.insert(id.as_str(), Value::str(&id));
        } else if let Some(name) = bit.strip_prefix('%') {
            let id = format!("arg_{counter}");
            counter += 1;
            argument_map.insert(id.as_str(), Value::str(name));
            *bit = format!("{{{name}}}");
        }
    }
    while total_arguments > counter {
        let id = format!("arg_{counter}");
        counter += 1;
        defaults.insert(id.as_str(), Value::Null);
        argument_map.insert(id.as_str(), Value::str(&id));
        bits.push(format!("{{{id}}}"));
    }
    if is_default_tab_path(display) {
        let last = bits.pop();
        if bits.is_empty()
            && let Some(l) = last
        {
            bits.push(l);
        }
    }
    let mut requirements = Vec::new();
    let access = display.option_array("access");
    match text(access.get("type")).as_str() {
        "perm" => {
            let options = match access.get("options") {
                Some(Value::Array(o)) => o.clone(),
                _ => PhpArray::new(),
            };
            requirements.push(("_permission".to_owned(), text(options.get("perm"))));
        }
        "none" | "" => requirements.push(("_access".to_owned(), "TRUE".to_owned())),
        // Role::alterRouteDefinition(): `_role` with the roles joined by
        // `+` (any of them).
        "role" => {
            if let Some(Value::Array(o)) = access.get("options")
                && let Some(Value::Array(roles)) = o.get("role")
                && !roles.is_empty()
            {
                let roles: Vec<String> = roles.iter().map(|(_, v)| text(Some(v))).collect();
                requirements.push(("_role".to_owned(), roles.join("+")));
            }
        }
        _ => return None,
    }
    let class = match plugin {
        "page" => {
            requirements.push(("_format".to_owned(), "html".to_owned()));
            "Drupal\\views\\Plugin\\views\\display\\Page"
        }
        "feed" => "Drupal\\views\\Plugin\\views\\display\\Feed",
        "rest_export" => "Drupal\\rest\\Plugin\\views\\display\\RestExport",
        _ => return None,
    };
    // RestExport::collectRoutes(): the style's formats (all formats of the
    // serializer without any) as the `_format` requirement.
    if plugin == "rest_export" {
        requirements.push(("_format".to_owned(), rest_formats(display).join("|")));
    }
    let mut options = PhpArray::new();
    options.insert("_view_argument_map", Value::Array(argument_map));
    options.insert("_view_display_plugin_id", Value::str(plugin));
    options.insert("_view_display_plugin_class", Value::str(class));
    options.insert(
        "_view_display_show_admin_links",
        Value::Bool(show_admin_links),
    );
    options.insert(
        "returns_response",
        Value::Bool(matches!(plugin, "feed" | "rest_export")),
    );
    options.insert("utf8", Value::Bool(true));
    // RestExport::collectRoutes(): `_auth` when the display sets one.
    if plugin == "rest_export"
        && let Some(Value::Array(auth)) = display.option("auth")
        && !auth.is_empty()
    {
        options.insert("_auth", Value::Array(auth.clone()));
    }
    if plugin == "page"
        && display
            .option("use_admin_theme")
            .is_some_and(rupal_typed_data::php::to_bool)
    {
        options.insert("_admin_route", Value::Bool(true));
    }
    let mut route = Route::new(RouteDefinition {
        path: format!("/{}", bits.join("/")),
        defaults,
        requirements,
        options,
        ..RouteDefinition::default()
    })
    .ok()?;
    // RestExport::collectRoutes(): REST exports respond to GET only.
    if plugin == "rest_export" {
        route.set_methods(vec!["GET".into()]);
    }
    Some(route)
}

/// `Serializer::getFormats()` of a `rest_export` display (the values of
/// the style's `formats` option), or every format of
/// `serializer.format_providers` when it has none
/// (`RestExport::getFormatOptions()`).
#[must_use]
pub fn rest_formats(display: &DisplayConfig<'_>) -> Vec<String> {
    let style = display.option_array("style");
    let formats: Vec<String> = match style.get("options") {
        Some(Value::Array(o)) => match o.get("formats") {
            Some(Value::Array(f)) => f.iter().map(|(_, v)| text(Some(v))).collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    if formats.is_empty() {
        rupal_module_rest::views::FORMATS
            .iter()
            .map(|f| (*f).to_owned())
            .collect()
    } else {
        formats
    }
}

/// The path displays of an enabled view (`page`, `feed`, `rest_export`)
/// with their routes.
#[must_use]
pub fn view_routes(view: &ViewConfig) -> Vec<ViewRoute> {
    if !view.status {
        return Vec::new();
    }
    let mut out = Vec::new();
    for id in view.display_ids() {
        let Some(display) = view.display(id) else {
            continue;
        };
        let plugin = display.plugin();
        if !matches!(plugin.as_str(), "page" | "feed" | "rest_export") || !display.is_enabled() {
            continue;
        }
        let Some(route) = get_route(view, &display, &plugin) else {
            continue;
        };
        let mut bits: Vec<&str> = Vec::new();
        let path = text(display.option("path"));
        bits.extend(path.split('/'));
        if is_default_tab_path(&display) {
            bits.pop();
        }
        let name = match text(display.option("route_name")) {
            n if n.is_empty() => format!("view.{}.{id}", view.id),
            n => n,
        };
        out.push(ViewRoute {
            name,
            view_path: bits.join("/"),
            route,
        });
    }
    out
}

/// `ViewsRouteSubscriber::onDynamicRouteEvent()` + `onAlterRoutes()`: adds the
/// view routes, then lets each one take over the existing routes of the same
/// path (HTML format, GET), keeping their path variables, their options and
/// their `_title_callback`.
pub fn add_and_alter(views: &[ViewConfig], collection: &mut RouteCollection) {
    let routes: Vec<ViewRoute> = views.iter().flat_map(view_routes).collect();
    // alterRoutes() runs on the collection before the view routes are added
    // (ALTER of the other providers' routes).
    for vr in &routes {
        let path = format!("/{}", vr.view_path);
        let targets: Vec<String> = collection
            .iter()
            .filter(|(_, r)| {
                !r.has_default("view_id")
                    && rupal_routing::pattern_outline(&rupal_routing::path_without_defaults(r))
                        == path
                    && r.requirement("_format")
                        .is_none_or(|f| format_applies(&vr.route, f))
                    && (r.methods().is_empty() || r.methods().iter().any(|m| m == "GET"))
            })
            .map(|(n, _)| n.as_str().to_owned())
            .collect();
        for name in targets {
            let Some(original) = collection.remove(&name) else {
                continue;
            };
            let variables = path_variables(original.path());
            let mut route_path = vr.route.path().to_owned();
            let mut argument_map = PhpArray::new();
            for (position, parameter) in variables.iter().enumerate() {
                route_path =
                    route_path.replace(&format!("{{arg_{position}}}"), &format!("{{{parameter}}}"));
                argument_map.insert(format!("arg_{position}").as_str(), Value::str(parameter));
            }
            let mut options = vr.route.options().clone();
            for (k, v) in original.options().iter() {
                if !options.contains_key(k.clone()) {
                    options.insert(k.clone(), v.clone());
                }
            }
            options.insert("_view_argument_map", Value::Array(argument_map));
            let mut defaults = vr.route.defaults().clone();
            if let Some(tc) = original.default("_title_callback") {
                defaults.insert("_title_callback", tc.clone());
            }
            let Ok(route) = Route::new(RouteDefinition {
                path: route_path,
                defaults,
                requirements: vr.route.requirements().to_vec(),
                options,
                ..RouteDefinition::default()
            }) else {
                continue;
            };
            collection.add(RouteName::new(name), route);
        }
    }
    for vr in routes {
        let mut route = vr.route;
        // RouteMethodSubscriber runs after the dynamic routes.
        if route.methods().is_empty() {
            route.set_methods(vec!["GET".into(), "POST".into()]);
        }
        collection.add(RouteName::new(vr.name), route);
    }
}

inventory::submit! {
    rupal_page::hooks::RouteConfigPrefix("views.view.")
}

/// `PathPluginBase::getRouteAffectingOptions()`.
const ROUTE_AFFECTING_OPTIONS: [&str; 5] = ["path", "route_name", "arguments", "access", "enabled"];

/// The status and the path displays (`PathPluginBase`: `page`, `feed`,
/// `rest_export`) of a stored view with their route-affecting options.
type PathDisplays = (bool, Vec<(String, Vec<Option<Value>>)>);

fn path_displays(data: Option<&Value>) -> Option<PathDisplays> {
    let Some(Value::Array(a)) = data else {
        return None;
    };
    let view = ViewConfig::from_php(a).ok()?;
    let displays = view
        .display_ids()
        .filter_map(|id| {
            let display = view.display(id)?;
            matches!(display.plugin().as_str(), "page" | "feed" | "rest_export").then(|| {
                let mut options: Vec<Option<Value>> = ROUTE_AFFECTING_OPTIONS
                    .iter()
                    .map(|o| display.option(o).cloned())
                    .collect();
                // Serializer::postSaveView(): changed formats are on the
                // route.
                if display.plugin() == "rest_export" {
                    options.push(Some(Value::str(&rest_formats(&display).join("|"))));
                }
                (id.to_owned(), options)
            })
        })
        .collect();
    Some((view.status, displays))
}

/// `View::postSave()` with `PathPluginBase::postSaveView()`, and
/// `View::preDelete()` with `PathPluginBase::remove()`: the router needs a
/// rebuild for a new path display (a new view included), a changed view
/// status, a changed route-affecting option, or a removed path display.
fn view_needs_router_rebuild(_: &str, old: Option<&Value>, new: Option<&Value>) -> bool {
    match (path_displays(old), path_displays(new)) {
        (None, None) => false,
        (Some((_, displays)), None) | (None, Some((_, displays))) => !displays.is_empty(),
        (Some((old_status, old)), Some((new_status, new))) => {
            new.iter().any(|(id, options)| {
                old.iter()
                    .find(|(o, _)| o == id)
                    .is_none_or(|(_, o)| old_status != new_status || o != options)
            }) || old.iter().any(|(id, _)| !new.iter().any(|(n, _)| n == id))
        }
    }
}

inventory::submit! {
    rupal_page::hooks::RouterRebuildConfig {
        module: "views",
        prefixes: &["views.view."],
        needs: view_needs_router_rebuild,
    }
}

#[cfg(test)]
mod router_rebuild_tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn view(status: bool, label: &str, page: Option<&str>) -> Value {
        let page = page.map_or_else(String::new, |path| {
            format!(
                "  page_1:\n    id: page_1\n    display_plugin: page\n    display_options:\n      path: {path}\n"
            )
        });
        rupal_yaml::decode(
            format!(
                "id: v\nlabel: '{label}'\nstatus: {status}\nbase_table: node_field_data\ndisplay:\n  default:\n    id: default\n    display_plugin: default\n    display_options:\n      access:\n        type: perm\n  block_1:\n    id: block_1\n    display_plugin: block\n    display_options: {{}}\n{page}"
            )
            .as_bytes(),
        )
        .unwrap()
    }

    /// `RestExport::collectRoutes()` as PHP's router stores
    /// `view.vr_json.rest_export_1` and `view.vr_both.rest_export_1` of the
    /// REST export scratch site (`parity/views-plugins/rest_export/`).
    #[test]
    fn rest_export_routes_equal_php() {
        let yaml = "id: vr\nstatus: true\nbase_table: node_field_data\ndisplay:\n  default:\n    id: default\n    display_plugin: default\n    display_options:\n      access:\n        type: perm\n        options:\n          perm: 'access content'\n  rest_export_1:\n    id: rest_export_1\n    display_plugin: rest_export\n    display_options:\n      path: vr-json\n      auth:\n        - cookie\n      style:\n        type: serializer\n        options:\n          formats:\n            json: json\n  rest_export_2:\n    id: rest_export_2\n    display_plugin: rest_export\n    display_options:\n      path: vr-both/rest\n      style:\n        type: serializer\n";
        let view = ViewConfig::from_yaml(yaml).unwrap();
        let routes = view_routes(&view);
        let json = &routes[0].route;
        assert_eq!(routes[0].name, "view.vr.rest_export_1");
        assert_eq!(json.path(), "/vr-json");
        assert_eq!(
            json.requirements(),
            [
                ("_permission".to_owned(), "access content".to_owned()),
                ("_format".to_owned(), "json".to_owned())
            ]
        );
        assert_eq!(json.methods(), ["GET"]);
        assert_eq!(
            json.option("_view_display_plugin_class")
                .and_then(Value::as_str),
            Some("Drupal\\rest\\Plugin\\views\\display\\RestExport")
        );
        assert_eq!(json.option("returns_response"), Some(&Value::Bool(true)));
        assert_eq!(json.auth(), ["cookie"]);
        let both = &routes[1].route;
        assert_eq!(both.requirement("_format"), Some("json|xml"));
        assert!(both.option("_auth").is_none());
    }

    /// `PathPluginBase::postSaveView()` and `remove()`.
    #[test]
    fn only_route_changes_need_a_router_rebuild() {
        let needs = |old: Option<&Value>, new: Option<&Value>| {
            view_needs_router_rebuild("views.view.v", old, new)
        };
        let page = view(true, "V", Some("v"));
        let block = view(true, "V", None);
        assert!(needs(None, Some(&page)), "a new view with a page");
        assert!(
            !needs(None, Some(&block)),
            "a new view without a path display"
        );
        assert!(!needs(Some(&page), Some(&page)), "an unchanged save");
        assert!(
            !needs(Some(&page), Some(&view(true, "W", Some("v")))),
            "a label"
        );
        assert!(
            needs(Some(&page), Some(&view(true, "V", Some("w")))),
            "a path"
        );
        assert!(
            needs(Some(&page), Some(&view(false, "V", Some("v")))),
            "the status"
        );
        assert!(needs(Some(&block), Some(&page)), "a new page display");
        assert!(needs(Some(&page), Some(&block)), "a removed page display");
        assert!(needs(Some(&page), None), "a deleted view with a page");
        assert!(!needs(Some(&block), None), "a deleted view without one");
    }
}

/// `ViewsRouteSubscriber`: the routes of the enabled views.
#[rupal_hook::hook(rupal_page::hooks::RoutesAlter)]
pub fn routes_alter(args: &mut rupal_page::hooks::RoutesAlterArgs<'_>) {
    let views: Vec<ViewConfig> = args
        .config
        .iter()
        .filter(|(n, _)| n.starts_with("views.view."))
        .filter_map(|(_, data)| ViewConfig::from_php(data).ok())
        .collect();
    add_and_alter(&views, args.collection);
    // media_library's RouteSubscriber: the media library UI access check on
    // the widget displays of the `media_library` view (after the views
    // routes exist).
    for name in [
        "view.media_library.widget",
        "view.media_library.widget_table",
    ] {
        if let Some(route) = args.collection.get_mut(name) {
            let _ = route.set_requirement("_custom_access", "media_library.ui_builder:checkAccess");
        }
    }
}

/// The format part of `overrideApplies()`: `PathPluginBase` takes over an
/// HTML route; `RestExport` a route that shares one of its formats.
fn format_applies(view_route: &Route, route_format: &str) -> bool {
    match view_route
        .option("_view_display_plugin_id")
        .and_then(Value::as_str)
    {
        Some("rest_export") => {
            let view_formats: Vec<&str> = view_route
                .requirement("_format")
                .map(|f| f.split('|').collect())
                .unwrap_or_default();
            route_format.split('|').any(|f| view_formats.contains(&f))
        }
        _ => route_format == "html",
    }
}

/// `$route->compile()->getPathVariables()`.
fn path_variables(path: &str) -> Vec<String> {
    path.split('/')
        .filter_map(|b| {
            b.strip_prefix('{')
                .and_then(|b| b.strip_suffix('}'))
                .map(str::to_owned)
        })
        .collect()
}
