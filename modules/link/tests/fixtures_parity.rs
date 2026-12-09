//! Golden fixture tests: `tests/fixtures/link.json` comes from PHP Drupal
//! 12.0.0-rc1 (`tests/fixtures/generate.sh`). Routing, access and entity
//! labels come from a fake [`LinkEnvironment`] built from the routing facts
//! that the same PHP run recorded.

// Test helpers outside #[test] functions are not covered by clippy.toml allow-*-in-tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use rupal_module_link::attribute_xss::sanitize_attributes;
use rupal_module_link::constraints::validate_item;
use rupal_module_link::formatter::{
    LinkFormatterSettings, render_element, settings_summary, view_link, view_link_separate,
};
use rupal_module_link::hooks::help;
use rupal_module_link::item::{FIELD_TYPE, PROPERTIES, SCHEMA_COLUMNS, SCHEMA_INDEXES};
use rupal_module_link::url::{
    LinkUrl, RouteError, RouteParams, UrlError, default_filter_protocols, from_uri, route_params,
};
use rupal_module_link::widget::{
    LinkWidgetSettings, massage_uri, settings_summary as widget_summary, uri_as_displayable_string,
    user_entered_string_as_uri, validate_title_no_link, validate_uri_element,
};
use rupal_module_link::{
    LinkEnvironment, LinkFieldDefinition, LinkFieldSettings, LinkItem, LinkType, UrlTarget,
};
use rupal_php_compat::ArrayKey;
use rupal_php_compat::{PhpArray, Value};
use rupal_twig::TwigEngine;
use serde_json::Value as Json;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn fixture() -> Json {
    serde_json::from_str(&std::fs::read_to_string(fixtures_dir().join("link.json")).unwrap())
        .unwrap()
}

#[derive(Clone, Copy, PartialEq)]
enum User {
    Admin,
    Anonymous,
}

/// A fake router and user from the PHP routing facts.
struct FakeEnv {
    user: User,
    paths: Vec<(String, Option<(String, RouteParams)>)>,
    routes: Vec<(String, RouteParams, Result<String, RouteError>, bool)>,
    node_label: String,
}

fn params(v: &Json) -> RouteParams {
    v.as_object()
        .map(|o| {
            o.iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned()))
                .collect()
        })
        .unwrap_or_default()
}

impl FakeEnv {
    fn new(f: &Json, user: User) -> Self {
        let paths = f["path_matches"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let target = p["route_name"]
                    .as_str()
                    .map(|r| (r.to_owned(), params(&p["route_parameters"])));
                (p["path"].as_str().unwrap().to_owned(), target)
            })
            .collect();
        let routes = f["route_facts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                let result = match (r["path"].as_str(), r["error"].as_str()) {
                    (Some(p), _) => Ok(p.to_owned()),
                    (_, Some("RouteNotFoundException")) => Err(RouteError::NotFound),
                    (_, Some("InvalidParameterException")) => Err(RouteError::InvalidParameter),
                    (_, Some("MissingMandatoryParametersException")) => {
                        Err(RouteError::MissingParameters)
                    }
                    other => panic!("unknown route fact {other:?}"),
                };
                (
                    r["route_name"].as_str().unwrap().to_owned(),
                    params(&r["route_parameters"]),
                    result,
                    r["access_anonymous"].as_bool().unwrap(),
                )
            })
            .collect();
        Self {
            user,
            paths,
            routes,
            node_label: f["node_1_label"].as_str().unwrap().to_owned(),
        }
    }

    fn route(
        &self,
        route: &str,
        p: &RouteParams,
    ) -> Option<&(String, RouteParams, Result<String, RouteError>, bool)> {
        self.routes
            .iter()
            .find(|(r, rp, _, _)| r == route && rp == p)
    }
}

impl LinkEnvironment for FakeEnv {
    fn match_path(&self, path: &str) -> Option<(String, RouteParams)> {
        if path == "<none>" {
            return Some(("<none>".to_owned(), Vec::new()));
        }
        self.paths
            .iter()
            .find(|(p, _)| p == path)
            .unwrap_or_else(|| panic!("no PHP path fact for '{path}'"))
            .1
            .clone()
    }

