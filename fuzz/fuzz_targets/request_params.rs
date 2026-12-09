//! Query string and `application/x-www-form-urlencoded` body parsing (PHP
//! `parse_str()` / `php_default_treat_data()` and `add_post_vars()`), with
//! PHP's `max_input_vars` and `max_input_nesting_level` limits.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rupal_component::php;
use rupal_php_compat::{PhpArray, Value};

fn depth(a: &PhpArray) -> usize {
    a.iter()
        .map(|(_, v)| match v {
            Value::Array(inner) => 1 + depth(inner),
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}

fn leaves(a: &PhpArray) -> usize {
    a.iter()
        .map(|(_, v)| match v {
            Value::Array(inner) => leaves(inner).max(1),
            _ => 1,
        })
        .sum()
}

fuzz_target!(|data: &[u8]| {
    let query = php::parse_str(data);
    // Each variable makes at most one leaf, and PHP drops variables nested
    // deeper than max_input_nesting_level (64).
    assert!(
        leaves(&query) <= php::MAX_INPUT_VARS,
        "more than max_input_vars leaves"
    );
    assert!(depth(&query) <= 64, "deeper than max_input_nesting_level");
    let post = php::parse_post_body(data);
    assert!(leaves(&post) <= php::MAX_INPUT_VARS + 1);
    // build_query() of the parsed array never panics.
    let _ = rupal_component::url_helper::build_query(&query);
    // rawurlencode / urldecode round trip.
    assert_eq!(php::urldecode(php::rawurlencode(data).as_bytes()), data);
    let _ = php::parse_url(data);
});
