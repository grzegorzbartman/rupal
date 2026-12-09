//! Golden fixtures from PHP Drupal 12.0.0-rc1 (`tests/fixtures/generate.sh`).
//!
//! - `libraries.json.gz`: `library.discovery->getLibraryByName()` of every
//!   library of every extension, with `default_admin` and with `stark` active.
//! - `resolve.json.gz`: `asset.resolver` CSS and JS lists (aggregation off),
//!   `drupalSettings` of the libraries and `ajaxPageState.libraries` for page,
//!   single-library and random library sets.
//!
//! The inputs (`*.libraries.yml`, `*.info.yml`, component folders) are in
//! `tests/fixtures/web/` at their path below the Drupal root.
// The legacy Drupal-theme path: Twig templates of the Drupal source.
#![cfg(feature = "drupal-themes")]
// Integration test helpers are not covered by `allow-unwrap-in-tests`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use indexmap::IndexMap;
use rupal_asset::{
    ActiveTheme, AssetHooks, AssetResolver, AttachedAssets, DiscoveryConfig, ExtensionList,
    JsAsset, JsItem, LibraryAlterContext, LibraryDiscovery, LibraryDiscoveryParser, ThemeInfo,
    discover_components,
};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use serde_json::{Value as Json, json};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn load_gz(name: &str) -> Json {
    let file = std::fs::File::open(fixtures().join(name)).unwrap();
    let mut s = String::new();
    flate2::read::GzDecoder::new(file)
        .read_to_string(&mut s)
        .unwrap();
    serde_json::from_str(&s).unwrap()
}

/// The JSON form of `rupal_asset_plain()` in generate.php.
fn to_json(v: &Value) -> Json {
    match v {
        Value::Null => Json::Null,
        Value::Bool(b) => Json::Bool(*b),
        Value::Int(i) => json!(i),
        Value::Float(f) => serde_json::Number::from_f64(*f).map_or(Json::Null, Json::Number),
        Value::String(s) => Json::String(String::from_utf8_lossy(s).into_owned()),
        Value::Array(a) => array_to_json(a),
        other => json!({ "__object": format!("{other:?}") }),
    }
}

fn array_to_json(a: &PhpArray) -> Json {
    if a.is_empty() {
        return Json::Array(vec![]);
    }
    let is_list = a
        .iter()
        .enumerate()
        .all(|(i, (k, _))| *k == ArrayKey::Int(i as i64));
    if is_list {
        Json::Array(a.iter().map(|(_, v)| to_json(v)).collect())
    } else {
        let mut m = serde_json::Map::new();
        for (k, v) in a.iter() {
            let key = match k {
                ArrayKey::Int(i) => i.to_string(),
                ArrayKey::Str(s) => String::from_utf8_lossy(s).into_owned(),
            };
            m.insert(key, to_json(v));
        }
        Json::Object(m)
    }
}

/// `ckeditor5_library_info_alter()` and `ckeditor5_js_alter()` without the
/// locale module, with a default theme that has `ckeditor5-stylesheets: false`.
/// They move to the ckeditor5 module crate when it is ported.
#[derive(Debug)]
struct Ckeditor5;

fn append(libraries: &mut PhpArray, parents: &[&str], value: Value) {
    let mut cur = libraries.entry(parents[0]);
    for p in &parents[1..] {
        if !matches!(cur, Value::Array(_)) {
            *cur = Value::Array(PhpArray::new());
        }
        let Value::Array(a) = cur else { unreachable!() };
        cur = a.entry(*p);
    }
    if !matches!(cur, Value::Array(_)) {
        *cur = Value::Array(PhpArray::new());
    }
    let Value::Array(a) = cur else { unreachable!() };
    a.push(value);
}

fn set(libraries: &mut PhpArray, parents: &[&str], value: Value) {
    let mut v = Value::Array(std::mem::take(libraries));
    let keys: Vec<ArrayKey> = parents.iter().map(|p| ArrayKey::str(p)).collect();
    rupal_component::nested_array::set_value(&mut v, &keys, value, true).unwrap();
    let Value::Array(a) = v else { unreachable!() };
    *libraries = a;
}

