//! The time zone select of the user edit form against PHP: the options of
//! `/user/2/edit` as admin on the reference site (`TimeZoneFormHelper::
//! getOptionsListByRegion(TRUE)`, PHP 8.5 with the system tzdata), in
//! order, with their optgroups (`tests/fixtures/timezone_options.json`).

use rupal_module_user::account_form::timezone_options;
use rupal_php_compat::Value;

fn flat(blank: bool) -> Vec<(Option<String>, String, String)> {
    let mut out = Vec::new();
    for (k, v) in timezone_options(blank).iter() {
        let key = String::from_utf8_lossy(&k.to_php_string()).into_owned();
        match v {
            Value::Array(group) => {
                for (gk, gv) in group.iter() {
                    out.push((
                        Some(key.clone()),
                        String::from_utf8_lossy(&gk.to_php_string()).into_owned(),
                        rupal_form::php::to_str(gv),
                    ));
                }
            }
            other => out.push((None, key, rupal_form::php::to_str(other))),
        }
    }
    out
}

#[test]
fn options_equal_php() {
    let fixture: Vec<(Option<String>, String, String)> =
        serde_json::from_str(include_str!("fixtures/timezone_options.json")).unwrap();
    assert_eq!(fixture.len(), 420);
    assert_eq!(flat(true), fixture);
    // The own account's form has no blank option.
    assert_eq!(flat(false), fixture[1..].to_vec());
}
