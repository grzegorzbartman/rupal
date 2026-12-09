//! Golden test: `EditorManager::getAttachments()` of the standard
//! profile's formats against PHP Drupal 12.0.0-rc1.
//!
//! Fixture `fixtures/attachments_standard.json`: on the reference site
//! (standard profile), `drush php:eval 'print
//! json_encode(\Drupal::service("plugin.manager.editor")->getAttachments(["basic_html",
//! "restricted_html", "full_html", "plain_text"]), JSON_PRETTY_PRINT);'`
//! with the CSRF tokens of the upload URLs replaced by `[token]`.
//! The config comes from `core/profiles/standard/config/install` and the
//! plugin definitions from `core/modules/ckeditor5/ckeditor5.ckeditor5.yml`
//! of `RUPAL_DRUPAL_ROOT` (or `tmp/drupal`); without it the test is skipped
//! (it prints why).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// Keep the ckeditor5 plugin linked.
use rupal_module_ckeditor5 as _;

use std::path::PathBuf;

use rupal_page::{PageConfig, PageContext};
use rupal_php_compat::{PhpArray, Value};
use serde_json::Value as J;

fn drupal_root() -> Option<PathBuf> {
    rupal_test_support::drupal_root_with("core/modules/ckeditor5/ckeditor5.ckeditor5.yml")
}

fn context(root: &std::path::Path) -> PageContext {
    let install = root.join("core/profiles/standard/config/install");
    let mut config = PageConfig::default();
    for name in [
        "editor.editor.basic_html",
        "editor.editor.full_html",
        "filter.format.basic_html",
        "filter.format.restricted_html",
        "filter.format.full_html",
        "filter.format.plain_text",
    ] {
        let file = install.join(format!("{name}.yml"));
        let file = if file.is_file() {
            file
        } else {
            root.join(format!("core/modules/filter/config/install/{name}.yml"))
        };
        let raw = std::fs::read(file).unwrap();
        let Value::Array(data) = rupal_yaml::decode(&raw).unwrap() else {
            panic!("{name}");
        };
        config.objects.insert(name.to_owned(), data);
    }
    PageContext {
        config,
        site_root: root.to_path_buf(),
        modules: [
            "ckeditor5",
            "editor",
            "filter",
            "system",
            "user",
            "node",
            "field",
        ]
        .map(str::to_owned)
        .to_vec(),
        ..PageContext::default()
    }
}

fn mask_tokens(v: &mut J) {
    match v {
        J::String(s) => {
            if let Some(i) = s.find("?token=") {
                s.truncate(i);
                s.push_str("?token=[token]");
            }
        }
        J::Array(a) => a.iter_mut().for_each(mask_tokens),
        J::Object(o) => o.values_mut().for_each(mask_tokens),
        _ => {}
    }
}

#[test]
fn attachments_of_the_standard_formats_equal_php() {
    let Some(root) = drupal_root() else {
        return;
    };
    let ctx = context(&root);
    let ids: Vec<String> = ["basic_html", "restricted_html", "full_html", "plain_text"]
        .map(str::to_owned)
        .to_vec();
    let mut out: PhpArray = rupal_module_editor::element::attachments(&ctx, &ids).unwrap();
    let csrf = out
        .remove(rupal_module_editor::element::CSRF_SETTINGS)
        .expect("the upload URLs have CSRF placeholders");
    let Value::Array(csrf) = csrf else {
        panic!("csrf");
    };
    let paths: Vec<String> = csrf
        .iter()
        .map(|(_, v)| v.as_str().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(
        paths,
        [
            "ckeditor5/upload-image/basic_html",
            "ckeditor5/upload-image/full_html"
        ]
    );
    let mut rust: J = serde_json::from_str(&rupal_page::json::encode(&Value::Array(out))).unwrap();
    mask_tokens(&mut rust);
    let golden: J = serde_json::from_str(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/attachments_standard.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_string_pretty(&rust).unwrap(),
        serde_json::to_string_pretty(&golden).unwrap()
    );
}

#[test]
fn standard_xss_filter_removes_dangerous_tags_only() {
    let Some(root) = drupal_root() else {
        return;
    };
    let ctx = context(&root);
    let basic = rupal_module_filter::TextFormat::from_config(
        ctx.config.get("filter.format.basic_html").unwrap(),
    );
    let full = rupal_module_filter::TextFormat::from_config(
        ctx.config.get("filter.format.full_html").unwrap(),
    );
    // basic_html has filter_html: Standard::filterXss() runs.
    let out = rupal_module_editor::xss::filter_xss(
        &ctx,
        "<p onclick=\"x()\">Hi <script>alert(1)</script><span>s</span></p>",
        Some(&basic),
        None,
    )
    .unwrap();
    assert_eq!(out.as_deref(), Some("<p>Hi alert(1)<span>s</span></p>"));
    // full_html has no HTML restrictor and no original format: no filter.
    assert_eq!(
        rupal_module_editor::xss::filter_xss(&ctx, "<script>x</script>", Some(&full), None)
            .unwrap(),
        None
    );
    // Switching from basic_html to full_html: filtered.
    assert_eq!(
        rupal_module_editor::xss::filter_xss(&ctx, "<script>x</script>", Some(&full), Some(&basic))
            .unwrap()
            .as_deref(),
        Some("x")
    );
}
