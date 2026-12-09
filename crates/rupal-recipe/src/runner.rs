//! `RecipeRunner::toBatchOperations()` and its steps on a site database, in
//! the order `drush recipe` runs them: the config checkpoint, then for each
//! recipe (its sub-recipes first, each recipe once) the module installs (in
//! chunks of 20, each module once per run), the theme installs, the
//! recipe's config (`RecipeConfigInstaller::installRecipeConfig()` and the
//! config actions) and its default content. A failing step rolls the
//! configuration back to the checkpoint (`RecipeCommand::
//! rollBackToCheckpoint()`, [`roll_back`]).

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use rupal_config::DatabaseStorage;
use rupal_config::entity::ConfigDependencyManager;
use rupal_database::Connection;
use rupal_installer::module_installer::{self, ModuleOptions};
use rupal_php_compat::{PhpArray, Value};

use crate::action::apply_action;
use crate::checkpoint;
use crate::content::Importer;
use crate::entity::{Site, entity_type_of, entity_types};
use crate::recipe::{Recipe, RecipeLoader, SiteInfo};
use crate::storage::sync_source;
use crate::{RecipeError, Result};

/// The router and menu link rebuild that PHP's `ModuleInstaller::install()`
/// runs after each install (`router.builder->rebuild()`, whose subscriber
/// rebuilds the menu links): the caller has the HTTP site that does it.
pub type AfterInstall = Arc<
    dyn Fn() -> Pin<Box<dyn Future<Output = std::result::Result<(), String>> + Send>> + Send + Sync,
>;

/// The parameters of a run.
#[derive(Clone)]
pub struct RunOptions {
    /// The folder that recipe names with a `/` start from (`SiteInfo::recipe_root`).
    pub recipe_root: PathBuf,
    /// `public://` for the file copies of `hook_install()`.
    pub public_files: Option<PathBuf>,
    /// `--input=<recipe>.<name>=<value>` answers.
    pub inputs: Vec<(String, String)>,
    /// Which modules this binary has.
    pub available: fn(&str) -> bool,
    /// Runs after each module install chunk (menu link rebuild).
    pub after_install: Option<AfterInstall>,
}

impl std::fmt::Debug for RunOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunOptions")
            .field("recipe_root", &self.recipe_root)
            .field("public_files", &self.public_files)
            .field("inputs", &self.inputs)
            .field("after_install", &self.after_install.is_some())
            .finish_non_exhaustive()
    }
}

impl RunOptions {
    /// Options with the binary's module check.
    #[must_use]
    pub fn new(recipe_root: PathBuf) -> Self {
        Self {
            recipe_root,
            public_files: None,
            inputs: Vec::new(),
            available: module_installer::is_available,
            after_install: None,
        }
    }
}

/// What a run did, in batch order.
#[derive(Debug, Clone, Default)]
pub struct RunReport {
    /// The recipe's name.
    pub name: String,
    /// The batch messages (`Installed %modules module.`, ...).
    pub messages: Vec<String>,
    /// Modules installed.
    pub modules: Vec<String>,
    /// Themes installed.
    pub themes: Vec<String>,
}

/// Reads a recipe (`Recipe::createFromDirectory()`) against the site.
///
/// # Errors
///
/// PHP's messages of the recipe file, its validation and configurators.
pub async fn load(conn: &Connection, recipe_root: &Path, path: &Path) -> Result<Recipe> {
    let site = SiteInfo::read(conn, recipe_root).await?;
    let mut loader = RecipeLoader::new(&site, conn).await?;
    loader.create_from_directory(path).await
}

struct Run<'a, 'c> {
    conn: &'c Connection,
    opts: &'a RunOptions,
    module_opts: ModuleOptions,
    site_info: SiteInfo,
    site: Site<'c>,
    visited: Vec<PathBuf>,
    modules: Vec<String>,
    themes: Vec<String>,
    report: RunReport,
}