impl AssetHooks for Ckeditor5 {
    fn library_info_alter(
        &self,
        libraries: &mut PhpArray,
        extension: &str,
        _ctx: &LibraryAlterContext<'_>,
    ) {
        if extension == "filter" {
            append(
                libraries,
                &["drupal.filter.admin", "dependencies"],
                Value::str("ckeditor5/internal.drupal.ckeditor5.filter.admin"),
            );
        }
        if extension == "ckeditor5" {
            let mut theme = PhpArray::new();
            theme.insert("theme", Value::Array(PhpArray::new()));
            let mut lib = PhpArray::new();
            lib.insert("css", Value::Array(theme));
            libraries.insert("internal.drupal.ckeditor5.stylesheets", Value::Array(lib));
        }
        if extension == "core" {
            set(
                libraries,
                &[
                    "drupal.dialog",
                    "css",
                    "component",
                    "modules/ckeditor5/css/ckeditor5.dialog.fix.css",
                ],
                Value::Array(PhpArray::new()),
            );
            set(
                libraries,
                &[
                    "drupal.dialog",
                    "js",
                    "modules/ckeditor5/js/ckeditor5.dialog.fix.js",
                ],
                Value::Array(PhpArray::new()),
            );
        }
    }

    fn js_alter(
        &self,
        js: &mut IndexMap<String, JsAsset>,
        _assets: &AttachedAssets,
        _resolver: &AssetResolver<'_>,
    ) {
        js.shift_remove("core/assets/vendor/ckeditor5/translation.js");
    }
}

/// The `ajaxPageState` part of `system_js_settings_build()` and
/// `system_js_settings_alter()`.
#[derive(Debug)]
struct System {
    theme: String,
}

impl AssetHooks for System {
    fn js_settings_build(
        &self,
        settings: &mut PhpArray,
        assets: &AttachedAssets,
        resolver: &AssetResolver<'_>,
    ) {
        let has_state = settings
            .get("ajaxPageState")
            .is_some_and(|v| !matches!(v, Value::Null));
        if has_state
            || resolver
                .libraries_with_dependencies(&assets.already_loaded)
                .unwrap()
                .iter()
                .any(|l| l == "core/drupal.ajax")
        {
            set(
                settings,
                &["ajaxPageState", "theme"],
                Value::str(&self.theme),
            );
        }
    }

    fn js_settings_alter(
        &self,
        settings: &mut PhpArray,
        assets: &AttachedAssets,
        resolver: &AssetResolver<'_>,
    ) {
        let has_state = settings
            .get("ajaxPageState")
            .is_some_and(|v| !matches!(v, Value::Null));
        let loaded = if has_state {
            vec![]
        } else {
            resolver
                .libraries_with_dependencies(&assets.already_loaded)
                .unwrap()
        };
        if has_state
            || loaded
                .iter()
                .any(|l| l == "core/drupal.ajax" || l == "core/drupal.htmx")
        {
            let libraries = resolver.ajax_page_state_libraries(assets).unwrap();
            set(
                settings,
                &["ajaxPageState", "libraries"],
                Value::str(&libraries),
            );
        }
    }
}

struct Site {
    discovery: LibraryDiscovery,
}

fn extension_path(web: &Path, name: &str) -> Option<String> {
    [
        "core/modules",
        "core/themes",
        "core/profiles",
        "modules/custom",
    ]
    .iter()
    .map(|d| format!("{d}/{name}"))
    .find(|p| web.join(p).is_dir())
}

