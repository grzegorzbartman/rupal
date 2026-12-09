//! `ElementInfoManager::getInfo()` of the 25 form element types equals PHP's
//! (`site`: with default_admin's `hook_element_info_alter()`).

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use rupal_render::ElementInfoManager;
use rupal_render::php_json::array_to_json;

#[test]
fn element_info_matches_php() {
    let fixture = common::load("element_info.json");
    let mut info = ElementInfoManager::with_core();
    rupal_form::element_info::register(&mut info);
    rupal_form::element_info::default_admin_alter(&mut info);
    let mut failures = Vec::new();
    let types = fixture.as_object().unwrap();
    for (t, v) in types {
        let rust = common::canon(&array_to_json(&info.get_info(t)));
        let php = common::canon(&v["site"]);
        if rust != php {
            failures.push(format!(
                "{t}: {}",
                common::first_diff(&php, &rust).unwrap_or_default()
            ));
        }
    }
    println!(
        "element info: {}/{} equal",
        types.len() - failures.len(),
        types.len()
    );
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(types.len(), 25);
}
