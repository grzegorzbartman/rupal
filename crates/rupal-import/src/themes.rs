//! The theme step of the import: a PHP
//! site's themes (`system.theme`, the `block.block.<theme>_*` placements, a
//! custom logo) mapped to Rupal's themes, so that `rupal serve` renders the
//! imported site without any Drupal file.
//!
//! - The PHP default theme is replaced by [`TARGET_DEFAULT`] (`rupal_front`),
//!   the PHP admin theme (the default theme when the site has none) by
//!   [`TARGET_ADMIN`] (`rupal_admin`). Both join `core.extension` with their
//!   base themes; `system.theme` names them.
//! - Each Rupal theme gets its own placements (those of `rupal theme:enable`
//!   and `rupal site:install`) and, for every block of
//!   the PHP theme it replaces whose plugin its own placements do not have,
//!   a copy: `block.block.<rupal theme>_<suffix>` with the PHP block's
//!   plugin, settings, visibility, status and dependencies, in the region of
//!   [`map_region`]. A PHP block whose plugin a Rupal block has (main
//!   content, title, tabs, menus, branding ...) is "covered".
//! - A custom logo of the PHP default theme (`<theme>.settings:logo` with
//!   `use_default` FALSE) becomes `system.theme.global:logo`, which Rupal's
//!   themes inherit (they have no theme settings of their own), and the
//!   `rupal_front` branding block shows it.
//! - Nothing of the PHP themes is deleted or changed: their blocks, their
//!   settings and their `core.extension` entries stay. The replaced values of
//!   `system.theme` and `system.theme.global` are kept in the `state` key
//!   [`ORIGINALS_STATE_KEY`] (JSON), so that the mapping loses no data.
//!
//! [`plan`] reads (the dry-run report); [`apply`] writes. Both are
//! idempotent: a site whose default theme is already a Rupal theme has
//! nothing to map.

use crate::report::StepReport;
use crate::{ImportError, Result};
use rupal_config::entity::{ConfigEntity, ConfigEntityStorage, core_config_entity_type};
use rupal_config::{ConfigFactory, DatabaseStorage};
use rupal_database::{Args, Connection};
use rupal_kernel::CoreExtension;
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use serde::Serialize;
use std::collections::BTreeSet;

/// The Rupal theme that replaces the PHP default theme.
pub const TARGET_DEFAULT: &str = "rupal_front";

/// The Rupal theme that replaces the PHP admin theme.
pub const TARGET_ADMIN: &str = "rupal_admin";

/// The `state` key with the values the mapping replaced (JSON).
pub const ORIGINALS_STATE_KEY: &str = "rupal_import.php_themes";

/// What happens to one block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockAction {
    /// A placement of the Rupal theme itself.
    Own,
    /// A copy of a PHP block in a region of the Rupal theme.
    Mapped,
    /// The Rupal theme has a block with the same plugin: the PHP block is
    /// not copied.
    Covered,
    /// Not placed (the reason is in the detail).
    Skipped,
}

/// One line of the block mapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlockMapping {
    /// The PHP block (`block.block.default_admin_help`), empty for an own
    /// block of the Rupal theme.
    pub source: String,
    /// The PHP block's theme and region (`default_admin:help`).
    pub source_region: String,
    /// The Rupal block (`block.block.rupal_front_help`).
    pub target: String,
    /// The Rupal theme and region (`rupal_front:help`).
    pub target_region: String,
    /// Action.
    pub action: BlockAction,
    /// The plugin ID.
    pub plugin: String,
    /// Details.
    pub detail: String,
}

