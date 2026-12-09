//! Config schema parity with PHP Drupal 12.0.0-rc1 (golden fixtures from
//! `tests/fixtures/schema/generate.sh`).
//!
//! - definitions: `serialize(getDefinition($type))` for all core types.
//! - site-*: resolved types, violations of the active config and of seeded
//!   mutations, for the MySQL and PostgreSQL reference sites.
//!
//! The registry is built from the Rust declarations of the linked crates:
//! the definitions and the cast run without the Drupal source. The
//! site checks (file checks of validation), the comparison of the
//! declarations with the YAML files and the types of the default config
//! that Rupal does not ship (`demo_umami`, `package_manager`) need the Drupal
//! source (`tmp/drupal` of the main checkout, or `RUPAL_DRUPAL_ROOT`);
//! without it they print a note and pass.
// Integration test helpers use unwrap.
#![allow(clippy::unwrap_used)]

mod linked;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use base64::Engine;
use rupal_config::schema::{SchemaRegistry, TypedConfig, ValidationServices, Violation, validate};
use rupal_php_compat::{ArrayKey, PhpArray, Value, serialize, unserialize};
use serde_json::Value as Json;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/schema")
}

fn read_gz(name: &str) -> Json {
    let file = std::fs::File::open(fixtures().join(name)).unwrap();
    let mut s = String::new();
    flate2::read::GzDecoder::new(file)
        .read_to_string(&mut s)
        .unwrap();
    serde_json::from_str(&s).unwrap()
}

/// `THEME_DEFAULT_REGIONS` is `ThemeExtensionList::$defaults['regions']`
/// (keys, labels and order), read from the PHP source.
#[test]
fn theme_default_regions_are_php_defaults() {
    let Some(core) = core_dir() else {
        return;
    };
    let php =
        std::fs::read_to_string(core.join("lib/Drupal/Core/Extension/ThemeExtensionList.php"))
            .unwrap();
    let start = php.find("'regions' => [").unwrap();
    let end = start + php[start..].find("],").unwrap();
    let pairs: Vec<(String, String)> = php[start..end]
        .lines()
        .skip(1)
        .filter_map(|l| {
            let (k, v) = l.trim().trim_end_matches(',').split_once(" => ")?;
            Some((
                k.trim_matches('\'').to_owned(),
                v.trim_matches('\'').to_owned(),
            ))
        })
        .collect();
    let ours: Vec<(String, String)> = rupal_config::schema::THEME_DEFAULT_REGIONS
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    assert_eq!(ours, pairs);
}

/// The Drupal `core/` folder of the oracle tier (a recorded skip without it).
fn core_dir() -> Option<PathBuf> {
    rupal_test_support::drupal_core()
}

fn b64_value(s: &str) -> Value {
    let bytes = base64::engine::general_purpose::STANDARD.decode(s).unwrap();
    unserialize(&bytes).unwrap()
}

fn b64_bytes(s: &str) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD.decode(s).unwrap()
}

/// The types of `package_manager` (out of scope): not declared.
const OUT_OF_SCOPE_TYPES: [&str; 2] = ["package_name", "package_manager.settings"];

