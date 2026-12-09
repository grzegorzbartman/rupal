//! Aggregation goldens:
//! - `fixtures/aggregate/js-min.json.gz`: the JS optimizer against Peast's
//!   compact renderer (sources included);
//! - `fixtures/aggregate/aggregates.json.gz`: aggregate URLs of the CSS and
//!   JS tags and the bodies that `CssAssetController` / `JsAssetController`
//!   deliver, for the admin page library sets of `fixtures/pages.json`
//!   (hash salt `rupal-aggregate-fixture`). The file contents go into the
//!   hashes and bodies: this test needs a Drupal 12.0.0-rc1 root
//!   (`RUPAL_AGG_DOCROOT` or the oracle tier's Drupal source,
//!   `rupal_test_support::drupal_root()`) and is skipped without one.
//!
//! Regenerate: `fixtures/aggregate/generate.sh` as root.
// The legacy Drupal-theme path: Twig templates of the Drupal source.
#![cfg(feature = "drupal-themes")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Read;
use std::path::{Path, PathBuf};

use rupal_asset::{
    ActiveTheme, AggregateContext, AggregateKind, AssetResolver, AttachedAssets, Delivery,
    DiscoveryConfig, ExtensionList, JsItem, LibraryDiscovery, LibraryDiscoveryParser, ThemeInfo,
    discover_components,
};
use sha2::Digest;

/// A Drupal 12.0.0-rc1 root: `RUPAL_AGG_DOCROOT`, else the oracle tier's
/// Drupal source (a recorded skip without one).
fn docroot() -> Option<PathBuf> {
    if rupal_test_support::mode() != rupal_test_support::Mode::Off
        && let Some(p) = std::env::var_os("RUPAL_AGG_DOCROOT").map(PathBuf::from)
        && p.join("core/core.libraries.yml").is_file()
    {
        return Some(p);
    }
    rupal_test_support::drupal_root()
}

fn strings(v: &serde_json::Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect()
}

fn discovery(web: &Path, meta: &serde_json::Value) -> LibraryDiscovery {
    let path = |name: &str| {
        ["core/modules", "core/themes", "core/profiles"]
            .iter()
            .map(|d| format!("{d}/{name}"))
            .find(|p| web.join(p).is_dir())
            .unwrap_or_default()
    };
    let mut extensions = ExtensionList::new();
    for m in strings(&meta["modules"]) {
        extensions.add_module(&m, &path(&m), 0);
    }
    let installed = strings(&meta["installed_themes"]);
    for t in ["default_admin", "stark"] {
        extensions.add_theme(
            t,
            &format!("core/themes/{t}"),
            installed.iter().any(|i| i == t),
        );
    }
    let info = ThemeInfo::declared("default_admin").unwrap();
    let active = ActiveTheme::new(&info, &[]);
    let mut components = discover_components(web, &extensions);
    let php_order = strings(&meta["component_libraries"]);
    components.sort_by_key(|c| php_order.iter().position(|l| *l == c.library_name()));
    let config = DiscoveryConfig::new(web, meta["drupal_version"].as_str().unwrap());
    LibraryDiscovery::new(LibraryDiscoveryParser::new(
        config,
        extensions,
        active,
        Vec::new(),
        components,
    ))
}

fn load_fixture(name: &str) -> serde_json::Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let mut s = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(&path).unwrap())
        .read_to_string(&mut s)
        .unwrap();
    serde_json::from_str(&s).unwrap()
}

/// Libraries that the ckeditor5 module alters on the PHP site (Rupal has no
/// ckeditor5 hooks yet): sets that load them are skipped.
fn ckeditor_altered(l: &str) -> bool {
    l.starts_with("ckeditor5/") || l == "core/drupal.dialog" || l == "filter/drupal.filter.admin"
}