/// The theme step: what is mapped, or why nothing is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ThemeMapping {
    /// `planned`, `applied`, `nothing to map` or `skipped`.
    pub status: String,
    /// Why (for `nothing to map` and `skipped`).
    pub reason: String,
    /// The PHP default theme (`system.theme:default`).
    pub source_default: String,
    /// The PHP admin theme (`system.theme:admin`, may be empty).
    pub source_admin: String,
    /// The Rupal default theme.
    pub target_default: String,
    /// The Rupal admin theme.
    pub target_admin: String,
    /// Themes added to `core.extension`, base themes first.
    pub themes_added: Vec<String>,
    /// The PHP themes that stay installed (their config is kept; Rupal does
    /// not render them without the PHP site's code).
    pub themes_kept: Vec<String>,
    /// Every block of the PHP themes and of the Rupal themes.
    pub blocks: Vec<BlockMapping>,
    /// The custom logo that becomes the global logo (`public://...`).
    pub logo: Option<String>,
    /// PHP regions without an equivalent (their blocks go to `content`).
    pub unknown_regions: Vec<String>,
}

impl ThemeMapping {
    /// The number of blocks with `action`.
    #[must_use]
    pub fn count(&self, action: BlockAction) -> usize {
        self.blocks.iter().filter(|b| b.action == action).count()
    }
}

/// The region of a Rupal theme for a block of a PHP theme's region, and a
/// weight offset that keeps a merged region's blocks after the others
/// (`content_bottom` → `content` + 100). `None` when no region fits (the
/// caller uses `content`).
///
/// The table follows the `default_admin`
/// placements of `standard` and extends it to `stark` and `umami`: same
/// names first, then the regions of the Drupal 12 core themes.
#[must_use]
pub fn map_region(target: &str, region: &str) -> Option<(&'static str, i64)> {
    let regions = rupal_template::theme(target)?.regions;
    if let Some((name, _)) = regions.iter().find(|(name, _)| *name == region) {
        // The admin theme's `sidebar` is its navigation; a PHP sidebar of
        // blocks is content there.
        if !(target == TARGET_ADMIN && *name == "sidebar") {
            return Some((name, 0));
        }
    }
    let has = |r: &str| regions.iter().any(|(name, _)| *name == r);
    let pick =
        |candidates: &[(&'static str, i64)]| candidates.iter().copied().find(|(r, _)| has(r));
    match region {
        // umami
        "pre_header" => pick(&[("secondary_menu", 0), ("header", 0)]),
        "breadcrumbs" => pick(&[("breadcrumb", 0)]),
        "tabs" | "page_title" | "banner_top" => pick(&[("content_above", 0)]),
        "content_bottom" => pick(&[("content", 100)]),
        "bottom" => pick(&[("footer", 100), ("page_bottom", 0)]),
        // default_admin: page title and primary tabs in `header`, secondary
        // tabs in `pre_content`.
        "pre_content" => pick(&[("content_above", 0)]),
        // stark, default_admin, contrib themes
        "sidebar_first" | "sidebar_second" | "sidebar" => {
            if target == TARGET_ADMIN {
                pick(&[("content", 100)])
            } else {
                pick(&[("sidebar", 0)])
            }
        }
        "primary_menu" | "secondary_menu" => pick(&[("header", 0)]),
        "footer" | "footer_top" | "footer_bottom" => pick(&[("footer", 0)]),
        "content_above" | "highlighted" => pick(&[("highlighted", 0)]),
        _ => None,
    }
}

/// One block config of the site.
#[derive(Debug, Clone)]
pub struct SiteBlock {
    /// The config name.
    pub name: String,
    /// The data.
    pub data: PhpArray,
}

/// What [`plan_from`] needs: the site's config, read by [`plan`].
#[derive(Debug, Clone, Default)]
pub struct PlanInputs {
    /// `core.extension:module` names.
    pub modules: Vec<String>,
    /// `core.extension:theme` names.
    pub themes: Vec<String>,
    /// `system.theme:default`.
    pub default: String,
    /// `system.theme:admin`.
    pub admin: String,
    /// Every `block.block.*` config.
    pub blocks: Vec<SiteBlock>,
    /// Every config name (dependency checks).
    pub names: BTreeSet<String>,
    /// `<default theme>.settings:logo`.
    pub logo: Option<PhpArray>,
}

/// The planned writes: the mapping (for the report) and the block configs.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    /// The report part.
    pub mapping: ThemeMapping,
    /// The block configs to save (name, data without UUID).
    pub blocks: Vec<(String, PhpArray)>,
}

fn str_of<'a>(data: &'a PhpArray, key: &str) -> &'a str {
    data.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn plugin_of(data: &PhpArray) -> &str {
    str_of(data, "plugin")
}