fn site(meta: &Json, theme: &str, extra_themes: &[(String, String)]) -> Site {
    let web = fixtures().join("web");
    let mut extensions = ExtensionList::new();
    for m in meta["modules"].as_array().unwrap() {
        let m = m.as_str().unwrap();
        let path = extension_path(&web, m).unwrap_or_default();
        extensions.add_module(m, &path, 0);
    }
    let installed: Vec<&str> = meta["installed_themes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_str().unwrap())
        .collect();
    for t in ["default_admin", "stark"] {
        extensions.add_theme(t, &format!("core/themes/{t}"), installed.contains(&t));
    }
    for (name, path) in extra_themes {
        if !extensions.module_exists(name) && extensions.theme(name).is_none() {
            extensions.add_theme(name, path, false);
        }
    }
    let active = if theme == "synthetic" {
        // A theme "synthetic" in core/themes/stark (synthetic-theme.info.yml), base theme default_admin.
        let raw = std::fs::read(fixtures().join("synthetic-theme.info.yml")).unwrap();
        let Value::Array(info) = rupal_yaml::decode(&raw).unwrap() else {
            panic!("synthetic-theme.info.yml is not a map");
        };
        let info = ThemeInfo {
            name: "synthetic".to_owned(),
            path: "core/themes/stark".to_owned(),
            info,
        };
        let base = ThemeInfo::declared("default_admin").unwrap();
        ActiveTheme::new(&info, &[base])
    } else {
        let info = ThemeInfo::declared(theme).unwrap();
        ActiveTheme::new(&info, &[])
    };
    // PHP lists components of one provider in directory order (not sorted):
    // that order depends on the file system, so take it from PHP and check
    // that the set is the same.
    let mut components = discover_components(&web, &extensions);
    let php_order = strings(&meta["component_libraries"]);
    let mut got: Vec<String> = components.iter().map(|c| c.library_name()).collect();
    got.sort();
    let mut want = php_order.clone();
    want.sort();
    assert_eq!(got, want, "component set");
    components.sort_by_key(|c| php_order.iter().position(|l| *l == c.library_name()));
    let hooks: Vec<(String, Arc<dyn AssetHooks>)> = vec![
        ("ckeditor5".to_owned(), Arc::new(Ckeditor5)),
        (
            "system".to_owned(),
            Arc::new(System {
                theme: theme.to_owned(),
            }),
        ),
    ];
    let config = DiscoveryConfig::new(&web, meta["drupal_version"].as_str().unwrap());
    let parser = LibraryDiscoveryParser::new(config, extensions, active, hooks, components);
    Site {
        discovery: LibraryDiscovery::new(parser),
    }
}

#[test]
fn library_definitions_equal_php() {
    let data = load_gz("libraries.json.gz");
    let mut total = 0;
    let mut failures = Vec::new();
    for (theme, exts) in data["themes"].as_object().unwrap() {
        let site = site(&data, theme, &[]);
        for (ext, expected) in exts.as_object().unwrap() {
            let libs = site.discovery.libraries_by_extension(ext).unwrap();
            let names: Vec<&str> = libs.keys().map(String::as_str).collect();
            let want: Vec<&str> = expected["names"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_str().unwrap())
                .collect();
            if names != want {
                failures.push(format!("{theme} {ext}: names {names:?} != {want:?}"));
            }
            for (name, def) in expected["libraries"].as_object().unwrap() {
                total += 1;
                let got = libs.get(name).map(|l| array_to_json(&l.definition));
                if got.as_ref() != Some(def) {
                    failures.push(format!(
                        "{theme} {ext}/{name}:\n  rust {}\n  php  {}",
                        got.map(|g| g.to_string()).unwrap_or_default(),
                        def
                    ));
                }
            }
        }
    }
    eprintln!(
        "library definitions: {}/{total} equal",
        total - failures.len()
    );
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        failures
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert_eq!(total, 710);
}

fn strings(v: &Json) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect()
}

fn number(n: rupal_asset::Number) -> Json {
    to_json(&n.to_value())
}

fn js_json(items: &[JsItem]) -> (Vec<Json>, Option<String>) {
    let mut out = Vec::new();
    let mut compressed = None;
    for item in items {
        match item {
            JsItem::Settings(s) => {
                out.push(json!({"key": "drupalSettings", "type": "setting", "group": -200}));
                compressed = s
                    .get("ajaxPageState")
                    .and_then(|a| a.get("libraries"))
                    .and_then(|l| l.as_str().map(str::to_owned));
            }
            JsItem::File(f) => out.push(json!({
                "key": f.data,
                "data": f.data,
                "type": f.kind.as_str(),
                "group": number(f.group),
                "weight": number(f.weight),
                "preprocess": to_json(&f.preprocess),
                "minified": f.options.get("minified").map_or(Json::Null, to_json),
                "attributes": f.options.get("attributes").map_or(Json::Null, to_json),
                "version": f.options.get("version").map_or(Json::Null, to_json),
                "library": f.library,
            })),
        }
    }
    (out, compressed)
}

