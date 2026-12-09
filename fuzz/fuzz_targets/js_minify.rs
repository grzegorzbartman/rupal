//! The JS minifier (Peast compact renderer port): no panic, and its
//! output parses again (minify(minify(x)) is Some) with the same result.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(source) = std::str::from_utf8(data) else {
        return;
    };
    let Some(min) = rupal_asset::js_minify(source) else {
        return;
    };
    match rupal_asset::js_minify(&min) {
        Some(again) => assert_eq!(again, min, "minify is not idempotent\n--- source\n{source}"),
        None => panic!("minified output does not parse\n--- source\n{source}\n--- output\n{min}"),
    }
});
