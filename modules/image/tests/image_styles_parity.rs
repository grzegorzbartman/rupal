//! Image styles against PHP golden data (`tests/fixtures/image_styles.json`,
//! `tests/fixtures/generate.sh`): derivative URIs, URLs with `itok` (with a
//! fixed test private key and hash salt), dimensions.

#![allow(clippy::unwrap_used)]

use rupal_module_image::ImageStyle;
use rupal_php_compat::{PhpArray, Value};
use serde_json::Value as Json;

fn php(j: &Json) -> Value {
    match j {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Float(n.as_f64().unwrap_or(0.0)), Value::Int),
        Json::String(s) => Value::str(s),
        Json::Array(a) => {
            let mut out = PhpArray::new();
            for v in a {
                out.push(php(v));
            }
            Value::Array(out)
        }
        Json::Object(o) => {
            let mut out = PhpArray::new();
            for (k, v) in o {
                out.insert(k.as_str(), php(v));
            }
            Value::Array(out)
        }
    }
}

#[test]
fn image_styles_match_php() {
    let data: Json = serde_json::from_str(include_str!("fixtures/image_styles.json")).unwrap();
    let key = data["private_key"].as_str().unwrap();
    let salt = data["hash_salt"].as_str().unwrap();
    let style = |name: &str| {
        let Value::Array(config) = php(&data["styles"][name]) else {
            panic!("style {name}");
        };
        ImageStyle::from_config(name, &config)
    };
    let mut checked = 0;
    for case in data["cases"].as_array().unwrap() {
        let s = style(case["style"].as_str().unwrap());
        let uri = case["uri"].as_str().unwrap();
        assert_eq!(
            s.build_uri(uri),
            case["derivative_uri"].as_str().unwrap(),
            "{case}"
        );
        assert_eq!(
            s.path_token(uri, key, salt),
            case["token"].as_str().unwrap(),
            "{case}"
        );
        assert_eq!(
            s.build_url(uri, key, salt),
            case["url_path"].as_str().unwrap(),
            "{case}"
        );
        checked += 1;
    }
    for case in data["dimensions"].as_array().unwrap() {
        let s = style(case["style"].as_str().unwrap());
        let mut dims = (case["in"][0].as_i64(), case["in"][1].as_i64());
        s.transform_dimensions(&mut dims);
        assert_eq!(
            dims,
            (case["out"][0].as_i64(), case["out"][1].as_i64()),
            "{case}"
        );
        checked += 1;
    }
    assert_eq!(checked, 44);
}
