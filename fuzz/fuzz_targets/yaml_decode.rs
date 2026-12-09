//! YAML decode, and the round trip decode → encode → decode.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rupal_fuzz::same_value_yaml;
use rupal_yaml::Value;

/// Symfony does not round-trip custom tags either: `!foo: {}` decodes to a
/// tagged value, its dump `!foo:` + `{}` decodes to `[]` (checked with
/// PHP 8.5 and Drupal's Yaml::decode/encode), so values with tags only
/// need to decode and encode without a panic.
fn has_tag(v: &Value) -> bool {
    rupal_yaml::as_tagged(v).is_some()
        || match v {
            Value::Array(a) => a.iter().any(|(_, x)| has_tag(x)),
            Value::Object(o) => o.props.iter().any(|(_, x)| has_tag(x)),
            _ => false,
        }
}

fuzz_target!(|data: &[u8]| {
    let Ok(value) = rupal_yaml::decode(data) else {
        return;
    };
    // encode() may refuse a value (an error, not a panic).
    let Ok(yaml) = rupal_yaml::encode(&value) else {
        return;
    };
    if has_tag(&value) {
        let _ = rupal_yaml::decode(yaml.as_bytes());
        return;
    }
    let again = match rupal_yaml::decode(yaml.as_bytes()) {
        Ok(v) => v,
        Err(e) => panic!("encoded YAML does not decode: {e}\n--- yaml\n{yaml}"),
    };
    assert!(
        same_value_yaml(&value, &again),
        "round trip changed the value\n--- first\n{value:?}\n--- second\n{again:?}\n--- yaml\n{yaml}"
    );
});
