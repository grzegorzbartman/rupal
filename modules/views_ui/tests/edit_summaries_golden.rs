//! Golden test: the edit page's option summaries and handler labels of every
//! display of the default views equal PHP's (`fixtures/edit_summaries.json`,
//! made by `fixtures/edit_summaries.php` on a standard scratch site).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_module_views_ui::summary::{Display, SummaryContext, handler_summary, options_summary};
use rupal_php_compat::{PhpArray, Value};

fn view(id: &str) -> PhpArray {
    let path = format!(
        "{}/../views/tests/fixtures/site_views/views.view.{id}.yml",
        env!("CARGO_MANIFEST_DIR")
    );
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    match rupal_yaml::decode(&raw).unwrap() {
        Value::Array(a) => a,
        _ => panic!("not a map"),
    }
}

fn perm(p: &str) -> Option<String> {
    Some(
        match p {
            "access content overview" => "Access the Content overview page",
            "access files overview" => "Access the Files overview page",
            "access content" => "View published content",
            "administer users" => "Administer users",
            "access block library" => "Access the Content blocks overview page",
            "access site reports" => "View site reports",
            _ => return None,
        }
        .to_owned(),
    )
}

fn view_mode(_entity: &str, mode: &str) -> Option<String> {
    Some(
        match mode {
            "teaser" => "Teaser",
            "full" => "Full content",
            "rss" => "RSS",
            _ => return None,
        }
        .to_owned(),
    )
}

#[test]
fn summaries_equal_php() {
    let golden: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/edit_summaries.json")).unwrap();
    let ctx = SummaryContext {
        permission_title: &perm,
        view_mode_label: &view_mode,
        multilingual: false,
        role_label: &|_| None,
    };
    let mut diffs = Vec::new();
    let mut checked = 0;
    for (id, displays) in golden.as_object().unwrap() {
        let v = view(id);
        for (display_id, expect) in displays.as_object().unwrap() {
            let d = Display::new(&v, display_id).unwrap();
            let (_, options) = options_summary(&d, &ctx);
            let got: Vec<&str> = options.iter().map(|o| o.key.as_str()).collect();
            let want: Vec<&str> = expect["options"]
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            let mut got_sorted = got.clone();
            got_sorted.sort_unstable();
            let mut want_sorted = want.clone();
            want_sorted.sort_unstable();
            if got_sorted != want_sorted {
                diffs.push(format!("{id}/{display_id} keys: {got:?} != {want:?}"));
            }
            for o in &options {
                let Some(e) = expect["options"].get(&o.key) else {
                    continue;
                };
                checked += 1;
                let check =
                    |what: &str, got: Option<&str>, want: Option<&str>, diffs: &mut Vec<String>| {
                        if got != want {
                            diffs.push(format!(
                                "{id}/{display_id} {} {what}: {got:?} != {want:?}",
                                o.key
                            ));
                        }
                    };
                check("value", Some(&o.value), e["value"].as_str(), &mut diffs);
                check(
                    "setting",
                    o.setting.as_deref(),
                    e["setting"].as_str(),
                    &mut diffs,
                );
                check("title", Some(&o.title), e["title"].as_str(), &mut diffs);
                check(
                    "category",
                    Some(&o.category),
                    e["category"].as_str(),
                    &mut diffs,
                );
                check("desc", o.desc.as_deref(), e["desc"].as_str(), &mut diffs);
                let links: Vec<(String, String)> = e["links"]
                    .as_object()
                    .map(|m| {
                        m.iter()
                            .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
                            .collect()
                    })
                    .unwrap_or_default();
                if links != o.links {
                    diffs.push(format!(
                        "{id}/{display_id} {} links: {:?} != {links:?}",
                        o.key, o.links
                    ));
                }
                let defaulted = d.is_defaulted(&o.key);
                if Some(defaulted) != e["defaulted"].as_bool() {
                    diffs.push(format!(
                        "{id}/{display_id} {} defaulted: {defaulted}",
                        o.key
                    ));
                }
            }
            for (handler_type, items) in expect["handlers"].as_object().unwrap() {
                if let Some(t) = handler_type.strip_suffix(":defaulted") {
                    let plural = rupal_module_views_ui::summary::handler_type(t).unwrap().0;
                    if Some(d.is_defaulted(plural)) != items.as_bool() {
                        diffs.push(format!("{id}/{display_id} {t} defaulted"));
                    }
                    continue;
                }
                let have = d.handlers(handler_type);
                for (hid, e) in items.as_object().unwrap() {
                    checked += 1;
                    let Some(Value::Array(item)) = have.get(hid.as_str()) else {
                        diffs.push(format!("{id}/{display_id} {handler_type} {hid}: missing"));
                        continue;
                    };
                    let s = handler_summary(&d, handler_type, item);
                    if Some(s.label.as_str()) != e["label"].as_str()
                        || Some(s.summary.as_str()) != e["summary"].as_str()
                    {
                        diffs.push(format!(
                            "{id}/{display_id} {handler_type} {hid}: ({:?}, {:?}) != ({}, {})",
                            s.label, s.summary, e["label"], e["summary"]
                        ));
                    }
                }
            }
            if d.uses_fields() != expect["uses_fields"].as_bool().unwrap() {
                diffs.push(format!("{id}/{display_id} uses_fields"));
            }
        }
    }
    assert!(
        diffs.is_empty(),
        "{} of {checked} differ:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}
