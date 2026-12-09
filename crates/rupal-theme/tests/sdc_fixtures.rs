//! Single-directory components and icons against
//! PHP Drupal 12.0.0-rc1 (`tests/fixtures/sdc/sdc.json`, made by
//! `tests/fixtures/sdc/generate.sh`): `#type component`, components included
//! and embedded by templates, `#type icon` for every icon of the navigation
//! pack, `icon()`, and the icon packs of the test module `icon_test` (path,
//! svg, svg_sprite extractors). Output bytes and the bubbled `#attached`
//! must be equal.
//!
//! Templates, components and icons are read from the Drupal source
//! (`RUPAL_DRUPAL_ROOT`, default `tmp/drupal`); the test is skipped without it.
// The legacy Drupal-theme path: Twig templates of the Drupal source.
#![cfg(feature = "drupal-themes")]
// Test helpers outside #[test] functions are not covered by clippy.toml allow-*-in-tests.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use rupal_php_compat::{PhpArray, Value};
use rupal_render::php_json::{array_to_json, value_from_json};
use rupal_render::{CallbackRegistry, Element, ElementInfoManager, Renderer};
use rupal_theme::component::ComponentRegistry;
use rupal_theme::icon::IconPackManager;
use rupal_theme::{ActiveTheme, TwigThemeManager};
use serde_json::Value as Json;

/// A PHP golden that only these oracle tests read (excluded from the
/// standalone repository).
fn oracle_load(name: &str) -> Option<Json> {
    rupal_test_support::oracle_fixture(&common::fixtures().join(name))?;
    Some(common::load(name))
}

fn drupal_root() -> Option<PathBuf> {
    rupal_test_support::drupal_root_with("core/modules/navigation/navigation.icons.yml")
}

const ICON_TEST: &str = "core/modules/system/tests/modules/icon_test";

fn setup(root: &std::path::Path) -> (Renderer, Arc<TwigThemeManager>) {
    setup_theme(root, "default_admin", "core/themes/default_admin")
}

fn setup_theme(
    root: &std::path::Path,
    theme_name: &str,
    theme_path: &str,
) -> (Renderer, Arc<TwigThemeManager>) {
    let modules = vec![
        ("system".to_owned(), "core/modules/system".to_owned()),
        (
            "navigation".to_owned(),
            "core/modules/navigation".to_owned(),
        ),
    ];
    let mut themes = vec![(
        "default_admin".to_owned(),
        "core/themes/default_admin".to_owned(),
    )];
    if theme_name != "default_admin" {
        themes.push((theme_name.to_owned(), theme_path.to_owned()));
    }
    let components = Arc::new(
        ComponentRegistry::discover(root, &modules, &themes).with_active_theme(theme_name, &[]),
    );
    let mut icons = IconPackManager::discover(root, &modules, &themes);
    // icon_test is not enabled: its packs are added like the PHP script does.
    let raw = std::fs::read(root.join(ICON_TEST).join("icon_test.icons.yml")).unwrap();
    let Value::Array(packs) = rupal_yaml::decode(&raw).unwrap() else {
        panic!("icon_test.icons.yml");
    };
    for (k, def) in packs.iter() {
        let id = String::from_utf8_lossy(&k.to_php_string()).into_owned();
        let Value::Array(def) = def else { continue };
        let mut d = def.clone();
        d.insert("id", Value::str(&id));
        d.insert("provider", Value::str("icon_test"));
        icons.add_pack(&id, ICON_TEST, d);
    }
    let theme = TwigThemeManager::new(
        ActiveTheme {
            name: theme_name.to_owned(),
            path: theme_path.to_owned(),
            regions: Vec::new(),
        },
        common::build_registry("default_admin"),
        HashMap::new(),
        vec!["system".to_owned(), "navigation".to_owned()],
    )
    .with_drupal_templates(root.to_path_buf())
    .with_components(components)
    .with_icons(Arc::new(icons));
    let theme = Arc::new(theme);
    let mut callbacks = CallbackRegistry::with_core();
    theme.register_component_callbacks(&mut callbacks);
    let renderer = Renderer::builder()
        .element_info(ElementInfoManager::with_core())
        .callbacks(callbacks)
        .theme(theme.clone())
        .build();
    (renderer, theme)
}