/// All types of the Rust declarations, resolved, equal PHP's
/// `getDefinition()` of every core type (623 types of 82 files in PHP, without
/// the 2 types of the one `package_manager` file).
#[test]
fn all_core_type_definitions_match_php() {
    linked::assert_linked();
    let fixture = read_gz("definitions.json.gz");
    let registry = SchemaRegistry::declared_all(&[]);
    let php_types: Vec<String> = fixture["types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_str().unwrap().to_string())
        .filter(|t| !OUT_OF_SCOPE_TYPES.contains(&t.as_str()))
        .collect();
    assert_eq!(php_types.len(), 621);
    assert_eq!(
        registry.files().len() + 1,
        fixture["files"].as_array().unwrap().len()
    );
    let rust_types = registry.type_names();
    // Same names in the same discovery order.
    assert_eq!(rust_types, php_types, "type names");
    let mut same = 0;
    let mut different = Vec::new();
    for type_name in &php_types {
        let php = b64_bytes(fixture["definitions"][type_name].as_str().unwrap());
        let rust = serialize(&Value::Array(registry.get_definition(type_name).unwrap()));
        if rust == php {
            same += 1;
        } else {
            different.push(type_name.clone());
        }
    }
    eprintln!("definitions: {same}/{} identical", php_types.len());
    assert!(different.is_empty(), "different definitions: {different:?}");
}

/// The extension and collection of a default config file path relative to
/// `core/` (`modules/node/config/install/node.settings.yml`).
fn shipped(path: &str) -> Option<(String, rupal_config::default_config::Collection)> {
    use rupal_config::default_config::Collection;
    let parts: Vec<&str> = path.split('/').collect();
    let (ext, collection) = match parts.as_slice() {
        ["config", c, _] => ("core", *c),
        [_, ext, "config", c, _] => (*ext, *c),
        _ => return None,
    };
    let c = match collection {
        "install" => Collection::Install,
        "optional" => Collection::Optional,
        _ => return None,
    };
    Some((ext.to_owned(), c))
}

/// The resolved type of each element of all core default config
/// (`config/install`, `config/optional`), with the all-core schema: the
/// default config that Rupal's crates ship without the Drupal source,
/// with the demo profile `demo_umami`, the rest (`package_manager`)
/// with it.
#[test]
fn core_default_config_types_match_php() {
    linked::assert_linked();
    let core = core_dir();
    let fixture = read_gz("definitions.json.gz");
    let registry = SchemaRegistry::declared_all(&[]);
    let entries = fixture["default_config"].as_array().unwrap();
    let mut same = 0;
    let mut different = Vec::new();
    let (mut from_crates, mut skipped, mut changed) = (0, 0, 0);
    // Objects whose shape Rupal changed on purpose: the demo profile's
    // `hero` style maps `sizes` on the responsive_image breakpoint instead of
    // the `umami` theme's breakpoints.
    const RUPAL_CHANGED: &[&str] = &["responsive_image.styles.hero"];
    for e in entries {
        let name = e["name"].as_str().unwrap();
        let path = e["path"].as_str().unwrap();
        let ext = shipped(path);
        if ext.as_ref().is_some_and(|(x, _)| x == "package_manager") {
            skipped += 1;
            continue;
        }
        let embedded = ext.and_then(|(x, c)| {
            rupal_config::default_config::objects(&x, c)
                .unwrap()
                .into_iter()
                .find(|(n, _)| n == name)
                .map(|(_, d)| Value::Array(d))
        });
        let data = match (embedded, &core) {
            (Some(d), _) => {
                from_crates += 1;
                d
            }
            (None, Some(core)) => {
                let raw = std::fs::read(core.join(path)).unwrap();
                rupal_yaml::decode(&raw).unwrap()
            }
            (None, None) => {
                skipped += 1;
                continue;
            }
        };
        let php: Vec<(String, String)> = e["types"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                (
                    path_string(t[0].as_array().unwrap()),
                    t[1].as_str().unwrap().to_string(),
                )
            })
            .collect();
        let rust: Vec<(String, String)> =
            TypedConfig::create_from_name_and_data(&registry, name, &data)
                .map(|t| {
                    t.types()
                        .into_iter()
                        .map(|(p, t)| (p.join("."), t))
                        .collect()
                })
                .unwrap_or_default();
        if rust == php {
            same += 1;
        } else if RUPAL_CHANGED.contains(&name) {
            changed += 1;
        } else {
            different.push(name.to_string());
        }
    }
    eprintln!(
        "default config types: {same}/{} ({from_crates} from the crates, {skipped} skipped, {changed} changed by Rupal)",
        entries.len()
    );
    assert!(different.is_empty(), "different: {different:?}");
    // Every object of the in-scope extensions comes from a crate.
    assert_eq!(changed, RUPAL_CHANGED.len());
    // Every object of the in-scope extensions comes from a crate (212), and
    // the 204 Drupal-named objects of the demo profile.
    assert_eq!(
        from_crates, 416,
        "the objects of the in-scope extensions come from the crates"
    );
}

/// Plugin IDs with the interfaces they implement, and the fallback ID.
type PluginManager = (BTreeMap<String, Vec<String>>, Option<String>);