/// `drush recipe <path>`: reads the recipe, makes the checkpoint "Backup
/// before the '<name>' recipe." and applies it. The caller rebuilds the
/// router/menus and flushes the caches after a run that changed something;
/// after a failure the run has rolled back and rebuilt what PHP rebuilds.
///
/// # Errors
///
/// PHP's message of the failing step. After a failure the configuration is
/// rolled back to the checkpoint ([`roll_back`]).
pub async fn apply(conn: &Connection, opts: &RunOptions, path: &Path) -> Result<RunReport> {
    let recipe = load(conn, &opts.recipe_root, path).await?;
    let unavailable: Vec<String> = std::iter::once(&recipe)
        .chain(recipe.all_recipes())
        .flat_map(|r| r.install.modules.iter())
        .filter(|m| !(opts.available)(m))
        .cloned()
        .fold(Vec::new(), |mut acc, m| {
            if !acc.contains(&m) {
                acc.push(m);
            }
            acc
        });
    if !unavailable.is_empty() {
        return Err(RecipeError::NotPorted(format!(
            "The recipe needs modules that this Rupal binary does not have ({}); applying it",
            unavailable.join(", ")
        )));
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    let id = checkpoint::checkpoint(
        conn,
        &format!("Backup before the '{}' recipe.", recipe.name),
        now,
    )
    .await?;
    let before = checkpoint::snapshot(conn).await?;
    let key_stores = read_key_stores(conn).await?;
    let mut module_opts = ModuleOptions::new();
    module_opts.public_files.clone_from(&opts.public_files);
    module_opts.available = opts.available;
    let mut run = Run {
        conn,
        opts,
        module_opts,
        site_info: SiteInfo::read(conn, &opts.recipe_root).await?,
        site: Site {
            rebuild_menu: opts.after_install.clone(),
            ..Site::new(conn)?
        },
        visited: Vec::new(),
        modules: Vec::new(),
        themes: Vec::new(),
        report: RunReport {
            name: recipe.name.clone(),
            ..RunReport::default()
        },
    };
    let result = Box::pin(run.process(&recipe)).await;
    checkpoint::record(conn, &id, &before).await?;
    if let Err(e) = result {
        // A failed rollback must not hide the error that caused it.
        if let Err(r) = roll_back(
            conn,
            &run.module_opts,
            &run.report.modules,
            &before,
            &key_stores,
        )
        .await
        {
            return Err(RecipeError::Data(format!(
                "{e}\nThe rollback to the checkpoint failed too: {r}"
            )));
        }
        // The uninstalls of the import rebuild the router and the menu links;
        // without them nothing is rebuilt.
        if !run.report.modules.is_empty()
            && let Some(f) = &opts.after_install
        {
            f().await.map_err(RecipeError::Data)?;
        }
        return Err(e);
    }
    Ok(run.report)
}

/// The `config.entity.key_store.*` rows: `(collection, name, value)`.
type KeyStores = Vec<(String, String, Vec<u8>)>;

async fn read_key_stores(conn: &Connection) -> Result<KeyStores> {
    let rows = conn
        .fetch_all(
            &format!(
                "SELECT [collection], [name], [value] FROM {{key_value}} WHERE [collection] LIKE :c{} ORDER BY [collection], [name]",
                conn.driver().like_escape()
            ),
            &rupal_database::args![":c" => rupal_database::like_prefix("config.entity.key_store.")],
        )
        .await?;
    let text = |r: &rupal_database::Row, k: &str| match r.get(k) {
        Some(rupal_database::Value::Str(s)) => s.as_bytes().to_vec(),
        Some(rupal_database::Value::Bytes(b)) => b.clone(),
        _ => Vec::new(),
    };
    Ok(rows
        .iter()
        .map(|r| {
            (
                String::from_utf8_lossy(&text(r, "collection")).into_owned(),
                String::from_utf8_lossy(&text(r, "name")).into_owned(),
                text(r, "value"),
            )
        })
        .collect())
}

/// `RecipeCommand::rollBackToCheckpoint()`: a config import from the
/// checkpoint. The modules the run installed are uninstalled, every config
/// object of every collection gets its data of the checkpoint again (created
/// ones are deleted), the config entity key stores are restored, and the
/// importer's `ConfigSnapshotSubscriber` copies the active config into
/// `config_snapshot`. Nothing happens when nothing changed
/// (`ConfigImporter::import()` without changes).
///
/// Not done: the field storage tables of created field storages stay (PHP
/// drops the tables of deleted storages that hold no data).
///
/// # Errors
///
/// A database or module uninstall error.
pub async fn roll_back(
    conn: &Connection,
    module_opts: &ModuleOptions,
    modules: &[String],
    before: &checkpoint::Snapshot,
    key_stores: &KeyStores,
) -> Result<()> {
    let mut changed = false;
    if !modules.is_empty() {
        let mut list = modules.to_vec();
        list.reverse();
        module_installer::uninstall(conn, module_opts, &list).await?;
        changed = true;
    }
    let now = checkpoint::snapshot(conn).await?;
    let storage = DatabaseStorage::new(conn);
    for (collection, rows) in before {
        for (name, raw) in rows {
            let current = now.get(collection).and_then(|r| r.get(name));
            if current != Some(raw) {
                storage.write_raw(collection, name, raw).await?;
                changed = true;
            }
        }
    }
    for (collection, rows) in &now {
        for name in rows.keys() {
            if !before.get(collection).is_some_and(|r| r.contains_key(name)) {
                storage.delete(collection, name).await?;
                changed = true;
            }
        }
    }
    if !changed {
        return Ok(());
    }
    if read_key_stores(conn).await? != *key_stores {
        conn.query(
            &format!(
                "DELETE FROM {{key_value}} WHERE [collection] LIKE :c{}",
                conn.driver().like_escape()
            ),
            &rupal_database::args![":c" => rupal_database::like_prefix("config.entity.key_store.")],
        )
        .await?;
        for (collection, name, value) in key_stores {
            conn.query(
                "INSERT INTO {key_value} ([collection], [name], [value]) VALUES (:c, :n, :v)",
                &rupal_database::args![
                    ":c" => collection.as_str(),
                    ":n" => name.as_str(),
                    ":v" => rupal_database::Value::Bytes(value.clone())
                ],
            )
            .await?;
        }
    }
    // ConfigSnapshotSubscriber::onConfigImporterImport():
    // replaceStorageContents(config.storage, config.storage.snapshot).
    let snapshot = DatabaseStorage::with_table(conn, "config_snapshot");
    snapshot.ensure_table().await?;
    conn.query(
        "DELETE FROM {config_snapshot}",
        &rupal_database::Args::default(),
    )
    .await?;
    conn.query(
        "INSERT INTO {config_snapshot} ([collection], [name], [data]) SELECT [collection], [name], [data] FROM {config}",
        &rupal_database::Args::default(),
    )
    .await?;
    Ok(())
}

impl Run<'_, '_> {
    async fn active_names(&self) -> Result<Vec<String>> {
        Ok(DatabaseStorage::without_caches(self.conn)
            .list_all("", "")
            .await?)
    }

    /// `toBatchOperationsRecipe()` and the steps, run at once.
    async fn process(&mut self, recipe: &Recipe) -> Result<()> {
        if self.visited.contains(&recipe.path) {
            return Ok(());
        }
        self.visited.push(recipe.path.clone());
        for sub in &recipe.recipes {
            Box::pin(self.process(sub)).await?;
        }
        let mut new_modules = Vec::new();
        // Modules that are not part of Rupal's product are skipped on a
        // site on Rupal's themes.
        let rupal_site = module_installer::on_rupal_themes(self.conn).await?;
        for m in &recipe.install.modules {
            if rupal_site && rupal_extension::NOT_IN_RUPAL.contains(&m.as_str()) {
                continue;
            }
            if !self.modules.contains(m) {
                new_modules.push(m.clone());
                self.modules.push(m.clone());
            }
        }
        for chunk in new_modules.chunks(20) {
            self.site_info = SiteInfo::read(self.conn, &self.opts.recipe_root).await?;
            let active = self.active_names().await?;
            let storage = recipe.config.config_storage(&self.site_info, &active)?;
            module_installer::install_syncing(
                self.conn,
                &self.module_opts,
                chunk,
                &sync_source(&storage),
            )
            .await?;
            if let Some(f) = &self.opts.after_install {
                f().await.map_err(RecipeError::Data)?;
            }
            let names: Vec<String> = chunk
                .iter()
                .map(|m| {
                    self.site_info
                        .extensions
                        .get(m)
                        .map_or_else(|| m.clone(), |e| e.label.clone())
                })
                .collect();
            self.report.messages.push(if chunk.len() == 1 {
                format!("Installed {} module.", names.join(", "))
            } else {
                format!("Installed {} modules: {}.", chunk.len(), names.join(", "))
            });
            self.report.modules.extend(chunk.iter().cloned());
        }
        for theme in &recipe.install.themes {
            if self.themes.contains(theme) {
                continue;
            }
            self.themes.push(theme.clone());
            self.site_info = SiteInfo::read(self.conn, &self.opts.recipe_root).await?;
            let active = self.active_names().await?;
            let storage = recipe.config.config_storage(&self.site_info, &active)?;
            module_installer::install_theme_syncing(
                self.conn,
                &self.module_opts,
                theme,
                &sync_source(&storage),
            )
            .await?;
            let label = self
                .site_info
                .extensions
                .get(theme)
                .map_or_else(|| theme.clone(), |e| e.label.clone());
            self.report
                .messages
                .push(format!("Installed {label} theme."));
            self.report.themes.push(theme.clone());
        }
        if recipe.config.has_tasks() {
            self.install_config(recipe).await?;
            self.report.messages.push(format!(
                "Installed configuration for {} recipe.",
                recipe.name
            ));
        }
        if !recipe.content.data.is_empty() {
            let inst = self.site.installed().await?;
            Importer::new(self.conn, &inst.langcode)
                .with_public_files(self.opts.public_files.clone())
                .import(&recipe.content)
                .await?;
            self.report
                .messages
                .push(format!("Created content for {} recipe.", recipe.name));
        }
        Ok(())
    }

    /// `installConfig()`: `installRecipeConfig()` then the actions.
    async fn install_config(&mut self, recipe: &Recipe) -> Result<()> {
        self.site_info = SiteInfo::read(self.conn, &self.opts.recipe_root).await?;
        let active = self.active_names().await?;
        let storage = recipe.config.config_storage(&self.site_info, &active)?;
        let list: Vec<(String, PhpArray)> = storage
            .iter()
            .filter(|(n, _)| !active.contains(n))
            .map(|(n, d)| (n.clone(), d.clone()))
            .collect();
        // `array_merge(array_flip($dependency_manager->sortAll()), ...)`:
        // installRecipeConfig() sorts once and createConfiguration() sorts
        // the sorted list again; the second sort's graph follows the first
        // order, so both sorts are needed for PHP's save order.
        let list = presort(list);
        // The text formats the editors' presave reads.
        let mut formats: Vec<(String, PhpArray)> = list
            .iter()
            .filter(|(n, _)| n.starts_with("filter.format."))
            .cloned()
            .collect();
        let db = DatabaseStorage::without_caches(self.conn);
        for n in db.list_all("", "filter.format.").await? {
            if let Some(Value::Array(a)) = db.read("", &n).await? {
                formats.push((n, a));
            }
        }
        let pre_save = move |name: &str, data: &PhpArray| -> PhpArray {
            if !name.starts_with("editor.editor.") {
                return data.clone();
            }
            let format = format!(
                "filter.format.{}",
                data.get("format")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
            );
            let f = formats.iter().find(|(n, _)| *n == format).map(|(_, d)| d);
            crate::presave::editor_pre_save(data, f)
        };
        if !list.is_empty() {
            let names: Vec<String> = list.iter().map(|(n, _)| n.clone()).collect();
            module_installer::create_configuration(
                self.conn,
                &self.module_opts,
                list,
                Some(&pre_save),
            )
            .await?;
            // installRecipeConfig(): the created config of a FullyValidatable
            // schema is validated.
            let inst = self.site.installed().await?;
            let registry = self.site.registry(&inst)?;
            for n in &names {
                crate::validate::fully_validate(&self.site, &inst, &registry, n).await?;
            }
        }
        let actions = recipe.config.actions();
        if actions.is_empty() {
            return Ok(());
        }
        let values = recipe.input_values(self.conn, &self.opts.inputs).await?;
        let replace: Vec<(String, Value)> = values
            .into_iter()
            .map(|(k, v)| (format!("${{{k}}}"), v))
            .collect();
        for (config_name, list) in actions {
            if config_name.contains("${") {
                let inst = self.site.installed().await?;
                if entity_type_of(&entity_types(&inst), &config_name).is_none() {
                    return Err(RecipeError::Action(format!(
                        "The entity type for the config name '{config_name}' could not be identified."
                    )));
                }
            }
            let name = replace_text(&config_name, &replace);
            for (action_id, data) in list {
                apply_action(
                    &self.site,
                    &action_id,
                    &name,
                    &replace_values(&data, &replace),
                )
                .await?;
            }
        }
        Ok(())
    }
}

/// The config list in `ConfigDependencyManager::sortAll()` order, names the
/// manager does not return (simple config) after it in their order.
fn presort(list: Vec<(String, PhpArray)>) -> Vec<(String, PhpArray)> {
    let values: Vec<(String, Value)> = list
        .iter()
        .map(|(n, d)| (n.clone(), Value::Array(d.clone())))
        .collect();
    let mut manager = ConfigDependencyManager::default();
    manager.set_data(values.iter().map(|(n, v)| (n.clone(), v)));
    let order = manager.sort_all();
    let mut rest = list;
    let mut out = Vec::with_capacity(rest.len());
    for name in order {
        if let Some(i) = rest.iter().position(|(n, _)| *n == name) {
            out.push(rest.remove(i));
        }
    }
    out.extend(rest);
    out
}

/// `str_replace($keys, $values, $text)` with the input values as strings.
fn replace_text(text: &str, replace: &[(String, Value)]) -> String {
    let mut out = text.to_owned();
    for (k, v) in replace {
        let v = match v {
            Value::String(s) => String::from_utf8_lossy(s).into_owned(),
            Value::Int(i) => i.to_string(),
            Value::Float(f) => rupal_php_compat::float_to_string(*f),
            Value::Bool(true) => "1".into(),
            _ => String::new(),
        };
        out = out.replace(k.as_str(), &v);
    }
    out
}

/// `replaceInputValues()`.
fn replace_values(data: &Value, replace: &[(String, Value)]) -> Value {
    match data {
        Value::String(s) => Value::str(&replace_text(&String::from_utf8_lossy(s), replace)),
        Value::Array(a) => Value::Array(
            a.iter()
                .map(|(k, v)| (k.clone(), replace_values(v, replace)))
                .collect(),
        ),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(deps: &[(&str, &str)]) -> PhpArray {
        let mut d = PhpArray::new();
        for (kind, name) in deps {
            let mut l = PhpArray::new();
            l.push(Value::str(name));
            d.insert(*kind, Value::Array(l));
        }
        let mut a = PhpArray::new();
        a.insert("dependencies", Value::Array(d));
        a
    }

    /// core_recommended_admin_theme on PHP saves the imported blocks in this
    /// order (key store `theme:default_admin` of `drush recipe`): the
    /// second `sortAll()` of createConfiguration() runs on the first one's
    /// order.
    #[test]
    fn presort_then_sort_follows_php() {
        let sys = [("module", "system"), ("theme", "default_admin")];
        let theme = [("theme", "default_admin")];
        let list: Vec<(String, PhpArray)> = [
            ("breadcrumbs", &sys[..]),
            ("content", &sys[..]),
            ("local_actions", &theme[..]),
            ("messages", &sys[..]),
            ("primary_local_tasks", &theme[..]),
            ("secondary_local_tasks", &theme[..]),
        ]
        .iter()
        .map(|(n, d)| (format!("block.block.default_admin_{n}"), block(d)))
        .collect();
        let sorted = presort(list);
        let mut manager = ConfigDependencyManager::default();
        let values: Vec<(String, Value)> = sorted
            .iter()
            .map(|(n, d)| (n.clone(), Value::Array(d.clone())))
            .collect();
        manager.set_data(values.iter().map(|(n, v)| (n.clone(), v)));
        let order: Vec<String> = manager
            .sort_all()
            .into_iter()
            .map(|n| {
                n.trim_start_matches("block.block.default_admin_")
                    .to_owned()
            })
            .collect();
        assert_eq!(
            order,
            [
                "local_actions",
                "primary_local_tasks",
                "secondary_local_tasks",
                "breadcrumbs",
                "content",
                "messages"
            ]
        );
    }
}
