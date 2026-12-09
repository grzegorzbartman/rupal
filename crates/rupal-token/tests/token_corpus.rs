//! Token corpus parity: `tests/fixtures/token_corpus.json` was made by
//! `token_corpus.php` on the PHP 12 reference site (fixed clock). Each case
//! is `Token::replace()` or `replacePlain()` of one text with node, user and
//! date data, options, and anonymous or admin as the current user. The
//! output and the bubbled cacheability must be equal.

use rupal_hook::{HookRegistry, ModuleName};
use rupal_php_compat::{PhpArray, Value};
use rupal_token::{
    CacheableMetadata, MaxAge, SiteTokenEnvironment, Token, TokenData, TokenDataItem, TokenNode,
    TokenOptions, TokenTextItem, TokenUser, UrlBuilder,
};
use serde_json::Value as Json;
use std::collections::BTreeMap;
use std::sync::Arc;

// Link the module crates whose hooks the corpus needs.
use rupal_module_node as _;
use rupal_module_system as _;
use rupal_module_user as _;

fn php(v: &Json) -> Value {
    match v {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Float(n.as_f64().unwrap_or(0.0)), Value::Int),
        Json::String(s) => Value::str(s),
        Json::Array(a) => {
            let mut arr = PhpArray::new();
            for x in a {
                arr.push(php(x));
            }
            Value::Array(arr)
        }
        Json::Object(o) => Value::Array(php_obj(o)),
    }
}

fn php_obj(o: &serde_json::Map<String, Json>) -> PhpArray {
    let mut arr = PhpArray::new();
    for (k, x) in o {
        match k.parse::<i64>() {
            Ok(i) if i.to_string() == *k => arr.insert(i, php(x)),
            _ => arr.insert(k.as_str(), php(x)),
        }
    }
    arr
}

fn s(v: &Json) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

fn user(v: &Json) -> TokenUser {
    let uid = v["uid"].as_u64().unwrap_or_default();
    TokenUser {
        uid,
        uuid: s(&v["uuid"]),
        name: s(&v["name"]),
        mail: v["mail"].as_str().map(str::to_owned),
        created: v["created"].as_i64().unwrap_or_default(),
        login: v["login"].as_i64().unwrap_or_default(),
        pass: None,
        preferred_langcode: "en".into(),
        // Saved users (0, 1) have their tag; the unsaved one has none.
        cache_tags: if uid < 2 {
            vec![format!("user:{uid}")]
        } else {
            Vec::new()
        },
    }
}