    fn generate(&self, route: &str, p: &RouteParams) -> Result<String, RouteError> {
        self.route(route, p)
            .unwrap_or_else(|| panic!("no PHP route fact for {route} {p:?}"))
            .2
            .clone()
    }

    fn route_access(&self, route: &str, p: &RouteParams) -> bool {
        match self.user {
            User::Admin => true,
            User::Anonymous => self.route(route, p).is_some_and(|r| r.3),
        }
    }

    fn has_permission(&self, permission: &str) -> bool {
        self.user == User::Admin && permission == "link to any page"
    }

    fn node_autocomplete_label(&self, id: &str) -> Option<String> {
        (id == "1").then(|| format!("{} (1)", self.node_label))
    }

    /// The host entity of the formatter fixtures is an unsaved node with this title.
    fn replace_tokens(&self, text: &str) -> String {
        rupal_module_link::url::clear_tokens(&text.replace("[node:title]", "Link fixture host"))
    }
}

#[test]
fn widget_element_validation() {
    let f = fixture();
    for c in f["widget_validate_uri"].as_array().unwrap() {
        let value = c["value"].as_str().unwrap();
        let link_type = LinkType(c["link_type"].as_u64().unwrap() as u8);
        assert_eq!(
            validate_uri_element(value, link_type).as_deref(),
            c["error"].as_str(),
            "{value} {}",
            c["link_type"]
        );
        assert_eq!(massage_uri(value), c["stored"].as_str().unwrap());
    }
    for c in f["widget_validate_title"].as_array().unwrap() {
        let got = validate_title_no_link(
            c["uri"].as_str().unwrap(),
            c["title"].as_str().unwrap(),
            "URL",
            "Link text",
        );
        assert_eq!(got.as_deref(), c["error"].as_str());
    }
}

#[test]
fn resolvable_uri_property() {
    let f = fixture();
    let env = FakeEnv::new(&f, User::Admin);
    for c in f["resolvable_set"].as_array().unwrap() {
        let mut it = LinkItem::default();
        it.set_resolvable_uri(c["resolvable_uri"].as_str().unwrap(), &env)
            .unwrap();
        let want = &c["value"];
        assert_eq!(
            it.uri.as_deref(),
            want["uri"].as_str(),
            "{}",
            c["resolvable_uri"]
        );
        assert_eq!(
            it.options,
            php_array(&want["options"]),
            "{}",
            c["resolvable_uri"]
        );
    }
    for c in f["resolvable_get"].as_array().unwrap() {
        let it = LinkItem::from_uri(c["uri"].as_str().unwrap());
        assert_eq!(
            it.resolvable_uri(&env).unwrap(),
            c["resolvable_uri"].as_str().unwrap()
        );
    }
}

#[test]
fn hook_help() {
    let f = fixture();
    let env = FakeEnv::new(&f, User::Admin);
    let field_ui = f["help"]["field_ui_enabled"].as_bool().unwrap();
    assert_eq!(
        help("help.page.link", field_ui, &env).as_deref(),
        f["help"]["help.page.link"].as_str()
    );
    assert_eq!(help("system.admin", field_ui, &env), None);
}

/// JSON (from PHP json_encode) to a PHP array value.
fn php_value(v: &Json) -> Value {
    match v {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => Value::Int(n.as_i64().unwrap()),
        Json::String(s) => Value::str(s),
        Json::Array(a) => {
            let mut arr = PhpArray::new();
            for x in a {
                arr.push(php_value(x));
            }
            Value::Array(arr)
        }
        Json::Object(o) => {
            let mut arr = PhpArray::new();
            for (k, x) in o {
                arr.insert(ArrayKey::php(k.as_bytes()), php_value(x));
            }
            Value::Array(arr)
        }
    }
}

fn php_array(v: &Json) -> PhpArray {
    match php_value(v) {
        Value::Array(a) => a,
        _ => PhpArray::new(),
    }
}