/// Fake services from the PHP site data.
struct FakeServices {
    plugins: BTreeMap<String, PluginManager>,
    config_names: Vec<String>,
    modules: Vec<String>,
    themes: Vec<String>,
    available: BTreeMap<String, Vec<String>>,
    install_profile: Option<String>,
    bundles: BTreeMap<String, Vec<String>>,
    choices: BTreeMap<String, Vec<Value>>,
    config_entity_prefixes: Vec<(String, String)>,
    regions: BTreeMap<String, Vec<String>>,
    field_counts: BTreeMap<String, i64>,
    stream_wrappers: Vec<String>,
    drupal_root: PathBuf,
    /// The site's text formats (`FilterFormat::load()` of ckeditor5's
    /// constraints).
    formats: BTreeMap<String, PhpArray>,
}

fn strings(j: &Json) -> Vec<String> {
    j.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

impl FakeServices {
    fn from_json(s: &Json) -> Self {
        let mut plugins = BTreeMap::new();
        for (manager, data) in s["plugins"].as_object().unwrap() {
            let mut ids = BTreeMap::new();
            if let Some(map) = data["ids"].as_object() {
                for (id, ifaces) in map {
                    ids.insert(id.clone(), strings(ifaces));
                }
            }
            plugins.insert(
                manager.clone(),
                (ids, data["fallback"].as_str().map(str::to_string)),
            );
        }
        let map_of = |j: &Json| -> BTreeMap<String, Vec<String>> {
            j.as_object()
                .map(|o| o.iter().map(|(k, v)| (k.clone(), strings(v))).collect())
                .unwrap_or_default()
        };
        let mut choices = BTreeMap::new();
        for (k, v) in s["choices"].as_object().unwrap() {
            if let Some(b) = v.as_str()
                && let Value::Array(a) = b64_value(b)
            {
                choices.insert(
                    k.trim_start_matches('\\').to_string(),
                    a.iter().map(|(_, v)| v.clone()).collect(),
                );
            }
        }
        Self {
            plugins,
            config_names: strings(&s["config_names"]),
            modules: strings(&s["modules"]),
            themes: strings(&s["themes"]),
            available: map_of(&s["available"]),
            install_profile: s["install_profile"].as_str().map(str::to_string),
            bundles: map_of(&s["bundles"]),
            choices,
            config_entity_prefixes: s["config_entity_prefixes"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
                .collect(),
            regions: map_of(&s["regions"]),
            field_counts: s["field_counts"]
                .as_object()
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| (k.clone(), v.as_i64().unwrap()))
                        .collect()
                })
                .unwrap_or_default(),
            stream_wrappers: strings(&s["stream_wrappers"]),
            // Set by check_site() when it has the Drupal source.
            drupal_root: PathBuf::new(),
            formats: BTreeMap::new(),
        }
    }
}

