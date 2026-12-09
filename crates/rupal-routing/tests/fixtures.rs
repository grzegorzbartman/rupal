//! Golden fixtures from PHP Drupal 12.0.0-rc1 (reference site, standard
//! profile, MySQL). Regenerate with `tests/fixtures/generate.sh`.
//!
//! - `routes.json`: the router table (`getAllRoutes()`), aliases, menu masks,
//!   the compiled data of each route, and the routes of the YAML and the
//!   PHP-attribute discoveries before any alter subscriber.
//! - `match.json`: requests and the result of `Router::matchRequest()`
//!   (without route enhancers).
//! - `routing-yml/`: the `*.routing.yml` files of the enabled extensions.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_routing::{
    MatchError, MatchRequest, Route, RouteAlias, RouteCollection, RouteDefinition, RouteName,
    RouteProvider, Router, compile, parse_routing_yml,
};
use serde_json::Value as Json;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn load(name: &str) -> Json {
    let path = fixtures().join(name);
    let raw = if name.ends_with(".gz") {
        let mut s = String::new();
        std::io::Read::read_to_string(
            &mut flate2::read::GzDecoder::new(std::fs::File::open(&path).unwrap()),
            &mut s,
        )
        .unwrap();
        s
    } else {
        std::fs::read_to_string(&path).unwrap()
    };
    serde_json::from_str(&raw).unwrap()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// JSON from PHP `json_encode()` to the PHP value (object keys as PHP array keys).
fn to_value(j: &Json) -> Value {
    match j {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => match n.as_i64() {
            Some(i) => Value::Int(i),
            None => Value::Float(n.as_f64().unwrap()),
        },
        Json::String(s) => Value::str(s),
        Json::Array(a) => {
            let mut arr = PhpArray::new();
            for v in a {
                arr.push(to_value(v));
            }
            Value::Array(arr)
        }
        Json::Object(o) => {
            let mut arr = PhpArray::new();
            for (k, v) in o {
                arr.insert(ArrayKey::php(k.as_bytes()), to_value(v));
            }
            Value::Array(arr)
        }
    }
}

fn to_array(j: &Json) -> PhpArray {
    match to_value(j) {
        Value::Array(a) => a,
        other => panic!("not an array: {other:?}"),
    }
}

fn strings(j: &Json) -> Vec<String> {
    j.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect()
}

/// A route from the PHP data (as stored in the router table).
fn php_route(r: &Json) -> Route {
    let requirements = r["requirements"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
        .collect();
    Route::new(RouteDefinition {
        path: r["path"].as_str().unwrap().to_owned(),
        defaults: to_array(&r["defaults"]),
        requirements,
        options: to_array(&r["options"]),
        host: r["host"].as_str().unwrap().to_owned(),
        schemes: strings(&r["schemes"]),
        methods: strings(&r["methods"]),
        condition: r["condition"].as_str().unwrap().to_owned(),
    })
    .unwrap()
}

fn requirements_value(route: &Route) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in route.requirements() {
        a.insert(ArrayKey::php(k.as_bytes()), Value::str(v));
    }
    Value::Array(a)
}

/// The differences between a Rust route and a PHP route.
fn route_diff(rust: &Route, php: &Json, ignore_options: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    if rust.path() != php["path"].as_str().unwrap() {
        out.push(format!("path {} != {}", rust.path(), php["path"]));
    }
    if rust.methods() != strings(&php["methods"]).as_slice() {
        out.push(format!(
            "methods {:?} != {}",
            rust.methods(),
            php["methods"]
        ));
    }
    if rust.schemes() != strings(&php["schemes"]).as_slice() || rust.host() != php["host"] {
        out.push("schemes/host".to_owned());
    }
    if rust.condition() != php["condition"] {
        out.push("condition".to_owned());
    }
    if Value::Array(rust.defaults().clone()) != to_value(&php["defaults"]) {
        out.push(format!(
            "defaults {:?} != {}",
            rust.defaults(),
            php["defaults"]
        ));
    }
    if requirements_value(rust) != to_value(&php["requirements"]) {
        out.push(format!(
            "requirements {:?} != {}",
            rust.requirements(),
            php["requirements"]
        ));
    }
    let strip = |a: &PhpArray| {
        let mut a = a.clone();
        a.retain(|k, _| !ignore_options.iter().any(|i| ArrayKey::str(i) == *k));
        Value::Array(a)
    };
    if strip(rust.options()) != strip(&to_array(&php["options"])) {
        out.push(format!(
            "options {:?} != {}",
            rust.options(),
            php["options"]
        ));
    }
    out
}

/// The routes of the `routing-yml/` files, in file name order.
fn yaml_routes() -> (
    RouteCollection,
    Vec<RouteAlias>,
    BTreeMap<String, Vec<String>>,
) {
    let mut files: Vec<PathBuf> = std::fs::read_dir(fixtures().join("routing-yml"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    let mut routes = RouteCollection::new();
    let mut aliases = Vec::new();
    let mut callbacks = BTreeMap::new();
    for f in files {
        let module = f
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .trim_end_matches(".routing.yml")
            .to_owned();
        let parsed = parse_routing_yml(&std::fs::read(&f).unwrap())
            .unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        routes.add_collection(parsed.routes);
        aliases.extend(parsed.aliases);
        if !parsed.route_callbacks.is_empty() {
            callbacks.insert(module, parsed.route_callbacks);
        }
    }
    (routes, aliases, callbacks)
}

/// Options that the route build adds after discovery (compiler, alter
/// subscribers, access manager, parameter converters).
const DERIVED_OPTIONS: &[&str] = &["utf8", "_access_checks", "_admin_route", "parameters"];

#[test]
fn compiled_routes_match_php() {
    let data = load("routes.json");
    let mut failures = Vec::new();
    let routes = data["routes"].as_array().unwrap();
    for r in routes {
        let name = r["name"].as_str().unwrap();
        let route = php_route(r);
        let diff = route_diff(&route, r, &[]);
        if !diff.is_empty() {
            failures.push(format!("{name}: model {diff:?}"));
        }
        let c = compile(&route).unwrap();
        let p = &r["compiled"];
        let got = (
            c.fit,
            c.pattern_outline.as_str(),
            c.num_parts as u64,
            c.regex.as_str(),
            &c.path_variables,
            &c.variables,
        );
        let want = (
            p["fit"].as_i64().unwrap(),
            p["pattern_outline"].as_str().unwrap(),
            p["num_parts"].as_u64().unwrap(),
            p["regex"].as_str().unwrap(),
            &strings(&p["path_variables"]),
            &strings(&p["variables"]),
        );
        if got != want {
            failures.push(format!("{name}: compiled {got:?} != {want:?}"));
        }
    }
    println!(
        "compiled routes: {}/{} identical",
        routes.len() - failures.len(),
        routes.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn yaml_routes_match_php_discovery() {
    let data = load("routes.json");
    let (routes, aliases, callbacks) = yaml_routes();
    let discovery: BTreeMap<&str, &Json> = data["yaml_discovery"]["routes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["name"].as_str().unwrap(), r))
        .collect();
    let mut failures = Vec::new();
    let mut identical = 0;
    for (name, route) in routes.iter() {
        match discovery.get(name.as_str()) {
            None => failures.push(format!("{name}: not in the PHP YAML discovery")),
            Some(php) => {
                let diff = route_diff(route, php, &[]);
                if diff.is_empty() {
                    identical += 1;
                } else {
                    failures.push(format!("{name}: {diff:?}"));
                }
            }
        }
    }
    // Routes that PHP gets from route_callbacks (PHP code, not in the files).
    let from_callbacks: BTreeSet<&str> = data["route_callbacks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|c| {
            c["routes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_str().unwrap())
        })
        .collect();
    for name in discovery.keys() {
        if routes.get(name).is_none() && !from_callbacks.contains(name) {
            failures.push(format!("{name}: missing in Rust"));
        }
    }
    let php_callbacks: BTreeMap<String, Vec<String>> = data["route_callbacks"]
        .as_array()
        .unwrap()
        .iter()
        .fold(BTreeMap::new(), |mut m, c| {
            m.entry(c["module"].as_str().unwrap().to_owned())
                .or_insert_with(Vec::new)
                .push(c["callback"].as_str().unwrap().to_owned());
            m
        });
    assert_eq!(callbacks, php_callbacks, "route_callbacks");
    let php_aliases: BTreeMap<String, String> = data["yaml_discovery"]["aliases"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
        .collect();
    let rust_aliases: BTreeMap<String, String> = aliases
        .iter()
        .map(|a| (a.name.to_string(), a.target.to_string()))
        .collect();
    assert_eq!(rust_aliases, php_aliases, "aliases");
    println!(
        "YAML discovery: {identical}/{} routes identical, {} aliases, {} routes from route_callbacks",
        routes.len(),
        aliases.len(),
        from_callbacks.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(identical, 156);
}

fn yaml_alias_targets() -> BTreeSet<String> {
    yaml_routes()
        .1
        .into_iter()
        .map(|a| a.target.to_string())
        .collect()
}

/// The source of each route of the PHP router table.
fn classify(name: &str, yaml: &RouteCollection, data: &Json) -> &'static str {
    let in_list = |list: &Json| {
        list.as_array()
            .unwrap()
            .iter()
            .any(|r| r["name"].as_str() == Some(name))
    };
    if yaml.get(name).is_some() {
        "yaml"
    } else if data["route_callbacks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["routes"].as_array().unwrap().iter().any(|n| n == name))
    {
        "route_callbacks"
    } else if in_list(&data["attribute_discovery"]["routes"]) {
        "php_attribute"
    } else if name.starts_with("view.") {
        "views"
    } else if name.starts_with("entity.field_config.")
        || name.starts_with("entity.entity_form_display.")
        || name.starts_with("entity.entity_view_display.")
        || name.starts_with("field_ui.")
    {
        "field_ui"
    } else if name.starts_with("layout_builder.") {
        "layout_builder"
    } else if name.starts_with("entity.") || yaml_alias_targets().contains(name) {
        // Entity route providers; `node.add` etc. keep their old names
        // through YAML aliases (`entity.node.add_form: {alias: node.add}`).
        "entity_route_provider"
    } else {
        "other_dynamic"
    }
}

/// Why a static route differs in the router table.
fn alter_cause(route: &Route, php: &Json) -> &'static str {
    if php["defaults"]["_controller"] == "Drupal\\views\\Routing\\ViewPageController::handle" {
        return "views_override";
    }
    // EntityConverter (parameter converter) adds `[\x20-\x7E]+` for config entity parameters.
    let php_reqs = php["requirements"].as_object().unwrap();
    let added_printable = php_reqs.iter().all(|(k, v)| {
        route.requirement(k) == v.as_str()
            || (route.requirement(k).is_none() && v == "[\\x20-\\x7E]+")
    }) && route
        .requirements()
        .iter()
        .all(|(k, _)| php_reqs.contains_key(k));
    let mut without_reqs = route_diff(route, php, DERIVED_OPTIONS);
    without_reqs.retain(|d| !d.starts_with("requirements"));
    if added_printable && without_reqs.is_empty() {
        return "param_converter_requirement";
    }
    if php["requirements"]["_access_admin_menu_block_page"] == "TRUE" {
        // system: SystemAdminMenuBlockAccessCheck route subscriber.
        return "admin_menu_block_access";
    }
    if php["options"]["_no_big_pipe"] == true {
        // big_pipe: NoBigPipeRouteAlterSubscriber.
        return "no_big_pipe_option";
    }
    "other"
}

#[test]
fn router_table_sources() {
    let data = load("routes.json");
    let (mut yaml, _, _) = yaml_routes();
    rupal_routing::apply_default_methods(&mut yaml);
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut identical = 0;
    let mut causes: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut in_table = BTreeSet::new();
    for r in data["routes"].as_array().unwrap() {
        let name = r["name"].as_str().unwrap();
        let source = classify(name, &yaml, &data);
        *counts.entry(source).or_default() += 1;
        if source == "other_dynamic" {
            println!("  other dynamic route: {name} {}", r["path"]);
        }
        if let Some(route) = yaml.get(name) {
            in_table.insert(name.to_owned());
            if route_diff(route, r, DERIVED_OPTIONS).is_empty() {
                identical += 1;
            } else {
                let cause = alter_cause(route, r);
                causes.entry(cause).or_default().push(name.to_owned());
                if cause == "other" {
                    println!(
                        "  altered: {name}: {:?}",
                        route_diff(route, r, DERIVED_OPTIONS)
                    );
                }
            }
        }
    }
    for (name, _) in yaml.iter() {
        if !in_table.contains(name.as_str()) {
            println!("  removed by a route subscriber: {name}");
        }
    }
    println!("router table sources: {counts:?}");
    println!(
        "YAML routes identical in the router table (with RouteMethodSubscriber; except options {DERIVED_OPTIONS:?}): {identical}/{}",
        yaml.len()
    );
    for (cause, names) in &causes {
        println!("  {cause}: {} {names:?}", names.len());
    }
    let expected: BTreeMap<&str, usize> = [
        ("entity_route_provider", 47),
        ("field_ui", 48),
        ("layout_builder", 29),
        ("php_attribute", 65),
        ("route_callbacks", 3),
        ("views", 8),
        ("yaml", 155),
    ]
    .into_iter()
    .collect();
    assert_eq!(counts, expected);
    let cause_counts: BTreeMap<&str, usize> = causes.iter().map(|(k, v)| (*k, v.len())).collect();
    let expected_causes: BTreeMap<&str, usize> = [
        ("admin_menu_block_access", 2),
        ("no_big_pipe_option", 2),
        ("param_converter_requirement", 44),
        ("views_override", 3),
    ]
    .into_iter()
    .collect();
    assert_eq!(cause_counts, expected_causes);
    // 104 identical + 51 altered + 1 removed (dblog.search, by the views module).
    assert_eq!(identical, 104);
    assert_eq!(in_table.len(), 155);
}

fn result_of(r: Result<rupal_routing::RouteMatch, MatchError>) -> Json {
    match r {
        Ok(m) => {
            let mut attrs: Vec<(String, Json)> = m
                .attributes
                .iter()
                .map(|(k, v)| {
                    (
                        String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                        value_json(v),
                    )
                })
                .collect();
            attrs.sort_by(|a, b| a.0.cmp(&b.0));
            serde_json::json!({
                "route": m.route_name.as_str(),
                "attributes": Json::Object(attrs.into_iter().collect()),
            })
        }
        Err(MatchError::MethodNotAllowed(allowed)) => serde_json::json!({
            "exception": MatchError::MethodNotAllowed(Vec::new()).php_exception_class(),
            "allowed": allowed,
        }),
        Err(e) => serde_json::json!({"exception": e.php_exception_class()}),
    }
}

fn value_json(v: &Value) -> Json {
    match v {
        Value::Null => Json::Null,
        Value::Bool(b) => Json::Bool(*b),
        Value::Int(i) => Json::from(*i),
        Value::Float(f) => Json::from(*f),
        Value::String(_) => Json::String(v.as_str().unwrap().to_owned()),
        Value::Array(a) => {
            let is_list = a
                .iter()
                .enumerate()
                .all(|(i, (k, _))| *k == ArrayKey::Int(i as i64));
            if is_list && !a.is_empty() {
                Json::Array(a.iter().map(|(_, v)| value_json(v)).collect())
            } else if a.is_empty() {
                Json::Array(Vec::new())
            } else {
                Json::Object(
                    a.iter()
                        .map(|(k, v)| {
                            (
                                String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                                value_json(v),
                            )
                        })
                        .collect(),
                )
            }
        }
        other => panic!("unexpected value {other:?}"),
    }
}

/// Compares results as PHP values (so `{}` and `[]` are both an empty array).
fn same_result(a: &Json, b: &Json) -> bool {
    to_value(a) == to_value(b)
}

fn request_parts(r: &Json) -> (String, String, Option<String>, Option<String>) {
    let path = r["path"].as_str().unwrap();
    let pathinfo = path.split('?').next().unwrap().to_owned();
    (
        pathinfo,
        r["method"].as_str().unwrap().to_owned(),
        r["format"].as_str().map(str::to_owned),
        r["content_type"].as_str().map(str::to_owned),
    )
}

/// Runs each request of `match.json` through `router`. `filter` selects the
/// requests to compare. Returns (compared, failures, requests that needed the
/// PHP path processors).
fn run_matches(
    fixture: &str,
    router: &Router,
    filter: impl Fn(&Json) -> bool,
) -> (usize, Vec<String>, usize) {
    let data = load(fixture);
    let mut compared = 0;
    let mut failures = Vec::new();
    let mut processed_by_php = 0;
    for r in data["requests"].as_array().unwrap() {
        if !filter(r) {
            continue;
        }
        compared += 1;
        let (pathinfo, method, format, content_type) = request_parts(r);
        let request = MatchRequest {
            path: pathinfo.as_bytes(),
            method: &method,
            format: format.as_deref(),
            content_type: content_type.as_deref(),
        };
        let php_processed = unhex(r["processed_path_hex"].as_str().unwrap());
        let rust_processed = router.process_path(pathinfo.as_bytes());
        let result = if rust_processed == php_processed {
            router.match_request(&request)
        } else {
            // Front page, path alias and file path processors: not ported yet.
            processed_by_php += 1;
            router.match_processed(&php_processed, &request)
        };
        let got = result_of(result);
        if !same_result(&got, &r["result"]) {
            failures.push(format!(
                "{method} {} ({}): rust {got} != php {}",
                r["path"], r["why"], r["result"]
            ));
        }
    }
    (compared, failures, processed_by_php)
}

fn php_table_router() -> Router {
    let data = load("routes.json");
    let mut routes = RouteCollection::new();
    for r in data["routes"].as_array().unwrap() {
        routes.add(RouteName::new(r["name"].as_str().unwrap()), php_route(r));
    }
    let aliases: Vec<RouteAlias> = data["aliases"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| RouteAlias {
            name: RouteName::new(k.clone()),
            target: RouteName::new(v.as_str().unwrap()),
            deprecated: None,
        })
        .collect();
    let mut provider = RouteProvider::build(&routes, &aliases).unwrap();
    provider.set_masks(
        data["masks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m.as_i64().unwrap())
            .collect(),
    );
    Router::new(provider)
}

/// The matching algorithm on the full PHP router table: every request.
#[test]
fn match_parity_with_the_php_router_table() {
    let router = php_table_router();
    assert!(router.provider().route_by_name("node.add").is_some());
    let (compared, failures, processed) = run_matches("match.json", &router, |_| true);
    println!(
        "match parity (PHP router table): {}/{compared} ({processed} with the PHP processed path)",
        compared - failures.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(compared, 1095);
}

/// 3000 seeded random requests (route paths with random values and edits).
#[test]
fn random_requests_match_php() {
    let router = php_table_router();
    let (compared, failures, processed) = run_matches("random.json.gz", &router, |_| true);
    println!(
        "match parity (random requests): {}/{compared} ({processed} with the PHP processed path)",
        compared - failures.len()
    );
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(compared, 2948);
}

/// Rust routes from the YAML files only: every request whose candidate
/// routes are all static YAML routes, unchanged by alter subscribers.
#[test]
fn match_parity_with_static_yaml_routes() {
    let data = load("routes.json");
    let (mut yaml, aliases, _) = yaml_routes();
    rupal_routing::apply_default_methods(&mut yaml);
    let php_routes: BTreeMap<&str, &Json> = data["routes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["name"].as_str().unwrap(), r))
        .collect();
    // Static routes that the route build does not change (for matching).
    let unchanged: BTreeSet<String> = yaml
        .iter()
        .filter(|(n, r)| {
            php_routes
                .get(n.as_str())
                .is_some_and(|p| route_diff(r, p, DERIVED_OPTIONS).is_empty())
        })
        .map(|(n, _)| n.to_string())
        .collect();
    let full = php_table_router();
    let provider = RouteProvider::build(&yaml, &aliases).unwrap();
    let router = Router::new(provider);

    // (a) all candidate routes of the path are unchanged static routes.
    let static_only = |r: &Json| {
        let processed = unhex(r["processed_path_hex"].as_str().unwrap());
        let end = processed
            .iter()
            .rposition(|&b| b != b'/')
            .map_or(0, |p| p + 1);
        let candidates = full.provider().routes_by_path(&processed[..end]);
        !candidates.is_empty()
            && candidates
                .iter()
                .all(|&i| unchanged.contains(full.provider().entries()[i].name.as_str()))
    };
    let (compared, failures, processed) = run_matches("match.json", &router, static_only);
    println!(
        "match parity (static YAML routes only, all candidates static): {}/{compared} ({processed} with the PHP processed path)",
        compared - failures.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(compared, 281);

    // (b) PHP matched an unchanged static route (dynamic routes may be candidates too).
    let static_result = |r: &Json| {
        r["result"]["route"]
            .as_str()
            .is_some_and(|name| unchanged.contains(name))
    };
    let (compared, failures, processed) = run_matches("match.json", &router, static_result);
    println!(
        "match parity (static YAML routes only, PHP result is a static route): {}/{compared} ({processed} with the PHP processed path)",
        compared - failures.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(compared, 271);
}
