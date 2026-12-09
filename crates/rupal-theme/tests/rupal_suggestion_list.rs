//! A `#theme` list in a Rupal theme: the first hook
//! of the list that has its own Rupal template wins, as Drupal's theme
//! registry registers a theme's suggestion templates. Views passes such a
//! list for every field (`views_view_field__<view>__<field>`, ...,
//! `views_view_field`); rupal_admin's status markers depend on it.

// Test helpers outside #[test] functions are not covered by clippy.toml allow-*-in-tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::Arc;

use rupal_php_compat::{PhpArray, Value};
use rupal_render::{CallbackRegistry, Element, ElementInfoManager, Renderer, ThemeManager};
use rupal_theme::{ActiveTheme, TwigThemeManager};

fn manager(override_dir: Option<std::path::PathBuf>) -> TwigThemeManager {
    let data = common::load("registry.json");
    let templates = rupal_template::Templates::new("rupal_base")
        .unwrap()
        .with_override_dir(override_dir);
    TwigThemeManager::new(
        ActiveTheme {
            name: "rupal_base".to_owned(),
            path: data["themes"]["stark"]["path"].as_str().unwrap().to_owned(),
            regions: Vec::new(),
        },
        common::build_registry("stark"),
        HashMap::new(),
        Vec::new(),
    )
    .with_rupal_templates(Arc::new(templates))
}

fn item_list(theme: &[&str]) -> Element {
    let mut a = PhpArray::new();
    let mut hooks = PhpArray::new();
    for h in theme {
        hooks.push(Value::str(h));
    }
    a.insert("#theme", Value::Array(hooks));
    let mut items = PhpArray::new();
    items.push(Value::str("one"));
    a.insert("#items", Value::Array(items));
    Element::from_php(&a).unwrap()
}

#[tokio::test]
async fn a_suggestion_with_a_template_wins_in_a_theme_list() {
    let dir = std::env::temp_dir().join(format!("rupal-suggestion-list-{}", std::process::id()));
    let templates = dir.join("rupal_base").join("templates");
    std::fs::create_dir_all(&templates).unwrap();
    std::fs::write(
        templates.join("item-list--claro-test.html.jinja"),
        "suggestion:{% for k, i in items|items %}{{ i.value }}{% endfor %}",
    )
    .unwrap();
    let m = manager(Some(dir.clone()));
    assert!(m.has_hook("item_list"));
    assert!(m.has_hook("item_list__claro_test"));
    // No template for this suggestion, and no registered base hook here.
    assert!(!m.has_hook("item_list__other"));
    assert!(!m.has_hook("no_such_hook__claro_test"));
    let renderer = Renderer::builder()
        .element_info(ElementInfoManager::with_core())
        .callbacks(CallbackRegistry::with_core())
        .theme(Arc::new(m))
        .build();
    let mut el = item_list(&["item_list__claro_test", "item_list"]);
    let out = renderer.render_in_isolation(&mut el).await.unwrap();
    assert_eq!(out.trim(), "suggestion:one");
    // Without the template the list falls back to the base hook's template.
    let mut el = item_list(&["item_list__other", "item_list"]);
    let out = renderer.render_in_isolation(&mut el).await.unwrap();
    assert!(!out.contains("suggestion:"), "{out}");
    assert!(out.contains("one"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_twig_theme_keeps_the_registry_only() {
    let data = common::load("registry.json");
    let m = TwigThemeManager::new(
        ActiveTheme {
            name: "stark".to_owned(),
            path: data["themes"]["stark"]["path"].as_str().unwrap().to_owned(),
            regions: Vec::new(),
        },
        common::build_registry("stark"),
        HashMap::new(),
        Vec::new(),
    );
    assert!(m.has_hook("item_list"));
    assert!(!m.has_hook("item_list__claro_test"));
}

fn table(rows: PhpArray) -> Element {
    let mut a = PhpArray::new();
    a.insert("#theme", Value::str("table"));
    let mut header = PhpArray::new();
    header.insert("alias", Value::str("Alias"));
    header.insert("path", Value::str("Path"));
    a.insert("#header", Value::Array(header));
    a.insert("#rows", Value::Array(rows));
    Element::from_php(&a).unwrap()
}

fn cells(alias: &str, path: &str) -> PhpArray {
    let mut c = PhpArray::new();
    c.insert("alias", Value::str(alias));
    // A cell with a render array.
    let mut markup = PhpArray::new();
    markup.insert("#markup", Value::str(path));
    let mut cell = PhpArray::new();
    cell.insert("data", Value::Array(markup));
    c.insert("path", Value::Array(cell));
    c
}

/// `#rows` keyed by entity IDs (1, 2, ...) printed one empty `<tr>`
/// per row in a Rupal theme; keys 0, 1 and string keys printed the cells.
#[tokio::test]
async fn table_rows_keyed_by_ids_print_their_cells() {
    let renderer = Renderer::builder()
        .element_info(ElementInfoManager::with_core())
        .callbacks(CallbackRegistry::with_core())
        .theme(Arc::new(manager(None)))
        .build();
    for keys in [[0i64, 1], [1, 2], [7, 3]] {
        // Plain rows and rows with the `data` wrapper and attributes; the
        // keys as integers and as the ID strings of a database row (PHP
        // makes `$rows["1"]` the integer key 1).
        for (wrapped, string_keys) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut rows = PhpArray::new();
            for (n, k) in keys.iter().enumerate() {
                let c = cells(&format!("a{n}"), &format!("p{n}"));
                let row = if wrapped {
                    let mut r = PhpArray::new();
                    r.insert("data", Value::Array(c));
                    let mut class = PhpArray::new();
                    class.push(Value::str("warning"));
                    r.insert("class", Value::Array(class));
                    r
                } else {
                    c
                };
                if string_keys {
                    rows.insert(k.to_string().as_str(), Value::Array(row));
                } else {
                    rows.insert(*k, Value::Array(row));
                }
            }
            let mut el = table(rows);
            let out = renderer.render_in_isolation(&mut el).await.unwrap();
            for n in 0..2 {
                assert!(
                    out.contains(&format!(">a{n}<")) && out.contains(&format!(">p{n}<")),
                    "keys {keys:?} wrapped {wrapped}: {out}"
                );
            }
            if wrapped {
                assert!(out.contains("warning"), "keys {keys:?}: {out}");
            }
        }
    }
}