#[test]
fn token_corpus_matches_php() {
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/token_corpus.json"
    ))
    .unwrap();
    let fx: Json = serde_json::from_str(&raw).unwrap();
    let site = &fx["site"];
    let config: BTreeMap<String, PhpArray> = site["config"]
        .as_object()
        .unwrap()
        .iter()
        .filter_map(|(k, v)| v.as_object().map(|o| (k.clone(), php_obj(o))))
        .collect();

    let users: BTreeMap<String, Arc<TokenUser>> = fx["entities"]["user"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), Arc::new(user(v))))
        .collect();
    let by_uid = |uid: u64| users.values().find(|u| u.uid == uid).cloned();
    let nodes: BTreeMap<String, Arc<TokenNode>> = fx["entities"]["node"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| {
            let nid = v["nid"].as_u64().unwrap();
            let body = v["body"].as_object().map(|b| TokenTextItem {
                value: s(&b["value"]),
                format: b["format"].as_str().map(str::to_owned),
                processed: s(&b["processed"]),
                summary_processed: None,
            });
            let node = TokenNode {
                nid,
                uuid: s(&v["uuid"]),
                vid: v["vid"].as_u64().unwrap(),
                bundle: s(&v["type"]),
                bundle_label: s(&v["type_name"]),
                title: s(&v["title"]),
                langcode: s(&v["langcode"]),
                status: v["status"].as_bool().unwrap(),
                created: v["created"].as_i64().unwrap_or_default(),
                changed: v["changed"].as_i64().unwrap(),
                owner: by_uid(v["uid"].as_u64().unwrap()),
                body,
                cache_tags: if nid < 100 {
                    vec![format!("node:{nid}")]
                } else {
                    Vec::new()
                },
            };
            (k.clone(), Arc::new(node))
        })
        .collect();

    let modules = [
        ModuleName::from_static("system").unwrap(),
        ModuleName::from_static("user").unwrap(),
        ModuleName::from_static("node").unwrap(),
    ];
    let hooks = HookRegistry::build(&modules).unwrap();
    assert!(hooks.has_implementations::<rupal_token::TokensHook>());

    let mut total = 0;
    let mut failures = Vec::new();
    for case in fx["cases"].as_array().unwrap() {
        total += 1;
        let current = if case["current_user"].as_i64() == Some(1) {
            by_uid(1)
        } else {
            by_uid(0)
        };
        let env = SiteTokenEnvironment {
            config: config.clone(),
            complete_base_url: s(&site["base_url"]),
            base_path: String::new(),
            urls: UrlBuilder::CoreTable,
            request_time: site["request_time"].as_i64().unwrap(),
            server_request_time: site["request_time"].as_i64().unwrap(),
            timezone: s(&site["timezone"]),
            current_user: current,
            hash_salt: String::new(),
        };
        let token = Token::new(&hooks, &env);
        let mut data = TokenData::new();
        let d = &case["data"];
        if let Some(ts) = d.get("date").and_then(Json::as_i64) {
            data = data.with("date", TokenDataItem::Date(ts));
        }
        if let Some(n) = d.get("node").and_then(Json::as_str) {
            data = data.with("node", TokenDataItem::Node(nodes[n].clone()));
        }
        if let Some(u) = d.get("user").and_then(Json::as_str) {
            data = data.with("user", TokenDataItem::User(users[u].clone()));
        }
        let langcode = case["options"]["langcode"].as_str();
        let options = TokenOptions {
            langcode,
            clear: case["options"]["clear"].as_bool().unwrap_or(false),
            callback: None,
        };
        let text = s(&case["text"]);
        let mut meta = CacheableMetadata::new();
        let result = if case["mode"] == "replace" {
            token.replace(&text, &data, &options, &mut meta)
        } else {
            token.replace_plain(&text, &data, &options, &mut meta)
        };
        let expected_error = !case["error"].is_null();
        let ok = match &result {
            Ok(out) => {
                let tags: Vec<String> = case["tags"].as_array().unwrap().iter().map(s).collect();
                let mut contexts: Vec<String> =
                    case["contexts"].as_array().unwrap().iter().map(s).collect();
                let mut got_contexts = meta.contexts.clone();
                contexts.sort();
                got_contexts.sort();
                !expected_error
                    && case["out"].as_str() == Some(out.as_str())
                    && tags == meta.tags
                    && contexts == got_contexts
                    && MaxAge::from_php(case["max_age"].as_i64().unwrap()) == Some(meta.max_age)
            }
            Err(_) => expected_error,
        };
        if !ok {
            failures.push(format!(
                "{} {:?} data={} options={} user={}\n  php:  {:?} {} {} {}\n  rust: {:?} {:?} {:?} {}",
                case["mode"],
                text,
                d,
                case["options"],
                case["current_user"],
                case["out"].as_str().or(case["error"].as_str()),
                case["tags"],
                case["contexts"],
                case["max_age"],
                result,
                meta.tags,
                meta.contexts,
                meta.max_age
            ));
        }
    }
    eprintln!(
        "token corpus: {}/{} cases equal",
        total - failures.len(),
        total
    );
    assert!(total >= 150);
    assert!(
        failures.is_empty(),
        "{} of {total} differ:\n{}",
        failures.len(),
        failures
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