#[test]
fn aggregates_equal_php() {
    let Some(web) = docroot() else {
        return;
    };
    let meta = load_fixture("libraries.json.gz");
    let data = load_fixture("aggregate/aggregates.json.gz");
    let discovery = discovery(&web, &meta);
    let resolver = AssetResolver::new(&discovery);
    let ctx = AggregateContext {
        docroot: web.clone(),
        hash_salt: data["salt"].as_str().unwrap().as_bytes().to_vec(),
        theme: data["theme"].as_str().unwrap().to_owned(),
        language: "en".to_owned(),
        assets_url: "/sites/default/files".to_owned(),
    };
    let (mut sets, mut skipped, mut tag_fail) = (0, 0, Vec::new());
    let mut urls: Vec<String> = Vec::new();
    for set in data["sets"].as_array().unwrap() {
        let libraries = strings(&set["libraries"]);
        let loaded = strings(&set["already_loaded"]);
        let all = resolver
            .libraries_with_dependencies(&[libraries.clone(), loaded.clone()].concat())
            .unwrap();
        if all.iter().any(|l| ckeditor_altered(l)) {
            skipped += 1;
            continue;
        }
        sets += 1;
        // The generator's resolver has a NullBackend cache: each set gets
        // its own `exclude` (no first-request arguments are kept).
        discovery.clear_aggregate_query_args();
        let assets = AttachedAssets::with_libraries(libraries).already_loaded(loaded);
        let css: Vec<String> = resolver
            .css_assets_optimized(&assets, &ctx)
            .unwrap()
            .into_iter()
            .map(|a| a.data)
            .collect();
        let js = resolver.js_assets_optimized(&assets, &ctx).unwrap();
        let files = |l: &[JsItem]| -> Vec<String> {
            l.iter()
                .filter_map(|i| match i {
                    JsItem::File(f) => Some(f.data.clone()),
                    JsItem::Settings(_) => None,
                })
                .collect()
        };
        let got = [css, files(&js.header), files(&js.footer)];
        let want = [
            strings(&set["css"]),
            strings(&set["header"]),
            strings(&set["footer"]),
        ];
        if got != want {
            tag_fail.push(format!(
                "{}:\n  rust {got:?}\n  php  {want:?}",
                set["source"]
            ));
        }
        for u in want.concat() {
            if u.contains("/files/css/css_") || u.contains("/files/js/js_") {
                urls.push(u);
            }
        }
    }
    urls.sort();
    urls.dedup();
    let mut body_fail = Vec::new();
    for url in &urls {
        let want = &data["bodies"][url];
        let (path, query) = url.split_once('?').unwrap();
        let (kind, file_name) = if let Some(f) = path.strip_prefix("/sites/default/files/css/") {
            (AggregateKind::Css, f)
        } else {
            (
                AggregateKind::Js,
                path.strip_prefix("/sites/default/files/js/").unwrap(),
            )
        };
        let query = rupal_component::php::parse_str(query.as_bytes());
        match resolver
            .deliver_aggregate(kind, file_name, &query, &ctx)
            .unwrap()
        {
            Delivery::Aggregate(body) => {
                let sha = format!("{:x}", sha2::Sha256::digest(&body));
                if want["status"] != 200 || want["sha256"].as_str() != Some(sha.as_str()) {
                    body_fail.push(format!(
                        "{file_name}: rust {} bytes, php {} bytes",
                        body.len(),
                        want["length"]
                    ));
                }
            }
            other => body_fail.push(format!("{file_name}: rust {other:?}")),
        }
    }
    println!(
        "aggregate tags: {}/{sets} sets equal ({skipped} skipped: ckeditor5 alters); bodies: {}/{} equal",
        sets - tag_fail.len(),
        urls.len() - body_fail.len(),
        urls.len()
    );
    assert!(tag_fail.is_empty(), "{}", tag_fail.join("\n"));
    assert!(body_fail.is_empty(), "{}", body_fail.join("\n"));
}