fn weight_of(data: &PhpArray) -> i64 {
    match data.get("weight") {
        Some(Value::Int(n)) => *n,
        Some(v) => v.as_str().and_then(|s| s.parse().ok()).unwrap_or(0),
        None => 0,
    }
}

/// The mapping of a site (pure: the decisions of the module doc).
#[must_use]
pub fn plan_from(inputs: &PlanInputs) -> Plan {
    let mut mapping = ThemeMapping {
        source_default: inputs.default.clone(),
        source_admin: inputs.admin.clone(),
        ..ThemeMapping::default()
    };
    if inputs.default.is_empty() || rupal_template::is_rupal_theme(&inputs.default) {
        mapping.status = "nothing to map".into();
        mapping.reason = if inputs.default.is_empty() {
            "no default theme (`system.theme:default`)".to_owned()
        } else {
            format!("the default theme {} is a Rupal theme", inputs.default)
        };
        mapping.target_default = inputs.default.clone();
        mapping.target_admin = inputs.admin.clone();
        return Plan {
            mapping,
            blocks: Vec::new(),
        };
    }
    mapping.status = "planned".into();
    mapping.target_default = TARGET_DEFAULT.into();
    mapping.target_admin = TARGET_ADMIN.into();
    // Rupal themes with their base themes, base themes first.
    for target in [TARGET_DEFAULT, TARGET_ADMIN] {
        for t in rupal_template::chain(target).iter().rev() {
            if !inputs.themes.iter().any(|n| n == t.name)
                && !mapping.themes_added.iter().any(|n| n == t.name)
            {
                mapping.themes_added.push(t.name.to_owned());
            }
        }
    }
    mapping.themes_kept = inputs
        .themes
        .iter()
        .filter(|t| !rupal_template::is_rupal_theme(t))
        .cloned()
        .collect();
    let source_admin = if inputs.admin.is_empty() {
        inputs.default.clone()
    } else {
        inputs.admin.clone()
    };
    let custom_logo = inputs
        .logo
        .as_ref()
        .filter(|l| {
            matches!(
                l.get("use_default"),
                Some(Value::Bool(false) | Value::Int(0))
            )
        })
        .and_then(|l| l.get("path").and_then(Value::as_str))
        .filter(|p| !p.is_empty())
        .map(str::to_owned);
    mapping.logo.clone_from(&custom_logo);
    let enabled = |module: &str| module == "core" || inputs.modules.iter().any(|m| m == module);
    let mut taken: BTreeSet<String> = inputs.names.clone();
    let mut blocks = Vec::new();
    for (target, source) in [
        (TARGET_DEFAULT, inputs.default.as_str()),
        (TARGET_ADMIN, source_admin.as_str()),
    ] {
        // The Rupal theme's own placements (`theme:enable`).
        let mut own_plugins: BTreeSet<String> = BTreeSet::new();
        let theme_installed = inputs.themes.iter().any(|t| t == target);
        for (name, mut data) in rupal_template::block_configs(target, &mut String::new) {
            let plugin = plugin_of(&data).to_owned();
            let region = format!("{target}:{}", str_of(&data, "region"));
            let provider = data
                .get("settings")
                .and_then(Value::as_array)
                .map(|s| str_of(s, "provider").to_owned())
                .unwrap_or_default();
            let missing_config: Vec<String> =
                rupal_installer::config::dependencies(&data, "config")
                    .into_iter()
                    .filter(|d| !inputs.names.contains(d))
                    .collect();
            let skip = if theme_installed {
                Some("the theme is installed already: its blocks are not added".to_owned())
            } else if !enabled(&provider) {
                Some(format!("module {provider} is not enabled"))
            } else if !missing_config.is_empty() {
                Some(format!("missing config {}", missing_config.join(", ")))
            } else if taken.contains(&name) {
                Some("the config exists".to_owned())
            } else {
                None
            };
            if let Some(why) = skip {
                mapping.blocks.push(BlockMapping {
                    source: String::new(),
                    source_region: String::new(),
                    target: name,
                    target_region: region,
                    action: BlockAction::Skipped,
                    plugin,
                    detail: why,
                });
                continue;
            }
            own_plugins.insert(plugin.clone());
            if plugin == "system_branding_block"
                && target == TARGET_DEFAULT
                && custom_logo.is_some()
                && let Some(Value::Array(settings)) = data.get_mut("settings")
            {
                settings.insert("use_site_logo", Value::Bool(true));
            }
            data.remove("uuid");
            taken.insert(name.clone());
            mapping.blocks.push(BlockMapping {
                source: String::new(),
                source_region: String::new(),
                target: name.clone(),
                target_region: region,
                action: BlockAction::Own,
                plugin,
                detail: "placement of the Rupal theme".into(),
            });
            blocks.push((name, data));
        }
        // The PHP theme's blocks, in name order.
        let prefix = format!("{source}_");
        for b in inputs
            .blocks
            .iter()
            .filter(|b| str_of(&b.data, "theme") == source)
        {
            let plugin = plugin_of(&b.data).to_owned();
            let php_region = str_of(&b.data, "region").to_owned();
            let source_region = format!("{source}:{php_region}");
            if let Some(own) = mapping.blocks.iter().find(|m| {
                m.action == BlockAction::Own
                    && m.plugin == plugin
                    && m.target_region.starts_with(&format!("{target}:"))
            }) {
                mapping.blocks.push(BlockMapping {
                    source: b.name.clone(),
                    source_region,
                    target: own.target.clone(),
                    target_region: own.target_region.clone(),
                    action: BlockAction::Covered,
                    plugin,
                    detail: "the Rupal theme places this plugin".into(),
                });
                continue;
            }
            let id = str_of(&b.data, "id");
            let suffix = id.strip_prefix(&prefix).unwrap_or(id);
            let mut new_id = format!("{target}_{suffix}");
            let mut n = 2;
            while taken.contains(&format!("block.block.{new_id}")) {
                new_id = format!("{target}_{suffix}_{n}");
                n += 1;
            }
            let (region, offset, detail) = match map_region(target, &php_region) {
                Some((r, o)) => (r, o, String::new()),
                None => {
                    let unknown = format!("{source}:{php_region}");
                    if !mapping.unknown_regions.contains(&unknown) {
                        mapping.unknown_regions.push(unknown);
                    }
                    (
                        "content",
                        100,
                        format!("no equivalent of region {php_region}: placed in content"),
                    )
                }
            };
            let mut data = b.data.clone();
            data.remove("uuid");
            data.remove("_core");
            data.insert("id", Value::str(&new_id));
            data.insert("theme", Value::str(target));
            data.insert("region", Value::str(region));
            data.insert("weight", Value::Int(weight_of(&b.data) + offset));
            let mut deps = match data.get("dependencies") {
                Some(Value::Array(d)) => d.clone(),
                _ => PhpArray::new(),
            };
            let mut themes = PhpArray::new();
            themes.push(Value::str(target));
            deps.insert("theme", Value::Array(themes));
            data.insert("dependencies", Value::Array(deps));
            let name = format!("block.block.{new_id}");
            taken.insert(name.clone());
            mapping.blocks.push(BlockMapping {
                source: b.name.clone(),
                source_region,
                target: name.clone(),
                target_region: format!("{target}:{region}"),
                action: BlockAction::Mapped,
                plugin,
                detail,
            });
            blocks.push((name, data));
        }
    }
    Plan { mapping, blocks }
}