fn item(v: &Json) -> LinkItem {
    match v {
        Json::Null => LinkItem::default(),
        Json::String(s) => LinkItem::from_uri(s),
        _ => LinkItem {
            uri: v["uri"].as_str().map(str::to_owned),
            title: v["title"].as_str().map(str::to_owned),
            options: php_array(&v["options"]),
        },
    }
}

#[test]
fn widget_uri_as_displayable_string() {
    let f = fixture();
    let env = FakeEnv::new(&f, User::Admin);
    let cases = f["widget_display"].as_array().unwrap();
    for c in cases {
        let uri = c["uri"].as_str().unwrap();
        assert_eq!(
            uri_as_displayable_string(uri, &env),
            c["display"].as_str().unwrap(),
            "{uri}"
        );
    }
    assert!(cases.len() >= 20);
}

#[test]
fn widget_user_entered_string_as_uri() {
    let f = fixture();
    for c in f["widget_entered"].as_array().unwrap() {
        let input = c["input"].as_str().unwrap();
        assert_eq!(
            user_entered_string_as_uri(input),
            c["uri"].as_str().unwrap(),
            "{input:?}"
        );
    }
}

#[test]
fn widget_settings_summary() {
    let f = fixture();
    let d = &f["widget_default_settings"];
    assert_eq!(d["placeholder_url"], "");
    assert_eq!(d["placeholder_title"], "");
    for c in f["widget_summary"].as_array().unwrap() {
        let s = LinkWidgetSettings {
            placeholder_url: c["settings"]["placeholder_url"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            placeholder_title: c["settings"]["placeholder_title"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        };
        let want: Vec<String> = serde_json::from_value(c["summary"].clone()).unwrap();
        assert_eq!(widget_summary(&s), want);
    }
}

#[test]
fn item_definition() {
    let f = fixture();
    let it = &f["item"];
    assert_eq!(it["main_property"], LinkItem::MAIN_PROPERTY);
    assert_eq!(it["main_property"], FIELD_TYPE.main_property);
    let d = LinkFieldSettings::default();
    assert_eq!(it["default_field_settings"]["title"], d.title);
    assert_eq!(
        it["default_field_settings"]["link_type"],
        i64::from(d.link_type.0)
    );
    let cols = it["schema"]["columns"].as_object().unwrap();
    assert_eq!(cols.len(), SCHEMA_COLUMNS.len());
    for (c, (name, php)) in SCHEMA_COLUMNS.iter().zip(cols) {
        assert_eq!(c.name, name);
        assert_eq!(php["type"], c.sql_type);
        assert_eq!(php["description"], c.description);
        assert_eq!(php["length"].as_u64().map(|n| n as u32), c.length);
        assert_eq!(php["size"].as_str(), c.size);
        assert_eq!(php["serialize"].as_bool().unwrap_or(false), c.serialize);
    }
    let (index, column, prefix) = SCHEMA_INDEXES[0];
    assert_eq!(it["schema"]["indexes"][index][0][0], column);
    assert_eq!(it["schema"]["indexes"][index][0][1], prefix);
    let props = it["properties"].as_array().unwrap();
    assert_eq!(props.len(), PROPERTIES.len());
    for (p, (name, ty, computed)) in props.iter().zip(PROPERTIES) {
        assert_eq!(
            (p["name"].as_str().unwrap(), p["type"].as_str().unwrap()),
            (name, ty)
        );
        assert_eq!(p["computed"].as_bool().unwrap(), computed);
    }
    let ft = &it["field_type"];
    assert_eq!(ft["id"], "link");
    assert_eq!(ft["default_widget"], FIELD_TYPE.default_widget.unwrap());
    assert_eq!(
        ft["default_formatter"],
        FIELD_TYPE.default_formatter.unwrap()
    );

    let constraints: Vec<&String> = ft["constraints"].as_object().unwrap().keys().collect();
    assert_eq!(
        constraints,
        [
            "LinkType",
            "LinkAccess",
            "LinkExternalProtocols",
            "LinkNotExistingInternal",
            "LinkTitleRequired"
        ]
    );
    // The field type registry of rupal-entity knows the columns.
    let reg = rupal_entity::field_type_columns("link").unwrap();
    assert_eq!(
        reg.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(),
        ["uri", "title", "options"]
    );
}

#[test]
fn item_is_empty_get_title_and_options_column() {
    let f = fixture();
    let it = &f["item"];
    for c in it["is_empty"].as_array().unwrap() {
        assert_eq!(
            item(&c["value"]).is_empty(),
            c["is_empty"].as_bool().unwrap(),
            "{}",
            c["value"]
        );
    }
    for c in it["get_title"].as_array().unwrap() {
        let i = LinkItem {
            uri: Some("https://example.com".to_owned()),
            title: c["title"].as_str().map(str::to_owned),
            ..LinkItem::default()
        };
        assert_eq!(i.get_title(), c["get_title"].as_str(), "{}", c["title"]);
    }
    for c in it["options_serialized"].as_array().unwrap() {
        let i = LinkItem {
            options: php_array(&c["options"]),
            ..LinkItem::from_uri("x")
        };
        let hex: String = i
            .options_serialized()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(hex, c["serialized"].as_str().unwrap());
        // Round trip through the field map (blob column).
        use rupal_entity::FieldItemType;
        assert_eq!(LinkItem::from_raw(&i.to_raw()).unwrap(), i);
    }
}

#[test]
fn url_from_uri_and_to_string() {
    let f = fixture();
    let env = FakeEnv::new(&f, User::Admin);
    let allowed: Vec<&str> = f["allowed_protocols"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect();
    assert_eq!(allowed, default_filter_protocols().as_slice());
    let mut n = 0;
    for c in f["urls"].as_array().unwrap() {
        n += 1;
        let uri = c["uri"].as_str().unwrap();
        let url = from_uri(uri, &PhpArray::new(), &env);
        if let Some(msg) = c["error"].as_str() {
            assert_eq!(url.unwrap_err().0, msg, "{uri}");
            continue;
        }
        let url = url.unwrap_or_else(|e| panic!("{uri}: {e}"));
        assert_eq!(url.is_external(), c["external"].as_bool().unwrap(), "{uri}");
        assert_eq!(url.is_routed(), c["routed"].as_bool().unwrap(), "{uri}");
        match &url.target {
            UrlTarget::Route { name, parameters } => {
                assert_eq!(name, c["route_name"].as_str().unwrap(), "{uri}");
                assert_eq!(
                    route_params(parameters),
                    params(&c["route_parameters"]),
                    "{uri}"
                );
            }
            UrlTarget::Unrouted { uri: u, .. } => {
                assert_eq!(u, c["unrouted_uri"].as_str().unwrap(), "{uri}");
            }
        }
        let got = url.to_url_string(&env);
        match (c["string"].as_str(), c["string_error"].as_str()) {
            (Some(s), _) => assert_eq!(got.as_deref(), Ok(s), "{uri}"),
            (_, Some("InvalidArgumentException")) => {
                assert!(
                    matches!(got, Err(UrlError::InvalidUnrouted(_))),
                    "{uri}: {got:?}"
                )
            }
            (_, Some("RouteNotFoundException")) => {
                assert_eq!(got, Err(UrlError::Route(RouteError::NotFound)), "{uri}")
            }
            (_, Some("InvalidParameterException")) => {
                assert_eq!(
                    got,
                    Err(UrlError::Route(RouteError::InvalidParameter)),
                    "{uri}"
                )
            }
            (_, Some("MissingMandatoryParametersException")) => {
                assert_eq!(
                    got,
                    Err(UrlError::Route(RouteError::MissingParameters)),
                    "{uri}"
                )
            }
            other => panic!("{uri}: unexpected fixture {other:?}"),
        }
    }
    assert!(n >= 60);
}

#[test]
fn constraint_violations() {
    let f = fixture();
    let mut checked = 0;
    for c in f["constraints"].as_array().unwrap() {
        let user = if c["user"] == "admin" {
            User::Admin
        } else {
            User::Anonymous
        };
        let env = FakeEnv::new(&f, user);
        let def = LinkFieldDefinition {
            label: "Link field".to_owned(),
            settings: LinkFieldSettings {
                title: c["settings"]["title"].as_i64().unwrap(),
                link_type: LinkType(c["settings"]["link_type"].as_u64().unwrap() as u8),
            },
        };
        let it = item(&c["value"]);
        let got: Vec<(String, String, String)> = validate_item(&it, &def, &env)
            .into_iter()
            .map(|v| {
                (
                    format!("{}Constraint", v.constraint),
                    format!("0.{}", v.property),
                    v.message,
                )
            })
            .collect();
        let want: Vec<(String, String, String)> = c["violations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["link_module"].as_bool().unwrap())
            .map(|v| {
                (
                    v["constraint"].as_str().unwrap().to_owned(),
                    v["path"].as_str().unwrap().to_owned(),
                    v["message"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        assert_eq!(got, want, "{} {} {}", c["user"], c["settings"], c["value"]);
        checked += 1;
    }
    assert!(checked >= 100);
}

fn formatter_settings(s: &Json) -> LinkFormatterSettings {
    let truthy = |v: &Json| match v {
        Json::Bool(b) => *b,
        Json::String(s) => !s.is_empty() && s != "0",
        Json::Number(n) => n.as_i64() != Some(0),
        _ => false,
    };
    let text = |v: &Json| match v {
        Json::String(s) => s.clone(),
        Json::Bool(true) => "1".to_owned(),
        _ => String::new(),
    };
    LinkFormatterSettings {
        trim_length: match &s["trim_length"] {
            Json::Number(n) => n.as_u64().map(|n| n as usize),
            Json::String(t) => t.parse().ok(),
            _ => None,
        },
        url_only: truthy(&s["url_only"]),
        url_plain: truthy(&s["url_plain"]),
        rel: text(&s["rel"]),
        target: text(&s["target"]),
    }
}

fn engine() -> TwigEngine {
    // PHP's module template (an oracle fixture).
    let module = std::fs::read_to_string(
        fixtures_dir().join("templates/module--link-formatter-link-separate.html.twig"),
    )
    .unwrap();
    let theme = std::fs::read_to_string(
        fixtures_dir().join("templates/default_admin--link-formatter-link-separate.html.twig"),
    )
    .unwrap();
    TwigEngine::new(Box::new(move |name: &str| match name {
        "module" => Some(module.clone()),
        "default_admin" => Some(theme.clone()),
        _ => None,
    }))
}

#[test]
fn formatter_output() {
    let f = fixture();
    let env = FakeEnv::new(&f, User::Admin);
    let engine = engine();
    let mut compared = 0;
    for case in f["formatters"].as_array().unwrap() {
        let id = case["formatter"].as_str().unwrap();
        let s = formatter_settings(&case["effective_settings"]);
        let want_summary: Vec<String> = serde_json::from_value(case["summary"].clone()).unwrap();
        assert_eq!(
            settings_summary(id, &s),
            want_summary,
            "{id} {}",
            case["settings"]
        );
        for row in case["items"].as_array().unwrap() {
            let it = item(&row["value"]);
            let el = if id == "link" {
                view_link(&it, &s, &env)
            } else {
                view_link_separate(&it, &s, &env)
            }
            .unwrap();
            let ctx = format!("{id} {} {}", case["settings"], row["value"]);
            let html = render_element(&el, &env, &engine, "default_admin").unwrap();
            assert_eq!(html, row["html"].as_str().unwrap(), "{ctx}");
            compared += 1;
            if let Some(want) = row["html_module_template"].as_str() {
                let html = render_element(&el, &env, &engine, "module").unwrap();
                assert_eq!(html, want, "module template: {ctx}");
                compared += 1;
            }
        }
    }
    assert!(compared >= 400, "{compared}");
}

#[test]
fn attribute_xss_sanitize() {
    let f = fixture();
    for c in f["attribute_xss"].as_array().unwrap() {
        let got = sanitize_attributes(&php_array(&c["input"]), &default_filter_protocols());
        assert_eq!(got, php_array(&c["output"]), "{}", c["input"]);
    }
}