fn input(j: &Json) -> PhpArray {
    match value_from_json(j) {
        Value::Array(a) => a,
        _ => PhpArray::new(),
    }
}

/// PHP encodes empty arrays as `{}` in the fixture.
fn normalize(j: &Json) -> Json {
    match j {
        Json::Object(o) if o.is_empty() => Json::Array(Vec::new()),
        Json::Object(o) => Json::Object(o.iter().map(|(k, v)| (k.clone(), normalize(v))).collect()),
        Json::Array(a) => Json::Array(a.iter().map(normalize).collect()),
        other => other.clone(),
    }
}

/// Renders the `results` of a fixture; returns (passed, failures).
async fn render_results(
    renderer: &Renderer,
    theme: &TwigThemeManager,
    results: &[Json],
) -> (usize, Vec<String>) {
    let mut passed = 0;
    let mut failures = Vec::new();
    for php in results {
        let name = php["name"].as_str().unwrap();
        theme.reset_seen_ids();
        let mut el = Element::from_php(&input(&php["input"])).unwrap();
        let out = match renderer.render_in_isolation(&mut el).await {
            Ok(o) => o,
            Err(e) => {
                failures.push(format!("{name}: error {e}"));
                continue;
            }
        };
        let attached = el
            .attached
            .as_ref()
            .map(array_to_json)
            .unwrap_or(Json::Null);
        let mut diffs = Vec::new();
        if out != php["output"].as_str().unwrap() {
            diffs.push(format!(
                "output\n    php:  {:?}\n    rust: {out:?}",
                php["output"].as_str().unwrap()
            ));
        }
        if normalize(&attached) != normalize(&php["attached"]) {
            diffs.push(format!("attached php {} rust {attached}", php["attached"]));
        }
        if diffs.is_empty() {
            passed += 1;
        } else {
            failures.push(format!("{name}: {}", diffs.join("\n  ")));
        }
    }
    (passed, failures)
}

#[tokio::test]
async fn components_and_icons_match_php() {
    let Some(root) = drupal_root() else {
        return;
    };
    let Some(data) = oracle_load("sdc/sdc.json") else {
        return;
    };
    let (renderer, theme) = setup(&root);
    let results = data["results"].as_array().unwrap();
    let (passed, mut failures) = render_results(&renderer, &theme, results).await;
    // icon_test packs: the icons each extractor finds and their renders.
    let mut icon_passed = 0;
    let mut icon_total = 0;
    for (pack, expected) in data["icon_test"].as_object().unwrap() {
        let php_icons = expected["icons"].as_array().unwrap();
        let mut php_ids: Vec<&str> = php_icons
            .iter()
            .map(|i| i["id"].as_str().unwrap())
            .collect();
        php_ids.sort_unstable();
        let mut el_ids = Vec::new();
        for icon in php_icons {
            icon_total += 1;
            let full = icon["id"].as_str().unwrap();
            el_ids.push(full.to_owned());
            let (_, icon_id) = full.split_once(':').unwrap();
            let mut a = PhpArray::new();
            a.insert("#type", Value::str("icon"));
            a.insert("#pack_id", Value::str(pack));
            a.insert("#icon_id", Value::str(icon_id));
            let mut el = Element::from_php(&a).unwrap();
            let out = renderer
                .render_in_isolation(&mut el)
                .await
                .unwrap_or_else(|e| format!("error {e}"));
            let want = icon["output"].as_str().unwrap_or("");
            if out == want {
                icon_passed += 1;
            } else {
                failures.push(format!(
                    "icon {full}\n    php:  {want:?}\n    rust: {out:?}"
                ));
            }
        }
        let _ = el_ids;
    }
    println!(
        "sdc: {passed}/{} renders identical (output, #attached); icon_test: {icon_passed}/{icon_total}",
        results.len()
    );
    for f in &failures {
        println!("  {f}");
    }
    assert!(failures.is_empty(), "{} failures", failures.len());
}