async fn read_array(storage: &DatabaseStorage<'_>, name: &str) -> Result<Option<PhpArray>> {
    Ok(match storage.read("", name).await.map_err(config_error)? {
        Some(Value::Array(a)) => Some(a),
        _ => None,
    })
}

fn config_error(e: rupal_config::ConfigError) -> ImportError {
    ImportError::Data(format!("config: {e}"))
}

/// Reads the site's theme config and plans the mapping ([`plan_from`]).
///
/// # Errors
///
/// A database or config error, or no `core.extension`.
pub async fn plan(conn: &Connection) -> Result<Plan> {
    let storage = DatabaseStorage::new(conn);
    let ext = storage
        .read("", "core.extension")
        .await
        .map_err(config_error)?
        .ok_or_else(|| ImportError::Data("no config core.extension".into()))?;
    let ext = CoreExtension::from_php(&ext).map_err(|e| ImportError::Data(e.to_string()))?;
    let system_theme = read_array(&storage, "system.theme")
        .await?
        .unwrap_or_default();
    let default = str_of(&system_theme, "default").to_owned();
    let names: BTreeSet<String> = storage
        .list_all("", "")
        .await
        .map_err(config_error)?
        .into_iter()
        .collect();
    let mut blocks = Vec::new();
    for name in names.iter().filter(|n| n.starts_with("block.block.")) {
        if let Some(data) = read_array(&storage, name).await? {
            blocks.push(SiteBlock {
                name: name.clone(),
                data,
            });
        }
    }
    let logo = read_array(&storage, &format!("{default}.settings"))
        .await?
        .and_then(|s| s.get("logo").and_then(Value::as_array).cloned());
    let inputs = PlanInputs {
        modules: ext.modules().iter().map(|(n, _)| n.clone()).collect(),
        themes: ext.themes().iter().map(|(n, _)| n.clone()).collect(),
        default,
        admin: str_of(&system_theme, "admin").to_owned(),
        blocks,
        names,
        logo,
    };
    Ok(plan_from(&inputs))
}