#[test]
fn resolved_assets_equal_php() {
    let data = load_gz("resolve.json.gz");
    let mut total = 0;
    let mut checks = 0;
    let mut failures: Vec<String> = Vec::new();
    let mut compressed_bytes_differ = 0;
    for (theme, rows) in data["themes"].as_object().unwrap() {
        let site = site(&data, theme, &[]);
        let resolver = AssetResolver::new(&site.discovery);
        for row in rows.as_array().unwrap() {
            total += 1;
            let source = row["source"].as_str().unwrap();
            assert!(row.get("error").is_none(), "PHP error in {source}");
            let libraries = strings(&row["libraries"]);
            let loaded = strings(&row["already_loaded"]);
            let assets = AttachedAssets::with_libraries(libraries.clone()).already_loaded(loaded);
            let mut check = |what: &str, got: Json, want: &Json| {
                checks += 1;
                if &got != want {
                    failures.push(format!(
                        "{theme} [{source}] {what}:\n  rust {got}\n  php  {want}"
                    ));
                }
            };
            check(
                "with_dependencies",
                json!(resolver.libraries_with_dependencies(&libraries).unwrap()),
                &row["with_dependencies"],
            );
            check(
                "minimal",
                json!(resolver.minimal_representative_subset(&libraries).unwrap()),
                &row["minimal"],
            );
            let css: Vec<Json> = resolver
                .css_assets(&assets)
                .unwrap()
                .iter()
                .map(|c| {
                    json!({
                        "key": c.data,
                        "data": c.data,
                        "type": c.kind.as_str(),
                        "group": number(c.group),
                        "weight": number(c.weight),
                        "media": to_json(&c.media),
                        "preprocess": to_json(&c.preprocess),
                        "library": c.library,
                    })
                })
                .collect();
            check("css", Json::Array(css), &row["css"]);
            check(
                "library_settings",
                array_to_json(&resolver.library_settings(&assets).unwrap()),
                &row["library_settings"],
            );
            let js = resolver.js_assets(&assets).unwrap();
            let (header, c1) = js_json(&js.header);
            let (footer, c2) = js_json(&js.footer);
            check("js_header", Json::Array(header), &row["js_header"]);
            check("js_footer", Json::Array(footer), &row["js_footer"]);
            let ajax = resolver.ajax_page_state_libraries(&assets).unwrap();
            check(
                "ajax_page_state_libraries",
                json!(ajax),
                &row["ajax_page_state_libraries"],
            );
            // The compressed value: zlib output of flate2 and PHP may differ in
            // bytes; both must decompress to the same list.
            let ours = rupal_component::url_helper::compress_query_parameter(ajax.as_bytes());
            let php = row["ajax_page_state_libraries_compressed_direct"]
                .as_str()
                .unwrap();
            if ours != php {
                compressed_bytes_differ += 1;
            }
            check(
                "ajax_page_state_libraries (uncompressed PHP value)",
                json!(String::from_utf8_lossy(
                    &rupal_component::url_helper::uncompress_query_parameter(php)
                )),
                &json!(ajax),
            );
            let in_settings = c1.or(c2);
            let php_in_settings = row
                .get("ajax_page_state_libraries_compressed")
                .and_then(Json::as_str)
                .map(str::to_owned);
            check(
                "drupalSettings.ajaxPageState.libraries present",
                json!(in_settings.is_some()),
                &json!(php_in_settings.is_some()),
            );
            if let (Some(a), Some(b)) = (in_settings, php_in_settings) {
                check(
                    "drupalSettings.ajaxPageState.libraries",
                    json!(String::from_utf8_lossy(
                        &rupal_component::url_helper::uncompress_query_parameter(&a)
                    )),
                    &json!(String::from_utf8_lossy(
                        &rupal_component::url_helper::uncompress_query_parameter(&b)
                    )),
                );
            }
        }
    }
    eprintln!(
        "resolver: {total} sets, {}/{checks} checks equal, compressed bytes differ in {compressed_bytes_differ}",
        checks - failures.len()
    );
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        failures
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert_eq!(total, 1060);
}

