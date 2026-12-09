//! URL generation parity: `Url::fromRoute()` / `Url::fromUri()` + `toString(TRUE)`
//! on the PHP router table of the reference site (`tests/fixtures/url/url.json`,
//! made by `tests/fixtures/url/generate.sh`).

// Test helpers outside #[test] functions are not covered by clippy.toml allow-*-in-tests.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};

use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_routing::{
    GeneratedUrl, Route, RouteAlias, RouteCollection, RouteDefinition, RouteName, RouteProvider,
    Router, RouterPathValidator, Url, UrlContext, UrlError, UrlGenerator, UrlTarget,
    default_filter_protocols,
};
use serde_json::Value as Json;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn load(name: &str) -> Json {
    serde_json::from_str(&std::fs::read_to_string(fixtures().join(name)).unwrap()).unwrap()
}

fn to_value(j: &Json) -> Value {
    match j {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => match n.as_i64() {
            Some(i) if !n.is_f64() => Value::Int(i),
            _ => Value::Float(n.as_f64().unwrap()),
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

fn context(j: &Json) -> UrlContext {
    UrlContext {
        base_url: j["base_url"].as_str().unwrap().to_owned(),
        base_path: j["base_path"].as_str().unwrap().to_owned(),
        script_name: j["script_name"].as_str().unwrap().to_owned(),
        scheme: j["scheme"].as_str().unwrap().to_owned(),
        host: j["host"].as_str().unwrap().to_owned(),
        http_port: j["http_port"].as_u64().unwrap() as u16,
        https_port: j["https_port"].as_u64().unwrap() as u16,
        parameters: PhpArray::new(),
        outbound: Default::default(),
    }
}

fn result_json(r: &Result<(Url, GeneratedUrl), UrlError>) -> Json {
    match r {
        Ok((_, g)) => serde_json::json!({"url": g.url, "cache_contexts": g.cache_contexts}),
        Err(e) => serde_json::json!({"exception": e.php_class()}),
    }
}

/// Runs all cases; returns (passed, failures, routed-target mismatches).
fn run() -> (usize, Vec<String>, Vec<String>) {
    let data = load("url/url.json");
    assert_eq!(
        data["path_aliases"], 0,
        "aliases on the site: outbound processing needed"
    );
    let router = php_table_router();
    let protocols = default_filter_protocols();
    let validator = RouterPathValidator::new(&router, protocols.clone());
    let mut passed = 0;
    let mut failures = Vec::new();
    let mut targets = Vec::new();
    for case in data["cases"].as_array().unwrap() {
        let ctx = context(&data["contexts"][case["context"].as_str().unwrap()]);
        let generator = UrlGenerator::new(router.provider(), ctx);
        let options = to_array(&case["options"]);
        let url = if case["kind"] == "route" {
            Ok(Url::from_route(
                case["name"].as_str().unwrap(),
                to_array(&case["params"]),
                options,
            ))
        } else {
            Url::from_uri(
                case["uri"].as_str().unwrap(),
                options,
                &validator,
                &protocols,
            )
        };
        let result = url.and_then(|u| generator.to_string(&u).map(|g| (u, g)));
        let php = &case["result"];
        let rust = result_json(&result);
        let same = match php.get("exception") {
            Some(class) => rust.get("exception") == Some(class),
            None => {
                rust.get("url") == php.get("url")
                    && rust.get("cache_contexts") == php.get("cache_contexts")
            }
        };
        let input = case.get("name").or(case.get("uri")).unwrap();
        if same {
            passed += 1;
        } else {
            failures.push(format!(
                "{} {} {}: php {} rust {}",
                case["context"], input, case["options"], php, rust
            ));
        }
        // Where PHP resolved a URI to a route, compare the route too.
        if let (Ok((u, _)), Some(true)) = (&result, php["routed"].as_bool()) {
            let rust_name = match &u.target {
                UrlTarget::Route { name, .. } => name.as_str(),
                UrlTarget::Unrouted { .. } => "(unrouted)",
            };
            if Some(rust_name) != php["route_name"].as_str() {
                targets.push(format!(
                    "{input}: php {} rust {rust_name}",
                    php["route_name"]
                ));
            }
        }
    }
    (passed, failures, targets)
}

#[test]
fn url_generation_matches_php() {
    let (passed, failures, targets) = run();
    let total = passed + failures.len();
    println!("url generation: {passed}/{total} identical");
    for f in failures.iter().take(40) {
        println!("  {f}");
    }
    println!("route targets that differ: {}", targets.len());
    for t in &targets {
        println!("  {t}");
    }
    assert!(failures.is_empty(), "{} of {total} differ", failures.len());
}
