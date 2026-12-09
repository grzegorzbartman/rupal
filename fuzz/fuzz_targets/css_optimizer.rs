//! The CSS optimizer (`CssOptimizer::processCss()`, `rewriteFileURI()`,
//! `@import` hoisting): no panic, bounded work.
#![no_main]

use std::path::Path;

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let css = String::from_utf8_lossy(data);
    // A docroot without files: `@import` of a missing file gives "".
    let docroot = Path::new("/nonexistent-rupal-fuzz-docroot");
    let processed = rupal_asset::css_process(&css, "core/misc", docroot);
    let _ = rupal_asset::css_hoist_imports(processed.as_bytes());
    let _ = rupal_asset::css_rewrite_file_uri("core/themes/olivero/css/", &css);
});
