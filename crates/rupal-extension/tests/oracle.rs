//! Oracle tests of the core declarations: every declared extension, route, permission, link and plugin
//! definition equals Drupal 12.0.0-rc1's YAML.
//!
//! Opt-in: they read the Drupal source through
//! `rupal_test_support::drupal_root()` (a visible skip without it). The
//! attribute and entity routes are compared with PHP's router dump
//! (`crates/rupal-routing/tests/fixtures/routes*.json`), always.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// The YAML comparison runs with the `drupal-themes` feature (the Drupal theme
// declarations are complete only there).
#![cfg_attr(not(feature = "drupal-themes"), allow(dead_code))]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rupal_extension::{Definition, Extension, ExtensionPath, RouteSource};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

fn read_yaml(path: &Path) -> Option<Value> {
    let raw = std::fs::read(path).ok()?;
    Some(rupal_yaml::decode(&raw).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
}

fn key_text(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

fn php_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(String::from_utf8_lossy(s).into_owned()),
        Value::Int(i) => Some(i.to_string()),
        Value::Float(f) => Some(rupal_php_compat::format_php_float(*f)),
        Value::Bool(true) => Some("1".into()),
        Value::Bool(false) => Some(String::new()),
        _ => None,
    }
}

fn string_list(v: Option<&Value>) -> Vec<String> {
    match v {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.iter().filter_map(|(_, v)| php_string(v)).collect(),
        Some(v) => php_string(v).into_iter().collect(),
    }
}

fn arr(v: Option<&Value>) -> PhpArray {
    v.and_then(Value::as_array).cloned().unwrap_or_default()
}

fn core_dir(root: &Path, ext: &Extension) -> PathBuf {
    match ext.path {
        ExtensionPath::Core(p) => root.join("core").join(p),
        ExtensionPath::Root(p) => root.join(p),
    }
}

/// Every `*.info.yml` of core (without tests): `(name, path below core/)`.
fn info_files(base: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        let file = p.file_name().unwrap().to_string_lossy().into_owned();
        if p.is_dir() {
            if !matches!(file.as_str(), "tests" | "node_modules" | "vendor") {
                info_files(base, &p, out);
            }
        } else if let Some(name) = file.strip_suffix(".info.yml") {
            let rel = dir
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            out.push((name.to_owned(), rel));
        }
    }
}