/// `buildByExtension()` of every `core/**/*.libraries.yml` (core itself
/// excluded: see the test above), also of disabled and test modules (the
/// parser treats them as themes), with `default_admin` active. Covers the
/// error cases of the test modules (missing license, positive JS weight,
/// invalid CSS nesting, invalid YAML, ...).
#[test]
fn every_core_libraries_file_parses_as_php() {
    let data = load_gz("parse.json.gz");
    let files = data["files"].as_array().unwrap();
    let extra: Vec<(String, String)> = files
        .iter()
        .map(|f| {
            (
                f["extension"].as_str().unwrap().to_owned(),
                f["path"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let site = site(&data, "default_admin", &extra);
    let parser = site.discovery.parser();
    let mut failures = Vec::new();
    let (mut libraries, mut errors) = (0, 0);
    for f in files {
        let ext = f["extension"].as_str().unwrap();
        let got = parser.build_by_extension(ext);
        match (&got, f.get("error")) {
            (Ok(libs), None) => {
                let want = &f["libraries"];
                let names: Vec<String> = libs
                    .iter()
                    .map(|(k, _)| match k {
                        ArrayKey::Int(i) => i.to_string(),
                        ArrayKey::Str(s) => String::from_utf8_lossy(s).into_owned(),
                    })
                    .collect();
                if names != strings(&f["names"]) {
                    failures.push(format!("{ext}: names {names:?}"));
                }
                for (name, def) in want.as_object().unwrap() {
                    libraries += 1;
                    let got = libs.get(name.as_str()).map(to_json);
                    if got.as_ref() != Some(def) {
                        failures.push(format!(
                            "{ext}/{name}:\n  rust {}\n  php  {def}",
                            got.map(|g| g.to_string()).unwrap_or_default()
                        ));
                    }
                }
            }
            (Err(e), Some(class)) => {
                errors += 1;
                if e.php_class() != class.as_str().unwrap() {
                    failures.push(format!("{ext}: error {} != {class}", e.php_class()));
                }
                // YAML parser messages are not compared (rupal-yaml has its own).
                if e.php_class() != r"Drupal\Core\Asset\Exception\InvalidLibraryFileException"
                    && e.to_string() != f["message"].as_str().unwrap()
                {
                    failures.push(format!(
                        "{ext}: message\n  rust {e}\n  php  {}",
                        f["message"]
                    ));
                }
            }
            (got, want) => failures.push(format!("{ext}: rust {got:?}, php error {want:?}")),
        }
    }
    eprintln!(
        "core libraries files: {} files, {libraries} libraries, {errors} errors, {} differences",
        files.len(),
        failures.len()
    );
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        failures
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert_eq!(files.len(), 94);
}

/// `asset.resolver` over a discovery that sees every core libraries file
/// (test modules: attributes, external files, header JS, JS weights).
#[test]
fn every_core_library_resolves_as_php() {
    let data = load_gz("parse.json.gz");
    let files = data["files"].as_array().unwrap();
    let extra: Vec<(String, String)> = files
        .iter()
        .map(|f| {
            (
                f["extension"].as_str().unwrap().to_owned(),
                f["path"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let site = site(&data, "default_admin", &extra);
    let resolver = AssetResolver::new(&site.discovery);
    let rows = data["resolve"].as_array().unwrap();
    let mut failures = Vec::new();
    for row in rows {
        let libraries = strings(&row["libraries"]);
        let assets = AttachedAssets::with_libraries(libraries.clone());
        let css = resolver.css_assets(&assets);
        let js = resolver.js_assets(&assets);
        if let Some(class) = row.get("error") {
            let got = css.err().or(js.err()).map(|e| e.php_class());
            if got != class.as_str() {
                failures.push(format!("{libraries:?}: error {got:?} != {class}"));
            }
            continue;
        }
        let css: Vec<Json> = css
            .unwrap()
            .iter()
            .map(|c| {
                json!({
                    "data": c.data,
                    "type": c.kind.as_str(),
                    "group": number(c.group),
                    "weight": number(c.weight),
                    "media": to_json(&c.media),
                    "preprocess": to_json(&c.preprocess),
                    "library": c.library,
                })
            })
            .collect();
        let js = js.unwrap();
        for (what, got, want) in [
            ("css", Json::Array(css), &row["css"]),
            (
                "js_header",
                Json::Array(js_json(&js.header).0),
                &row["js_header"],
            ),
            (
                "js_footer",
                Json::Array(js_json(&js.footer).0),
                &row["js_footer"],
            ),
        ] {
            if &got != want {
                failures.push(format!(
                    "{libraries:?} {what}:\n  rust {got}\n  php  {want}"
                ));
            }
        }
    }
    eprintln!(
        "all core libraries: {} sets, {} differences",
        rows.len(),
        failures.len()
    );
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        failures
            .iter()
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert_eq!(rows.len(), 452);
}