/// The JSON of a config value (the originals in `state`): scalars, lists
/// and maps.
fn json_of(v: &Value) -> serde_json::Value {
    match v {
        Value::Null => serde_json::Value::Null,
        Value::Bool(b) => serde_json::Value::Bool(*b),
        Value::Int(n) => serde_json::Value::from(*n),
        Value::Float(f) => serde_json::Number::from_f64(*f)
            .map_or(serde_json::Value::Null, serde_json::Value::Number),
        Value::String(s) => serde_json::Value::String(String::from_utf8_lossy(s).into_owned()),
        Value::Array(a) => serde_json::Value::Object(
            a.iter()
                .map(|(k, v)| {
                    (
                        String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                        json_of(v),
                    )
                })
                .collect(),
        ),
        _ => serde_json::Value::Null,
    }
}

/// Writes `state` key `key` (JSON), replacing a row that exists.
async fn set_state(conn: &Connection, key: &str, value: &serde_json::Value) -> Result<()> {
    let mut args = Args::new();
    args.add(":c", "state");
    args.add(":n", key);
    conn.query(
        "DELETE FROM {key_value} WHERE [collection] = :c AND [name] = :n",
        &args,
    )
    .await?;
    args.add(
        ":v",
        rupal_database::Value::Bytes(serde_json::to_vec(value).unwrap_or_default()),
    );
    conn.query(
        "INSERT INTO {key_value} ([collection], [name], [value]) VALUES (:c, :n, :v)",
        &args,
    )
    .await?;
    Ok(())
}

