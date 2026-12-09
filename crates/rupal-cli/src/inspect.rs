//! `rupal config:inspect [<name>]`: validate config against its schema.
//!
//! The output mirrors PHP `\Drupal::service('config.typed')
//! ->createFromNameAndData($name, $data)->validate()`: one line for each
//! violation with its property path and message.

use std::path::Path;

use anyhow::{Context, Result, anyhow};
use rupal_config::DatabaseStorage;
use rupal_config::schema::{SchemaRegistry, SiteServices, TypedConfig, validate};
use rupal_database::Connection;
use rupal_php_compat::Value;

fn keys(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// Validates one config object (or all of them when `name` is `None`) and
/// prints the violations. Returns `true` when there are violations.
pub async fn config_inspect(
    conn: &Connection,
    site_root: &Path,
    name: Option<&str>,
    show_types: bool,
) -> Result<bool> {
    let storage = DatabaseStorage::new(conn);
    let site_root = Some(site_root.to_path_buf());
    let extension = storage
        .read("", "core.extension")
        .await?
        .ok_or_else(|| anyhow!("no config core.extension: is Drupal installed?"))?;
    let modules = keys(extension.get("module"));
    let themes = keys(extension.get("theme"));
    let profile = extension
        .get("profile")
        .and_then(Value::as_str)
        .map(str::to_string);
    let registry = SchemaRegistry::installed(profile.as_deref(), &modules, &themes)
        .context("read the config schema")?;
    let config_names = storage.list_all("", "").await?;
    // The text formats that ckeditor5's constraints load
    // (`FilterFormat::load()` of an editor's format).
    let mut config_objects = std::collections::BTreeMap::new();
    for name in config_names
        .iter()
        .filter(|n| n.starts_with("filter.format."))
    {
        if let Some(Value::Array(data)) = storage.read("", name).await? {
            config_objects.insert(name.clone(), data);
        }
    }
    let services = SiteServices {
        config_names: config_names.clone(),
        modules,
        themes,
        profile,
        site_root,
        config_objects,
    };
    let names: Vec<String> = match name {
        Some(n) => vec![n.to_string()],
        None => config_names,
    };
    let (mut objects, mut violations) = (0, 0);
    let mut unsupported = std::collections::BTreeSet::new();
    for name in &names {
        let data = storage
            .read("", name)
            .await?
            .ok_or_else(|| anyhow!("config {name} does not exist"))?;
        objects += 1;
        if !registry.has_config_schema(name)? {
            println!("{name}: no schema");
            continue;
        }
        let tree = TypedConfig::create_from_name_and_data(&registry, name, &data)?;
        if show_types {
            for (path, type_name) in tree.types() {
                println!("{name}:{}\t{type_name}", path.join("."));
            }
        }
        match validate(&registry, &tree, &services) {
            Ok(report) => {
                for v in &report.violations {
                    println!("{name}:{}\t{}", v.property_path, v.message);
                }
                violations += report.violations.len();
                unsupported.extend(report.unsupported);
            }
            Err(e) => println!("{name}: exception: {e}"),
        }
    }
    println!(
        "[{}] {objects} config objects, {violations} violations",
        if violations == 0 { "OK" } else { "ERROR" }
    );
    if !unsupported.is_empty() {
        let list: Vec<String> = unsupported.into_iter().collect();
        println!(
            "Not checked (no Rupal implementation yet): {}",
            list.join(", ")
        );
    }
    Ok(violations > 0)
}
