//! Outbound URL generation with languages:
//! `Url::fromRoute($name, $params)->setOption('language', $l)->toString(TRUE)`
//! of PHP on the lang-scratch site (`tests/fixtures/url_generation.json`,
//! made by `tests/fixtures/generate.sh`) against `UrlGenerator` with the
//! language module's outbound path processor.

// Test helpers outside #[test] functions are not covered by clippy.toml allow-*-in-tests.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeMap;
use std::sync::Arc;

use rupal_module_language::negotiation::NegotiationConfig;
use rupal_module_language::path::LanguageOutbound;
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_routing::{
    OutboundProcessors, Route, RouteCollection, RouteDefinition, RouteName, RouteProvider, Url,
    UrlContext, UrlGenerator,
};
use serde_json::Value as Json;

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

#[test]
fn url_generation_with_languages_matches_php() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/url_generation.json");
    let data: Json = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut routes = RouteCollection::new();
    for r in data["routes"].as_array().unwrap() {
        routes.add(RouteName::new(r["name"].as_str().unwrap()), php_route(r));
    }
    let provider = RouteProvider::build(&routes, &[]).unwrap();
    let mut config = BTreeMap::new();
    config.insert(
        "language.negotiation".to_owned(),
        to_array(&data["negotiation"]),
    );
    let host = data["host"].as_str().unwrap();
    let outbound = LanguageOutbound {
        url_language: data["url_language"].as_str().unwrap().to_owned(),
        languages: strings(&data["languages"]),
        config: NegotiationConfig::from_config(&config),
        url_method: true,
        session_method: false,
        multilingual: true,
        request_host: host.to_owned(),
        scheme: "http".into(),
        port: 80,
        session_query: None,
    };
    let context =
        UrlContext::root("http", host).with_outbound(OutboundProcessors(vec![Arc::new(outbound)]));
    let generator = UrlGenerator::new(&provider, context);
    let cases = data["cases"].as_array().unwrap();
    let mut passed = 0;
    let mut failures = Vec::new();
    for case in cases {
        let mut options = PhpArray::new();
        options.insert("language", Value::str(case["language"].as_str().unwrap()));
        options.insert("absolute", Value::Bool(case["absolute"].as_bool().unwrap()));
        let url = Url::from_route(
            case["route"].as_str().unwrap(),
            to_array(&case["parameters"]),
            options,
        );
        let got = match generator.to_string(&url) {
            Ok(g) => {
                let mut contexts = g.cache_contexts.clone();
                contexts.sort();
                serde_json::json!({"url": g.url, "cache_contexts": contexts})
            }
            Err(e) => serde_json::json!({"exception": e.php_class()}),
        };
        let want = match case.get("exception") {
            Some(e) => serde_json::json!({"exception": e}),
            None => {
                serde_json::json!({"url": case["url"], "cache_contexts": case["cache_contexts"]})
            }
        };
        if got == want {
            passed += 1;
        } else {
            failures.push(format!(
                "{} {} abs={}: want {want} got {got}",
                case["route"], case["language"], case["absolute"]
            ));
        }
    }
    println!("url generation with languages: {passed}/{}", cases.len());
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