impl ValidationServices for FakeServices {
    fn has_plugin_manager(&self, manager: &str) -> bool {
        self.plugins.contains_key(manager)
    }
    fn plugin_exists(&self, manager: &str, plugin_id: &str) -> bool {
        self.plugins
            .get(manager)
            .is_some_and(|(ids, _)| ids.contains_key(plugin_id))
    }
    fn fallback_plugin_id(&self, manager: &str, _plugin_id: &str) -> Option<String> {
        self.plugins.get(manager).and_then(|(_, f)| f.clone())
    }
    fn plugin_implements(&self, manager: &str, plugin_id: &str, interface: &str) -> bool {
        self.plugins
            .get(manager)
            .and_then(|(ids, _)| ids.get(plugin_id))
            .is_some_and(|i| i.iter().any(|x| x == interface))
    }
    fn config_names(&self, prefix: &str) -> Vec<String> {
        self.config_names
            .iter()
            .filter(|n| n.starts_with(prefix))
            .cloned()
            .collect()
    }
    fn module_exists(&self, name: &str) -> bool {
        self.modules.iter().any(|m| m == name)
    }
    fn theme_exists(&self, name: &str) -> bool {
        self.themes.iter().any(|m| m == name)
    }
    fn extension_available(&self, extension_type: &str, name: &str) -> bool {
        self.available
            .get(extension_type)
            .is_some_and(|l| l.iter().any(|m| m == name))
    }
    fn install_profile(&self) -> Option<String> {
        self.install_profile.clone()
    }
    fn bundles(&self, entity_type_id: &str) -> Vec<String> {
        self.bundles
            .get(entity_type_id)
            .cloned()
            .unwrap_or_default()
    }
    fn choices(&self, callback: &str) -> Option<Vec<Value>> {
        self.choices.get(callback).cloned()
    }
    fn config_entity_type_id_by_name(&self, name: &str) -> Option<String> {
        self.config_entity_prefixes
            .iter()
            .find(|(_, prefix)| name.starts_with(&format!("{prefix}.")))
            .map(|(id, _)| id.clone())
    }
    fn theme_regions(&self, theme: &str) -> Option<Vec<String>> {
        self.regions.get(theme).cloned()
    }
    fn field_item_count(&self, entity_type: &str, field_name: &str) -> Option<Option<i64>> {
        Some(
            self.field_counts
                .get(&format!("{entity_type}.{field_name}"))
                .copied(),
        )
    }
    fn config_data(&self, name: &str) -> Option<Option<PhpArray>> {
        Some(self.formats.get(name).cloned())
    }
    fn module_list(&self) -> Option<Vec<String>> {
        Some(self.modules.clone())
    }
    fn file_exists(&self, path: &str) -> Option<bool> {
        // The reference site's core is the same tag as tmp/drupal.
        Some(self.drupal_root.join(path).is_file())
    }
    fn class_resolver_call(&self, service: &str, method: &str, value: &Value) -> Option<bool> {
        if (service, method) != ("stream_wrapper_manager", "isValidScheme") {
            return None;
        }
        let scheme = match value {
            Value::String(s) => String::from_utf8_lossy(s).into_owned(),
            Value::Int(i) => i.to_string(),
            _ => return Some(false),
        };
        Some(self.stream_wrappers.contains(&scheme))
    }
}

fn json_key(j: &Json) -> ArrayKey {
    match j {
        Json::Number(n) => ArrayKey::Int(n.as_i64().unwrap()),
        Json::String(s) => ArrayKey::str(s),
        other => ArrayKey::str(&other.to_string()),
    }
}

/// Applies a fixture mutation (set or remove the value at a key path).
fn mutate(data: &Value, path: &[Json], value: Option<Value>) -> Value {
    fn go(target: &mut Value, path: &[Json], value: &Option<Value>) {
        let Some((first, rest)) = path.split_first() else {
            if let Some(v) = value {
                *target = v.clone();
            }
            return;
        };
        if !matches!(target, Value::Array(_)) {
            // PHP `$ref = &$ref[$k]` on a scalar / NULL makes an array.
            *target = Value::Array(PhpArray::new());
        }
        let Value::Array(a) = target else { return };
        let key = json_key(first);
        if rest.is_empty() && value.is_none() {
            a.remove(key);
            return;
        }
        go(a.entry(key), rest, value);
    }
    let mut out = data.clone();
    go(&mut out, path, &value);
    out
}