#[derive(Default)]
struct Tally(BTreeMap<&'static str, (usize, usize)>);

impl Tally {
    fn check(&mut self, kind: &'static str, ok: bool, what: impl FnOnce() -> String) {
        let e = self.0.entry(kind).or_default();
        e.1 += 1;
        if ok {
            e.0 += 1;
        } else {
            eprintln!("DIFFERENT {kind}: {}", what());
        }
    }

    fn report(&self) {
        let mut failed = false;
        for (kind, (ok, n)) in &self.0 {
            println!("oracle {kind}: {ok}/{n} equal");
            failed |= ok != n;
        }
        assert!(!failed, "declarations differ from Drupal's YAML");
    }
}

fn definitions_equal(
    t: &mut Tally,
    kind: &'static str,
    declared: &[Definition],
    file: &Path,
    skip: &[&str],
) {
    let yaml = read_yaml(file).map(|v| arr(Some(&v))).unwrap_or_default();
    t.check("definition counts", declared.len() == yaml.len(), || {
        format!(
            "{}: {} declared, {} in YAML",
            file.display(),
            declared.len(),
            yaml.len()
        )
    });
    for ((k, v), d) in yaml.iter().zip(declared) {
        let mut want = arr(Some(v));
        for s in skip {
            want.remove(*s);
        }
        t.check(kind, key_text(k) == d.id && want == d.to_array(), || {
            format!("{}: {}", file.display(), d.id)
        });
    }
}

#[test]
#[cfg(feature = "drupal-themes")]
fn declarations_equal_drupal_yaml() {
    let Some(root) = rupal_test_support::drupal_root() else {
        return;
    };
    let core = root.join("core");
    let mut t = Tally::default();

    // Extensions: the same names, kinds and paths as the info files.
    let mut files = Vec::new();
    info_files(&core, &core, &mut files);
    files.sort();
    let declared: Vec<(String, String)> = rupal_extension::core()
        .iter()
        .map(|e| {
            let ExtensionPath::Core(p) = e.path else {
                panic!("{}: a core extension below core/", e.name)
            };
            (e.name.to_owned(), p.to_owned())
        })
        .collect();
    t.check("extensions", files == declared, || {
        format!("{files:?} != {declared:?}")
    });

    for ext in rupal_extension::core() {
        let dir = core_dir(&root, ext);
        let n = ext.name;

        let info = read_yaml(&dir.join(format!("{n}.info.yml"))).unwrap();
        t.check("info", info == Value::Array(ext.info_array()), || {
            n.to_owned()
        });
        t.check(
            "info type",
            info.get("type").and_then(Value::as_str) == Some(ext.kind.as_str()),
            || n.to_owned(),
        );

        // Routes of the routing file, in file order, then aliases and
        // callbacks.
        let routing = read_yaml(&dir.join(format!("{n}.routing.yml")))
            .map(|v| arr(Some(&v)))
            .unwrap_or_default();
        let statics: Vec<_> = ext
            .routes
            .iter()
            .filter(|r| r.source == RouteSource::Static)
            .collect();
        let mut yaml_routes = Vec::new();
        let mut yaml_aliases = Vec::new();
        let mut callbacks = Vec::new();
        for (k, v) in routing.iter() {
            let name = key_text(k);
            if name == "route_callbacks" {
                callbacks = string_list(Some(v));
            } else if v.get("alias").is_some() {
                yaml_aliases.push((name, v.clone()));
            } else {
                yaml_routes.push((name, v.clone()));
            }
        }
        t.check("route counts", statics.len() == yaml_routes.len(), || {
            format!(
                "{n}: {} declared, {} in YAML",
                statics.len(),
                yaml_routes.len()
            )
        });
        for ((name, v), r) in yaml_routes.iter().zip(&statics) {
            let reqs: Vec<(String, String)> = arr(v.get("requirements"))
                .iter()
                .map(|(k, v)| (key_text(k), php_string(v).unwrap()))
                .collect();
            let declared_reqs: Vec<(String, String)> = r
                .requirements
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
            let equal = *name == r.name
                && v.get("path").and_then(php_string).as_deref() == Some(r.path)
                && arr(v.get("defaults")) == r.defaults_array()
                && reqs == declared_reqs
                && arr(v.get("options")) == r.options_array()
                && v.get("host").and_then(php_string).unwrap_or_default() == r.host
                && v.get("condition").and_then(php_string).unwrap_or_default() == r.condition
                && string_list(v.get("methods")) == r.methods
                && string_list(v.get("schemes")) == r.schemes;
            t.check("routes", equal, || format!("{n}: {name}"));
        }
        t.check(
            "route counts",
            yaml_aliases.len() == ext.route_aliases.len(),
            || n.to_owned(),
        );
        for ((name, v), a) in yaml_aliases.iter().zip(ext.route_aliases) {
            let equal = *name == a.name
                && v.get("alias").and_then(php_string).as_deref() == Some(a.target)
                && v.get("deprecated").is_some() == a.deprecated.is_some();
            t.check("route aliases", equal, || format!("{n}: {name}"));
        }
        t.check("route callbacks", callbacks == ext.route_callbacks, || {
            n.to_owned()
        });

        // Permissions.
        let perms = read_yaml(&dir.join(format!("{n}.permissions.yml")))
            .map(|v| arr(Some(&v)))
            .unwrap_or_default();
        let mut yaml_perms = Vec::new();
        let mut pcallbacks = Vec::new();
        for (k, v) in perms.iter() {
            let name = key_text(k);
            if name == "permission_callbacks" {
                pcallbacks = string_list(Some(v));
            } else {
                yaml_perms.push((name, v.clone()));
            }
        }
        t.check(
            "permission counts",
            yaml_perms.len() == ext.permissions.len(),
            || n.to_owned(),
        );
        for ((name, v), p) in yaml_perms.iter().zip(ext.permissions) {
            let mut want = arr(Some(v));
            if want.get("restrict access") == Some(&Value::Bool(false)) {
                want.remove("restrict access");
            }
            let mut got = p.to_array();
            // Key order of the YAML entry does not matter to the readers.
            let sorted = |a: &mut PhpArray| {
                let mut e: Vec<_> = a.iter().cloned().collect();
                e.sort_by(|x, y| x.0.cmp(&y.0));
                let mut o = PhpArray::new();
                for (k, v) in e {
                    o.insert(k, v);
                }
                *a = o;
            };
            sorted(&mut want);
            sorted(&mut got);
            t.check("permissions", *name == p.name && want == got, || {
                format!("{n}: {name}")
            });
        }
        t.check(
            "permission callbacks",
            pcallbacks == ext.permission_callbacks,
            || n.to_owned(),
        );

        // YAML plugin discoveries.
        for (kind, suffix, declared) in [
            ("menu links", "links.menu", ext.menu_links),
            ("local tasks", "links.task", ext.local_tasks),
            ("local actions", "links.action", ext.local_actions),
            ("contextual links", "links.contextual", ext.contextual_links),
            ("breakpoints", "breakpoints", ext.breakpoints),
            ("ckeditor5 plugins", "ckeditor5", ext.ckeditor5_plugins),
            ("icon packs", "icons", ext.icon_packs),
        ] {
            definitions_equal(
                &mut t,
                kind,
                declared,
                &dir.join(format!("{n}.{suffix}.yml")),
                &[],
            );
        }

        // Components (`$schema` is not declared).
        for c in ext.components {
            let file = dir.join(c.dir).join(format!("{}.component.yml", c.name));
            let mut want = read_yaml(&file).map(|v| arr(Some(&v))).unwrap_or_default();
            want.remove("$schema");
            t.check(
                "components",
                want == rupal_extension::val::to_array(c.def),
                || file.display().to_string(),
            );
        }
        let count = walk_count(&dir.join("components"), ".component.yml");
        t.check("definition counts", count == ext.components.len(), || {
            format!("{n}: {count} component files")
        });

        // Cache bins of the services file.
        let mut bins = Vec::new();
        if let Some(services) = read_yaml(&dir.join(format!("{n}.services.yml")))
            .and_then(|v| v.get("services").and_then(Value::as_array).cloned())
        {
            for (id, def) in services.iter() {
                let tagged = def
                    .get("tags")
                    .and_then(Value::as_array)
                    .is_some_and(|tags| {
                        tags.iter().any(|(_, t)| {
                            t.get("name").and_then(Value::as_str) == Some("cache.bin")
                        })
                    });
                if tagged && let Some(bin) = key_text(id).strip_prefix("cache.") {
                    bins.push(bin.to_owned());
                }
            }
        }
        t.check("cache bins", bins == ext.cache_bins, || n.to_owned());
    }
    t.report();
}

fn walk_count(dir: &Path, suffix: &str) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| {
            let p = e.path();
            if p.is_dir() {
                walk_count(&p, suffix)
            } else {
                usize::from(p.to_string_lossy().ends_with(suffix))
            }
        })
        .sum()
}