/// PHP caches the optimized asset lists per set of libraries to load
/// (`cache.data` `css:...`/`js:...`, tag `library_info`): the `exclude` of
/// the aggregate URLs is the one of the first request for that set, even
/// when a later request has other already loaded libraries (the
/// `openMediaLibrary` response. A new
/// discovery (PHP: a cache clear) computes it again.
#[test]
fn aggregate_exclude_is_kept_per_library_set_like_php_cache() {
    let Some(web) = docroot() else {
        return;
    };
    let meta = load_fixture("libraries.json.gz");
    let ctx = AggregateContext {
        docroot: web.clone(),
        hash_salt: b"salt".to_vec(),
        theme: "default_admin".to_owned(),
        language: "en".to_owned(),
        assets_url: "/sites/default/files".to_owned(),
    };
    let libraries = vec!["views/views.module".to_owned()];
    let first = vec!["big_pipe/big_pipe".to_owned(), "core/normalize".to_owned()];
    let second = vec!["core/normalize".to_owned()];
    let urls = |discovery: &LibraryDiscovery, loaded: &[String]| -> Vec<String> {
        let resolver = AssetResolver::new(discovery);
        let assets =
            AttachedAssets::with_libraries(libraries.clone()).already_loaded(loaded.to_vec());
        assert_eq!(
            resolver.libraries_to_load(&assets, Some("css")).unwrap(),
            ["views/views.module"],
            "the precondition: the same libraries to load"
        );
        resolver
            .css_assets_optimized(&assets, &ctx)
            .unwrap()
            .into_iter()
            .map(|a| a.data)
            .collect()
    };
    let exclude = |u: &[String]| -> Vec<String> {
        let q = u[0].split_once("exclude=").unwrap().1;
        let q = q.split('&').next().unwrap();
        let raw = rupal_component::url_helper::uncompress_query_parameter(q);
        String::from_utf8(raw)
            .unwrap()
            .split(',')
            .map(str::to_owned)
            .collect()
    };
    let shared = discovery(&web, &meta);
    let a = urls(&shared, &first);
    assert_eq!(exclude(&a), ["big_pipe/big_pipe", "core/normalize"]);
    // Same set, other already loaded libraries: the first exclude.
    assert_eq!(urls(&shared, &second), a);
    // A fresh discovery (a cache clear): the request's own exclude.
    let fresh = urls(&discovery(&web, &meta), &second);
    assert_eq!(exclude(&fresh), ["core/normalize"]);
    // reset() is the cache clear of a kept discovery.
    shared.reset();
    assert_eq!(urls(&shared, &second), fresh);
}

fn load(name: &str) -> serde_json::Value {
    load_fixture(&format!("aggregate/{name}"))
}

#[test]
fn js_minify_like_peast() {
    let data = load("js-min.json.gz");
    let mut failed = Vec::new();
    let cases = data.as_array().unwrap();
    for case in cases {
        let path = case["path"].as_str().unwrap();
        let source = case["source"].as_str().unwrap();
        let want = case["min"].as_str();
        let got = rupal_asset::js_minify(source);
        if got.as_deref() != want {
            let at = match (&got, want) {
                (Some(g), Some(w)) => {
                    let i = g
                        .bytes()
                        .zip(w.bytes())
                        .position(|(a, b)| a != b)
                        .unwrap_or(g.len().min(w.len()));
                    let from = i.saturating_sub(60);
                    format!(
                        "at {i}:\n  rust: {}\n  php:  {}",
                        &g[from..(i + 60).min(g.len())],
                        &w[from..(i + 60).min(w.len())]
                    )
                }
                (None, _) => "rust: parse error".to_owned(),
                (Some(_), None) => "php: parse error".to_owned(),
            };
            failed.push(format!("{path} {at}"));
        }
    }
    println!(
        "JsOptimizer: {}/{} files equal",
        cases.len() - failed.len(),
        cases.len()
    );
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