/// The umami theme's components (a theme provider, `componentMetadata.path`
/// with `source()`, empty template blocks, a slot without a block):
/// `tests/fixtures/sdc/sdc-umami.json` from a demo_umami scratch site.
#[tokio::test]
async fn umami_components_match_php() {
    let Some(root) = drupal_root() else {
        return;
    };
    let Some(data) = oracle_load("sdc/sdc-umami.json") else {
        return;
    };
    let (renderer, theme) = setup_theme(&root, "umami", "core/profiles/demo_umami/themes/umami");
    let results = data["results"].as_array().unwrap();
    let (passed, failures) = render_results(&renderer, &theme, results).await;
    println!("umami: {passed}/{} renders identical", results.len());
    for f in &failures {
        println!("  {f}");
    }
    assert!(failures.is_empty(), "{} failures", failures.len());
}

/// The icons that each icon_test pack finds (IDs, sources, groups) equal
/// PHP's `discoverIcons()`.
#[test]
fn icon_discovery_matches_php() {
    let Some(root) = drupal_root() else {
        return;
    };
    let Some(data) = oracle_load("sdc/sdc.json") else {
        return;
    };
    let raw = std::fs::read(root.join(ICON_TEST).join("icon_test.icons.yml")).unwrap();
    let Value::Array(packs) = rupal_yaml::decode(&raw).unwrap() else {
        panic!("icon_test.icons.yml");
    };
    let mut icons = IconPackManager::discover(&root, &[], &[]);
    for (k, def) in packs.iter() {
        let id = String::from_utf8_lossy(&k.to_php_string()).into_owned();
        let Value::Array(def) = def else { continue };
        icons.add_pack(&id, ICON_TEST, def.clone());
    }
    for (pack, expected) in data["icon_test"].as_object().unwrap() {
        let mut php: Vec<(String, String, Json)> = expected["icons"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| {
                (
                    i["id"].as_str().unwrap().to_owned(),
                    i["source"].as_str().unwrap().to_owned(),
                    i["group"].clone(),
                )
            })
            .collect();
        let mut rust: Vec<(String, String, Json)> = icons
            .icons(pack)
            .into_iter()
            .map(|(id, d)| {
                (
                    format!("{pack}:{id}"),
                    d.source,
                    d.group.map_or(Json::Null, Json::String),
                )
            })
            .collect();
        php.sort_by(|a, b| (&a.0, &a.1, a.2.to_string()).cmp(&(&b.0, &b.1, b.2.to_string())));
        rust.sort_by(|a, b| (&a.0, &a.1, a.2.to_string()).cmp(&(&b.0, &b.1, b.2.to_string())));
        assert_eq!(rust, php, "pack {pack}");
    }
}

#[test]
fn library_names() {
    let Some(root) = drupal_root() else {
        return;
    };
    let Some(data) = oracle_load("sdc/sdc.json") else {
        return;
    };
    let reg = ComponentRegistry::discover(
        &root,
        &[(
            "navigation".to_owned(),
            "core/modules/navigation".to_owned(),
        )],
        &[],
    );
    for id in ["toolbar-button", "title", "badge", "message"] {
        let d = reg.find(&format!("navigation:{id}")).unwrap();
        let lib = d.library_name();
        let short = lib.strip_prefix("core/").unwrap();
        assert!(data["libraries"].get(short).is_some(), "{lib}");
    }
    let _ = array_to_json(&PhpArray::new());
}