/// The attribute and entity routes against PHP's router dump (the
/// fixtures of rupal-routing): path, requirements, methods and the scalar
/// defaults are equal. Runs always (committed PHP goldens).
#[test]
fn generated_routes_equal_php_router() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rupal-routing/tests/fixtures");
    let mut php: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    let mut attribute: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    for f in [
        "routes.json",
        "routes_media.json",
        "routes_content_moderation.json",
        "routes_content_moderation_media.json",
    ] {
        let data: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join(f)).unwrap()).unwrap();
        for r in data["routes"].as_array().into_iter().flatten() {
            php.insert(r["name"].as_str().unwrap().to_owned(), r.clone());
        }
        for r in data["attribute_discovery"]["routes"]
            .as_array()
            .into_iter()
            .flatten()
        {
            attribute.insert(r["name"].as_str().unwrap().to_owned(), r.clone());
        }
    }
    let mut t = Tally::default();
    let mut missing = Vec::new();
    for ext in rupal_extension::core() {
        for r in ext.routes {
            let (kind, source) = match r.source {
                RouteSource::Static => continue,
                RouteSource::Attribute => ("attribute routes", &attribute),
                RouteSource::Dynamic => ("dynamic routes", &php),
            };
            let Some(p) = source.get(r.name) else {
                // The workspace entity routes came from a scratch site's
                // dump (`routes_workspaces.json`) that is not committed.
                missing.push(r.name);
                continue;
            };
            let reqs: Vec<(String, String)> = p["requirements"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned()))
                .collect();
            let declared_reqs: Vec<(String, String)> = r
                .requirements
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
            let methods: Vec<&str> = p["methods"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .collect();
            let defaults = r.defaults_array();
            let scalars_equal = p["defaults"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(_, v)| v.is_string())
                .all(|(k, v)| defaults.get(k.as_str()).and_then(Value::as_str) == v.as_str());
            let equal = p["path"].as_str() == Some(r.path)
                && reqs == declared_reqs
                && methods == r.methods
                && scalars_equal;
            t.check(kind, equal, || format!("{}: {}", ext.name, r.name));
        }
    }
    println!(
        "not in the committed PHP dumps ({}): {}",
        missing.len(),
        missing.join(", ")
    );
    assert!(missing.iter().all(|m| m.contains("workspace")));
    t.report();
}
