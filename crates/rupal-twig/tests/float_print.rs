//! Printing floats like PHP Twig: `(string) $float` with `precision = 14`
//! (`rupal_php_compat::float_to_string`).
//!
//! Golden: `tests/fixtures/float_print.php`, run with PHP 8.5 and Twig 3.31.1
//! in the reference site's web container (`ddev drush php:script`),
//! 2026-12-02. The PHP case `s` prints `NAN` (a JSON context cannot carry
//! it, so this test leaves it out).

use rupal_twig::{TwigEngine, value_from_json};

const TEMPLATE: &str = "a={{ 100000000000000.0 }}|b={{ 10.0 ** 14 }}|c={{ 10.0 ** 15 }}|d={{ 0.1 + 0.2 }}|e={{ 1.5 }}|f={{ 2.0 }}|g={{ 0.0001 }}|h={{ 0.00001 }}|i={{ -0.0 }}|j={{ 123456789012345.0 }}|k={{ 12345678901234.5 }}|l={{ 1/3 }}|m={{ f1 }}|n={{ f2 }}|o={{ f3 }}|p={{ [1.0, 2.5, f6]|join(',') }}|q={{ 'x' ~ f1 }}|r={{ f4 }}|t={{ 7 / 2 }}|u={{ 4 / 2 }}|v={{ 99999999999999.99 }}|w={{ f1|round }}|x={{ f1 * 10 }}";

/// PHP's output without the `s=NAN` part.
const PHP: &str = "a=1.0E+14|b=1.0E+14|c=1.0E+15|d=0.3|e=1.5|f=2|g=0.0001|h=1.0E-5|i=-0|j=1.2345678901234E+14|k=12345678901234|l=0.33333333333333|m=1.0E+14|n=1.0E+15|o=-1.25E-7|p=1,2.5,1.0E+20|q=x1.0E+14|r=1767225600.1235|t=3.5|u=2|v=1.0E+14|w=1.0E+14|x=1.0E+15";

#[test]
fn floats_print_like_php() {
    let engine = TwigEngine::new(Box::new(|_: &str| None));
    let ctx = value_from_json(&serde_json::json!({
        "f1": 1e14,
        "f2": 1e15,
        "f3": -1.25e-7,
        "f4": 1_767_225_600.123_456_7,
        "f6": 1e20,
    }));
    let out = engine.render_inline(TEMPLATE, ctx);
    assert_eq!(out.as_deref().ok(), Some(PHP), "{out:?}");
}