fn path_string(path: &[Json]) -> String {
    path.iter()
        .map(|p| match p {
            Json::String(s) => s.clone(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join(".")
}

enum Outcome {
    Violations(Vec<(String, String)>),
    Exception(String),
}

fn rust_outcome(
    registry: &SchemaRegistry,
    services: &FakeServices,
    name: &str,
    data: &Value,
) -> Outcome {
    let tree = match TypedConfig::create_from_name_and_data(registry, name, data) {
        Ok(t) => t,
        Err(e) => return Outcome::Exception(e.to_string()),
    };
    match validate(registry, &tree, services) {
        Ok(report) => Outcome::Violations(
            report
                .violations
                .into_iter()
                .map(
                    |Violation {
                         property_path,
                         message,
                     }| (property_path, message),
                )
                .collect(),
        ),
        Err(e) => Outcome::Exception(e.0),
    }
}

fn php_outcome(entry: &Json) -> Outcome {
    if let Some(e) = entry.get("exception") {
        return Outcome::Exception(e.as_str().unwrap_or_default().to_string());
    }
    Outcome::Violations(
        entry["violations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| {
                (
                    v[0].as_str().unwrap().to_string(),
                    v[1].as_str().unwrap().to_string(),
                )
            })
            .collect(),
    )
}

fn same(a: &Outcome, b: &Outcome) -> bool {
    match (a, b) {
        (Outcome::Violations(x), Outcome::Violations(y)) => x == y,
        (Outcome::Exception(_), Outcome::Exception(_)) => true,
        _ => false,
    }
}

fn describe(o: &Outcome) -> String {
    match o {
        Outcome::Violations(v) => format!("{v:?}"),
        Outcome::Exception(e) => format!("exception: {e}"),
    }
}

/// Results of one site: (type parity, real config parity, mutation parity,
/// first differences).
fn check_site(fixture_name: &str, only: Option<&str>) -> Option<String> {
    // The whole site needs the Drupal source (the `Image` constraint's
    // files); a subset of objects (`only`: a name prefix) does not.
    let core = if only.is_some() {
        None
    } else {
        Some(core_dir()?)
    };
    let fixture = read_gz(fixture_name);
    let mut services = FakeServices::from_json(&fixture["services"]);
    let objects = fixture["objects"].as_array().unwrap();
    for o in objects {
        let name = o["name"].as_str().unwrap();
        if name.starts_with("filter.format.")
            && let Value::Array(data) = b64_value(o["data"].as_str().unwrap())
        {
            services.formats.insert(name.to_owned(), data);
        }
        // The module list order of core.extension (plugin discovery order).
        if name == "core.extension"
            && let Some(Value::Array(modules)) =
                b64_value(o["data"].as_str().unwrap()).get("module")
        {
            services.modules = modules
                .iter()
                .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                .collect();
        }
    }
    let extension = objects
        .iter()
        .find(|o| o["name"] == "core.extension")
        .unwrap();
    let extension = b64_value(extension["data"].as_str().unwrap());
    let keys = |k: &str| -> Vec<String> {
        extension
            .get(k)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                    .collect()
            })
            .unwrap_or_default()
    };
    let profile = extension
        .get("profile")
        .and_then(Value::as_str)
        .map(str::to_string);
    if let Some(core) = core {
        services.drupal_root = core.parent().unwrap().to_path_buf();
    }
    let registry =
        SchemaRegistry::installed(profile.as_deref(), &keys("module"), &keys("theme")).unwrap();

    let mut report = Vec::new();
    let mut failures = Vec::new();

    // Site definitions (installed extensions, alter hooks).
    let defs = fixture["definitions"].as_object().unwrap();
    let mut defs_same = 0;
    for (type_name, ser) in defs {
        let rust = registry
            .get_definition(type_name)
            .map(|d| serialize(&Value::Array(d)));
        let php = b64_bytes(ser.as_str().unwrap());
        let rust = rust.unwrap_or_default();
        if rust == php {
            defs_same += 1;
        } else if failures.len() < 20 {
            failures.push(format!(
                "definition {type_name}:\n  php  {}\n  rust {}",
                String::from_utf8_lossy(&php),
                String::from_utf8_lossy(&rust)
            ));
        }
    }
    report.push(format!("site definitions {defs_same}/{}", defs.len()));

    let (mut types_same, mut real_same, mut mut_same, mut mut_total) = (0, 0, 0, 0);
    let mut unsupported = BTreeSet::new();
    let objects: Vec<&Json> = objects
        .iter()
        .filter(|o| only.is_none_or(|p| o["name"].as_str().unwrap().starts_with(p)))
        .collect();
    for o in objects.iter().copied() {
        let name = o["name"].as_str().unwrap();
        let data = b64_value(o["data"].as_str().unwrap());
        // Types.
        let php_types: Vec<(String, String)> = o["types"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|t| {
                        (
                            path_string(t[0].as_array().unwrap()),
                            t[1].as_str().unwrap().to_string(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        match TypedConfig::create_from_name_and_data(&registry, name, &data) {
            Ok(tree) => {
                let rust_types: Vec<(String, String)> = tree
                    .types()
                    .into_iter()
                    .map(|(p, t)| (p.join("."), t))
                    .collect();
                if rust_types == php_types {
                    types_same += 1;
                } else if failures.len() < 40 {
                    let diff = rust_types
                        .iter()
                        .zip(&php_types)
                        .find(|(a, b)| a != b)
                        .map(|(a, b)| format!("rust {a:?} php {b:?}"))
                        .unwrap_or_else(|| {
                            format!("len {} vs {}", rust_types.len(), php_types.len())
                        });
                    failures.push(format!("types {name}: {diff}"));
                }
                if let Ok(r) = validate(&registry, &tree, &services) {
                    unsupported.extend(r.unsupported);
                }
            }
            Err(e) => failures.push(format!("types {name}: {e}")),
        }
        // Validation of the real data.
        let php = php_outcome(o);
        let rust = rust_outcome(&registry, &services, name, &data);
        if same(&php, &rust) {
            real_same += 1;
        } else if failures.len() < 60 {
            failures.push(format!(
                "real {name}: php {} rust {}",
                describe(&php),
                describe(&rust)
            ));
        }
        // Mutations.
        for (i, m) in o["mutations"].as_array().unwrap().iter().enumerate() {
            // Debug builds check every 8th targeted mutation (about 25 000 in
            // all take minutes unoptimized); release builds and
            // RUPAL_SCHEMA_FULL=1 check all.
            let targeted = m["kind"]
                .as_str()
                .is_some_and(|k| k.starts_with("targeted:"));
            if targeted
                && cfg!(debug_assertions)
                && std::env::var("RUPAL_SCHEMA_FULL").is_err()
                && i % 8 != 0
            {
                continue;
            }
            mut_total += 1;
            let path = m["path"].as_array().unwrap();
            let value = m["value"].as_str().map(b64_value);
            let mutated = mutate(&data, path, value);
            let php = php_outcome(m);
            let rust = rust_outcome(&registry, &services, name, &mutated);
            if same(&php, &rust) {
                mut_same += 1;
            } else if failures.len() < 200 {
                failures.push(format!(
                    "mutation {name} {} {}: php {} rust {}",
                    m["kind"],
                    path_string(path),
                    describe(&php),
                    describe(&rust)
                ));
            }
        }
    }
    report.push(format!("types {types_same}/{}", objects.len()));
    report.push(format!("real validation {real_same}/{}", objects.len()));
    report.push(format!("mutations {mut_same}/{mut_total}"));
    report.push(format!(
        "unsupported constraints on real data: {unsupported:?}"
    ));
    Some(format!("{}\n{}", report.join("\n"), failures.join("\n")))
}

/// Checks a site fixture. `allowed` is the known number of differences of
/// each summary line (site definitions, types, real validation, mutations):
/// more differences fail. `RUPAL_SCHEMA_STRICT=1` requires full parity.
fn assert_site(fixture: &str, allowed: [usize; 4]) {
    assert_objects(fixture, None, allowed);
}

/// [`assert_site`] for the objects whose name starts with `only`.
fn assert_objects(fixture: &str, only: Option<&str>, allowed: [usize; 4]) {
    let Some(out) = check_site(fixture, only) else {
        return;
    };
    eprintln!("{fixture}:\n{out}");
    let strict = std::env::var("RUPAL_SCHEMA_STRICT").is_ok();
    for (line, max_diff) in out.lines().take(4).zip(allowed) {
        let (_, ratio) = line.rsplit_once(' ').unwrap();
        let (a, b) = ratio.split_once('/').unwrap();
        let (a, b): (usize, usize) = (a.parse().unwrap(), b.parse().unwrap());
        assert!(
            b - a <= max_diff,
            "{line}: more than {max_diff} differences"
        );
        if strict {
            assert_eq!(a, b, "{line}");
        }
    }
}

#[test]
fn mysql_site_config_matches_php() {
    // editor.editor.* is checked by ckeditor5's constraints (linked crate).
    assert_site("site-mysql.json.gz", [0, 0, 0, 0]);
}

#[test]
fn postgres_site_config_matches_php() {
    assert_site("site-postgres.json.gz", [0, 0, 0, 0]);
}

/// ckeditor5's `CKEditor5*` constraints on `editor.editor.*` and their
/// mutations, without the Drupal source (a non-oracle subset of the site
/// tests; every targeted mutation with `RUPAL_SCHEMA_FULL=1`).
#[test]
fn editor_config_matches_php_without_drupal() {
    linked::assert_linked();
    assert_objects("site-mysql.json.gz", Some("editor.editor."), [0, 0, 0, 0]);
}

/// `StorableConfigBase::castValue()` (Config::save()) on the active config of
/// the MySQL site: as stored, with all scalars as strings, and with the key
/// order of every array reversed.
#[test]
fn cast_value_matches_php() {
    linked::assert_linked();
    let site = read_gz("site-mysql.json.gz");
    let objects = site["objects"].as_array().unwrap();
    let extension = objects
        .iter()
        .find(|o| o["name"] == "core.extension")
        .unwrap();
    let extension = b64_value(extension["data"].as_str().unwrap());
    let keys = |k: &str| -> Vec<String> {
        extension
            .get(k)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                    .collect()
            })
            .unwrap_or_default()
    };
    let profile = extension
        .get("profile")
        .and_then(Value::as_str)
        .map(str::to_string);
    let registry =
        SchemaRegistry::installed(profile.as_deref(), &keys("module"), &keys("theme")).unwrap();
    let cases = read_gz("cast-mysql.json.gz");
    let cases = cases.as_array().unwrap();
    let mut same = 0;
    let mut different = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let input = b64_value(c["input"].as_str().unwrap());
        let rust =
            rupal_config::schema::cast_config(&registry, name, &input).map(|v| serialize(&v));
        let php = c["output"].as_str().map(b64_bytes);
        let ok = match (&rust, &php) {
            (Ok(r), Some(p)) => r == p,
            (Err(_), None) => true,
            _ => false,
        };
        if ok {
            same += 1;
        } else if different.len() < 10 {
            different.push(format!(
                "{name} {}:\n  php  {}\n  rust {}",
                c["variant"],
                php.map(|p| String::from_utf8_lossy(&p).into_owned())
                    .unwrap_or_default(),
                rust.map(|r| String::from_utf8_lossy(&r).into_owned())
                    .unwrap_or_else(|e| e.to_string())
            ));
        }
    }
    eprintln!("castValue: {same}/{}", cases.len());
    assert!(different.is_empty(), "{}", different.join("\n"));
}

/// Oracle (opt-in): the Rust declarations are the `config/schema` files of
/// Drupal 12.0.0-rc1 (every `.yml` of each folder, file name order, without
/// `package_manager`), as raw definitions in discovery order.
#[test]
fn declarations_equal_drupal_schema_files() {
    let Some(core) = core_dir() else {
        return;
    };
    linked::assert_linked();
    let mut folders = vec![("core".to_owned(), core.join("config/schema"))];
    for sub in ["modules", "profiles", "themes"] {
        let mut names: Vec<String> = std::fs::read_dir(core.join(sub))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != "package_manager")
            .collect();
        names.sort();
        for n in names {
            let dir = core.join(sub).join(&n).join("config/schema");
            if dir.is_dir() {
                folders.push((n, dir));
            }
        }
    }
    let mut files = Vec::new();
    for (provider, dir) in folders {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "yml"))
            .collect();
        paths.sort();
        for p in paths {
            let types = match rupal_yaml::decode(&std::fs::read(&p).unwrap()).unwrap() {
                Value::Array(a) => a,
                _ => PhpArray::new(),
            };
            files.push(rupal_config::schema::SchemaFile {
                name: p.file_stem().unwrap().to_string_lossy().into_owned(),
                provider: provider.clone(),
                types,
            });
        }
    }
    let from_yaml = SchemaRegistry::from_files(files, &[]);
    let declared = SchemaRegistry::declared_all(&[]);
    assert_eq!(declared.files(), from_yaml.files());
    assert_eq!(declared.type_names(), from_yaml.type_names());
    for t in from_yaml.type_names() {
        assert_eq!(
            serialize(&Value::Array(declared.raw(&t).cloned().unwrap())),
            serialize(&Value::Array(from_yaml.raw(&t).cloned().unwrap())),
            "{t}"
        );
    }
    eprintln!(
        "declarations: {} files, {} types equal the YAML files",
        declared.files().len(),
        declared.type_names().len()
    );
}