/// Performs a [`plan`]: saves the blocks through the config entity storage
/// (like `rupal theme:enable`), adds the Rupal themes to `core.extension`,
/// sets `system.theme` (and the global logo), and keeps the replaced values
/// in `state` [`ORIGINALS_STATE_KEY`]. A plan with status other than
/// `planned` changes nothing.
///
/// # Errors
///
/// A database or config error.
pub async fn apply(conn: &Connection, plan: &Plan) -> Result<Option<StepReport>> {
    if plan.mapping.status != "planned" {
        return Ok(None);
    }
    let storage = DatabaseStorage::new(conn);
    let factory = ConfigFactory::new(&storage);
    let tx = conn.start_transaction(None).await?;
    let result = async {
        // The values that are replaced, first.
        let mut originals = serde_json::Map::new();
        let system_theme = factory
            .get_editable("system.theme")
            .await
            .map_err(config_error)?;
        originals.insert(
            "system.theme".into(),
            json_of(&Value::Array(system_theme.data().clone())),
        );
        let block_type = core_config_entity_type("block")
            .ok_or_else(|| ImportError::Data("no block entity type".into()))?;
        let entities = ConfigEntityStorage::new(block_type.clone(), &factory);
        let mut saved = 0u64;
        for (name, data) in &plan.blocks {
            if storage.exists("", name).await.map_err(config_error)? {
                continue;
            }
            let mut data = data.clone();
            data.insert("uuid", Value::str(&rupal_component::uuid::generate()));
            let mut entity = ConfigEntity::from_values(&block_type, data);
            entities.save(&mut entity).await.map_err(config_error)?;
            saved += 1;
        }
        let mut core = factory
            .get_editable("core.extension")
            .await
            .map_err(config_error)?;
        let mut themes = core
            .get("theme")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for name in &plan.mapping.themes_added {
            if !themes.contains_key(ArrayKey::php(name.as_bytes())) {
                themes.insert(ArrayKey::php(name.as_bytes()), Value::Int(0));
            }
        }
        core.set("theme", Value::Array(themes))
            .map_err(config_error)?;
        core.save().await.map_err(config_error)?;
        if let Some(path) = &plan.mapping.logo {
            let mut global = factory
                .get_editable("system.theme.global")
                .await
                .map_err(config_error)?;
            originals.insert(
                "system.theme.global".into(),
                json_of(&Value::Array(global.data().clone())),
            );
            global
                .set("logo.use_default", Value::Bool(false))
                .map_err(config_error)?;
            global
                .set("logo.path", Value::str(path))
                .map_err(config_error)?;
            global.save().await.map_err(config_error)?;
        }
        let mut system_theme = system_theme;
        system_theme
            .set("default", Value::str(&plan.mapping.target_default))
            .map_err(config_error)?;
        system_theme
            .set("admin", Value::str(&plan.mapping.target_admin))
            .map_err(config_error)?;
        system_theme.save().await.map_err(config_error)?;
        set_state(
            conn,
            ORIGINALS_STATE_KEY,
            &serde_json::Value::Object(originals),
        )
        .await?;
        Ok::<u64, ImportError>(saved)
    }
    .await;
    let saved = match result {
        Ok(n) => {
            tx.commit(conn).await?;
            n
        }
        Err(e) => {
            tx.rollback(conn).await?;
            return Err(e);
        }
    };
    let m = &plan.mapping;
    Ok(Some(StepReport {
        step: "map the PHP themes to Rupal's themes".into(),
        rows: saved,
        detail: format!(
            "system.theme {}/{} -> {}/{}; themes added: {}; blocks: {} own, {} mapped, {} covered, {} skipped; PHP themes kept: {}{}; replaced values in state {ORIGINALS_STATE_KEY}",
            m.source_default,
            if m.source_admin.is_empty() {
                "-"
            } else {
                &m.source_admin
            },
            m.target_default,
            m.target_admin,
            m.themes_added.join(", "),
            m.count(BlockAction::Own),
            m.count(BlockAction::Mapped),
            m.count(BlockAction::Covered),
            m.count(BlockAction::Skipped),
            m.themes_kept.join(", "),
            m.logo
                .as_ref()
                .map(|l| format!("; logo {l} -> system.theme.global"))
                .unwrap_or_default(),
        ),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(id: &str, theme: &str, region: &str, weight: i64, plugin: &str) -> SiteBlock {
        let mut d = PhpArray::new();
        d.insert("uuid", Value::str("u"));
        d.insert("langcode", Value::str("en"));
        d.insert("status", Value::Bool(true));
        let mut deps = PhpArray::new();
        let mut themes = PhpArray::new();
        themes.push(Value::str(theme));
        deps.insert("theme", Value::Array(themes));
        d.insert("dependencies", Value::Array(deps));
        d.insert("id", Value::str(id));
        d.insert("theme", Value::str(theme));
        d.insert("region", Value::str(region));
        d.insert("weight", Value::Int(weight));
        d.insert("provider", Value::Null);
        d.insert("plugin", Value::str(plugin));
        let mut settings = PhpArray::new();
        settings.insert("id", Value::str(plugin));
        settings.insert("label", Value::str(id));
        settings.insert("provider", Value::str("system"));
        d.insert("settings", Value::Array(settings));
        d.insert("visibility", Value::Array(PhpArray::new()));
        SiteBlock {
            name: format!("block.block.{id}"),
            data: d,
        }
    }

    fn standard() -> PlanInputs {
        PlanInputs {
            modules: [
                "system",
                "user",
                "block",
                "help",
                "block_content",
                "navigation",
            ]
            .map(str::to_owned)
            .to_vec(),
            themes: vec!["default_admin".into()],
            default: "default_admin".into(),
            admin: "default_admin".into(),
            blocks: vec![
                block(
                    "default_admin_content",
                    "default_admin",
                    "content",
                    0,
                    "system_main_block",
                ),
                block(
                    "default_admin_help",
                    "default_admin",
                    "help",
                    0,
                    "help_block",
                ),
                block(
                    "default_admin_page_title",
                    "default_admin",
                    "header",
                    -30,
                    "page_title_block",
                ),
                block(
                    "default_admin_notice",
                    "default_admin",
                    "highlighted",
                    5,
                    "block_content:x",
                ),
                block(
                    "default_admin_odd",
                    "default_admin",
                    "nowhere",
                    3,
                    "block_content:y",
                ),
            ],
            names: [
                "system.menu.main",
                "system.menu.account",
                "system.menu.footer",
                "system.menu.admin",
                "system.menu.content",
            ]
            .map(str::to_owned)
            .into_iter()
            .collect(),
            logo: None,
        }
    }

    #[test]
    fn regions() {
        assert_eq!(map_region("rupal_front", "help"), Some(("help", 0)));
        assert_eq!(
            map_region("rupal_front", "pre_header"),
            Some(("secondary_menu", 0))
        );
        assert_eq!(
            map_region("rupal_front", "banner_top"),
            Some(("content_above", 0))
        );
        assert_eq!(
            map_region("rupal_front", "content_bottom"),
            Some(("content", 100))
        );
        assert_eq!(map_region("rupal_front", "bottom"), Some(("footer", 100)));
        assert_eq!(
            map_region("rupal_front", "sidebar_first"),
            Some(("sidebar", 0))
        );
        assert_eq!(
            map_region("rupal_admin", "sidebar_first"),
            Some(("content", 100))
        );
        assert_eq!(map_region("rupal_admin", "sidebar"), Some(("content", 100)));
        assert_eq!(
            map_region("rupal_admin", "pre_content"),
            Some(("content_above", 0))
        );
        assert_eq!(map_region("rupal_front", "nowhere"), None);
    }

    #[test]
    fn standard_site() {
        let plan = plan_from(&standard());
        let m = &plan.mapping;
        assert_eq!(m.status, "planned");
        assert_eq!(m.themes_added, ["rupal_base", "rupal_front", "rupal_admin"]);
        assert_eq!(m.themes_kept, ["default_admin"]);
        let line = |source: &str, target: &str| {
            m.blocks
                .iter()
                .find(|b| b.source == source && b.target_region.starts_with(target))
                .cloned()
                .unwrap()
        };
        // Covered by the Rupal theme's own blocks.
        assert_eq!(
            line("block.block.default_admin_content", "rupal_front").action,
            BlockAction::Covered
        );
        assert_eq!(
            line("block.block.default_admin_page_title", "rupal_admin").target,
            "block.block.rupal_admin_page_title"
        );
        // Both Rupal themes place a help block.
        let help = line("block.block.default_admin_help", "rupal_admin");
        assert_eq!(help.action, BlockAction::Covered);
        assert_eq!(help.target, "block.block.rupal_admin_help");
        // A content block is copied into both Rupal themes (default and
        // admin are one PHP theme).
        let notice = line("block.block.default_admin_notice", "rupal_front");
        assert_eq!(notice.action, BlockAction::Mapped);
        assert_eq!(notice.target, "block.block.rupal_front_notice");
        assert_eq!(notice.target_region, "rupal_front:highlighted");
        let notice = line("block.block.default_admin_notice", "rupal_admin");
        assert_eq!(notice.target, "block.block.rupal_admin_notice");
        assert_eq!(notice.target_region, "rupal_admin:highlighted");
        let odd = line("block.block.default_admin_odd", "rupal_front");
        assert_eq!(odd.target_region, "rupal_front:content");
        assert_eq!(m.unknown_regions, ["default_admin:nowhere"]);
        // The copy keeps the PHP block's data, with the Rupal theme.
        let (_, data) = plan
            .blocks
            .iter()
            .find(|(n, _)| n == "block.block.rupal_front_notice")
            .unwrap();
        assert_eq!(str_of(data, "theme"), "rupal_front");
        assert_eq!(str_of(data, "plugin"), "block_content:x");
        assert_eq!(weight_of(data), 5);
        assert!(data.get("uuid").is_none());
        let deps = data.get("dependencies").and_then(Value::as_array).unwrap();
        let themes = deps.get("theme").and_then(Value::as_array).unwrap();
        assert_eq!(
            themes.iter().next().and_then(|(_, v)| v.as_str()),
            Some("rupal_front")
        );
        // Own blocks of both themes are written; the PHP blocks are not.
        assert!(
            plan.blocks
                .iter()
                .any(|(n, _)| n == "block.block.rupal_admin_content")
        );
        assert!(
            !plan
                .blocks
                .iter()
                .any(|(n, _)| n.starts_with("block.block.default_admin"))
        );
    }

    #[test]
    fn own_blocks_need_their_module_and_menu() {
        let mut inputs = standard();
        inputs.names.remove("system.menu.content");
        let plan = plan_from(&inputs);
        let content_menu = plan
            .mapping
            .blocks
            .iter()
            .find(|b| b.target == "block.block.rupal_admin_content_menu")
            .unwrap();
        assert_eq!(content_menu.action, BlockAction::Skipped);
        // `user` is enabled: the login block is the theme's own.
        assert!(
            plan.blocks
                .iter()
                .any(|(n, _)| n == "block.block.rupal_front_login")
        );
    }

    #[test]
    fn custom_logo_and_no_admin_theme() {
        let mut inputs = standard();
        inputs.admin = String::new();
        let mut logo = PhpArray::new();
        logo.insert("use_default", Value::Bool(false));
        logo.insert("path", Value::str("public://logo.svg"));
        inputs.logo = Some(logo);
        let plan = plan_from(&inputs);
        assert_eq!(plan.mapping.logo.as_deref(), Some("public://logo.svg"));
        let (_, branding) = plan
            .blocks
            .iter()
            .find(|(n, _)| n == "block.block.rupal_front_branding")
            .unwrap();
        let settings = branding.get("settings").and_then(Value::as_array).unwrap();
        assert_eq!(settings.get("use_site_logo"), Some(&Value::Bool(true)));
        // No admin theme: the default theme's blocks map to the admin theme too.
        assert!(
            plan.blocks
                .iter()
                .any(|(n, _)| n == "block.block.rupal_admin_notice")
        );
    }

    #[test]
    fn rupal_site_has_nothing_to_map() {
        let mut inputs = standard();
        inputs.default = "rupal_front".into();
        let plan = plan_from(&inputs);
        assert_eq!(plan.mapping.status, "nothing to map");
        assert!(plan.blocks.is_empty());
    }

    #[test]
    fn collisions_get_a_suffix() {
        let mut inputs = standard();
        inputs.names.insert("block.block.rupal_front_notice".into());
        let plan = plan_from(&inputs);
        assert!(
            plan.blocks
                .iter()
                .any(|(n, _)| n == "block.block.rupal_front_notice_2")
        );
    }
}
