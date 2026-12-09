//! `Recipe::createFromDirectory()`: `recipe.yml` parsing and validation with
//! PHP's violation messages (`Recipe::parse()`), and the configurators
//! (`RecipeConfigurator`, `InstallConfigurator`, `ConfigConfigurator`,
//! `InputConfigurator`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rupal_config::DatabaseStorage;
use rupal_database::Connection;
use rupal_installer::config::key_text;
use rupal_installer::extension::{ExtensionKind, ExtensionList};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::content::Finder;
use crate::storage::{self, RecipeStorage};
use crate::{RecipeError, Result};

/// The installed site a recipe is read against.
#[derive(Debug, Clone)]
pub struct SiteInfo {
    /// The folder that recipe names with a `/` start from
    /// (`core/recipes/basic_block_type`, PHP's app root). Rupal reads the recipes it is given and the ones they name:
    /// input, like the PHP site of an import.
    pub recipe_root: PathBuf,
    /// The declared extensions.
    pub extensions: ExtensionList,
    /// The install profile.
    pub profile: String,
    /// The installed modules.
    pub modules: Vec<String>,
    /// The installed themes.
    pub themes: Vec<String>,
}

impl SiteInfo {
    /// Reads `core.extension` of the site.
    ///
    /// # Errors
    ///
    /// No `core.extension` or a database error.
    pub async fn read(conn: &Connection, recipe_root: &Path) -> Result<Self> {
        let storage = DatabaseStorage::without_caches(conn);
        let ext = storage.read("", "core.extension").await?.ok_or_else(|| {
            RecipeError::Data("no config core.extension: is Drupal installed?".into())
        })?;
        let names = |key: &str| -> Vec<String> {
            ext.get(key)
                .and_then(Value::as_array)
                .map(|a| a.iter().map(|(k, _)| key_text(k)).collect())
                .unwrap_or_default()
        };
        Ok(Self {
            recipe_root: recipe_root.to_path_buf(),
            extensions: ExtensionList::declared(),
            profile: ext
                .get("profile")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            modules: names("module"),
            themes: names("theme"),
        })
    }

    fn is_module(&self, name: &str) -> bool {
        self.extensions
            .get(name)
            .is_some_and(|e| matches!(e.kind, ExtensionKind::Module | ExtensionKind::Profile))
    }

    fn is_theme(&self, name: &str) -> bool {
        self.extensions
            .get(name)
            .is_some_and(|e| e.kind == ExtensionKind::Theme)
    }
}

/// `strict` of a recipe's config section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Strict {
    /// `strict: true` (the default): all of the recipe's config.
    All,
    /// `strict: false`.
    None,
    /// A list of config names.
    Names(Vec<String>),
}

/// `ConfigConfigurator`.
#[derive(Debug, Clone)]
pub struct ConfigConfigurator {
    /// The `config` section as written.
    pub config: PhpArray,
    /// `<recipe>/config` when it is a folder.
    pub recipe_config_directory: Option<PathBuf>,
    /// `strict`.
    pub strict: Strict,
}

impl ConfigConfigurator {
    /// `getConfigStorage()` against the active config names of the moment.
    ///
    /// # Errors
    ///
    /// An unknown extension in `import` (PHP: "<ext> is not a theme or
    /// module"), a file that does not parse.
    pub fn config_storage(&self, site: &SiteInfo, active: &[String]) -> Result<RecipeStorage> {
        storage::config_storage(self, site, active)
    }

    /// `hasTasks()`.
    #[must_use]
    pub fn has_tasks(&self) -> bool {
        self.recipe_config_directory.is_some() || !self.config.is_empty()
    }

    /// The `actions` section: config name → (action ID → data), in order.
    #[must_use]
    pub fn actions(&self) -> Vec<(String, Vec<(String, Value)>)> {
        let Some(Value::Array(actions)) = self.config.get("actions") else {
            return Vec::new();
        };
        actions
            .iter()
            .map(|(name, list)| {
                let list = match list {
                    Value::Array(a) => a.iter().map(|(k, v)| (key_text(k), v.clone())).collect(),
                    _ => Vec::new(),
                };
                (key_text(name), list)
            })
            .collect()
    }
}

/// `InstallConfigurator`: the modules and themes to install, without the
/// installed ones, dependencies added, by descending weight.
#[derive(Debug, Clone, Default)]
pub struct InstallConfigurator {
    /// Modules.
    pub modules: Vec<String>,
    /// Themes.
    pub themes: Vec<String>,
}

/// One input of a recipe (`input:`), with its value once collected.
#[derive(Debug, Clone)]
pub struct Input {
    /// The input name (local to the recipe).
    pub name: String,
    /// `data_type`.
    pub data_type: String,
    /// The definition (`default`, `prompt`, `form`, ...).
    pub definition: PhpArray,
}

/// A recipe (`Recipe`).
#[derive(Debug, Clone)]
pub struct Recipe {
    /// `name`.
    pub name: String,
    /// `description`.
    pub description: String,
    /// `type`.
    pub r#type: String,
    /// The recipes it applies first (`RecipeConfigurator::$recipes`).
    pub recipes: Vec<Recipe>,
    /// `install`.
    pub install: InstallConfigurator,
    /// `config`.
    pub config: ConfigConfigurator,
    /// `input`.
    pub input: Vec<Input>,
    /// The default content of `content/`.
    pub content: Finder,
    /// The recipe folder.
    pub path: PathBuf,
    /// `extra`.
    pub extra: PhpArray,
}

impl Recipe {
    /// `listAllRecipes()` of its `RecipeConfigurator`: the sub-recipes, depth
    /// first, each once.
    #[must_use]
    pub fn all_recipes(&self) -> Vec<&Recipe> {
        let mut out: Vec<&Recipe> = Vec::new();
        for r in &self.recipes {
            for x in std::iter::once(r).chain(r.all_recipes()) {
                if !out.iter().any(|o| o.path == x.path) {
                    out.push(x);
                }
            }
        }
        out
    }

    /// `RecipeConfigurator::listAllExtensions()`.
    #[must_use]
    pub fn all_extensions(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for r in self.all_recipes() {
            for e in r.install.modules.iter().chain(&r.install.themes) {
                if !out.contains(e) {
                    out.push(e.clone());
                }
            }
        }
        out
    }

    /// The default values of the inputs (`InputConfigurator::getValues()`
    /// after `collectAll()` without answers), keyed by input name.
    ///
    /// # Errors
    ///
    /// PHP's message of a default from a config object or environment
    /// variable that does not exist.
    pub async fn input_values(
        &self,
        conn: &Connection,
        answers: &[(String, String)],
    ) -> Result<Vec<(String, Value)>> {
        let prefix = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut out = Vec::new();
        for input in &self.input {
            let full = format!("{prefix}.{}", input.name);
            let value = match answers.iter().find(|(n, _)| *n == full) {
                Some((_, v)) => Value::str(v),
                None => default_value(conn, &input.definition).await?,
            };
            out.push((input.name.clone(), cast_input(&input.data_type, value)));
        }
        Ok(out)
    }
}

/// `InputConfigurator::getDefaultValue()`.
async fn default_value(conn: &Connection, definition: &PhpArray) -> Result<Value> {
    let settings = match definition.get("default") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let source = settings
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("value");
    match source {
        "config" => {
            let pair: Vec<String> = settings
                .get("config")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            let (Some(name), Some(key)) = (pair.first(), pair.get(1)) else {
                return Ok(Value::Null);
            };
            let storage = DatabaseStorage::without_caches(conn);
            match storage.read("", name).await? {
                Some(Value::Array(data)) => {
                    Ok(nested_get(&data, key).cloned().unwrap_or(Value::Null))
                }
                _ => match settings.get("fallback") {
                    Some(v) => Ok(v.clone()),
                    None => Err(RecipeError::Data(format!(
                        "The '{name}' config object does not exist."
                    ))),
                },
            }
        }
        "env" => {
            let name = settings
                .get("env")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if name.is_empty() {
                return Err(RecipeError::Data(
                    "The name of the environment variable cannot be empty.".into(),
                ));
            }
            match std::env::var(name) {
                Ok(v) => Ok(Value::str(&v)),
                Err(_) => match settings.get("fallback") {
                    Some(v) => Ok(v.clone()),
                    None => Err(RecipeError::Data(format!(
                        "The '{name}' environment variable is not defined."
                    ))),
                },
            }
        }
        _ => Ok(settings.get("value").cloned().unwrap_or(Value::Null)),
    }
}

/// `Config::get('a.b')`.
fn nested_get<'a>(data: &'a PhpArray, key: &str) -> Option<&'a Value> {
    let mut parts = key.split('.');
    let mut cur = data.get(ArrayKey::php(parts.next()?.as_bytes()))?;
    for p in parts {
        cur = cur.as_array()?.get(ArrayKey::php(p.as_bytes()))?;
    }
    Some(cur)
}

/// The primitive data types' casts of an input value (`setValue()` +
/// `getValue()`).
fn cast_input(data_type: &str, v: Value) -> Value {
    let text = |v: &Value| match v {
        Value::String(s) => String::from_utf8_lossy(s).into_owned(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Bool(b) => {
            if *b {
                "1".into()
            } else {
                String::new()
            }
        }
        _ => String::new(),
    };
    match data_type {
        "integer" => match v {
            Value::Int(_) => v,
            other => Value::Int(text(&other).trim().parse().unwrap_or(0)),
        },
        "boolean" => match v {
            Value::Bool(_) => v,
            other => {
                let t = text(&other);
                Value::Bool(!(t.is_empty() || t == "0" || t.eq_ignore_ascii_case("false")))
            }
        },
        "float" => match v {
            Value::Float(_) => v,
            other => Value::Float(text(&other).trim().parse().unwrap_or(0.0)),
        },
        _ => v,
    }
}

/// Reads recipes (`RecipeConfigurator::getIncludedRecipe()` keeps one
/// instance per path, like its static cache).
#[derive(Debug)]
pub struct RecipeLoader<'a> {
    site: &'a SiteInfo,
    conn: &'a Connection,
    cache: HashMap<PathBuf, Recipe>,
    /// The active config names when the loader was made (the strict check
    /// and the non-strict filter of the configurators read the site once,
    /// before anything is applied).
    active: Vec<String>,
}

/// One violation: property path and message.
type Violations = Vec<(String, String)>;

impl<'a> RecipeLoader<'a> {
    /// A loader for the site of `conn`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn new(site: &'a SiteInfo, conn: &'a Connection) -> Result<Self> {
        let storage = DatabaseStorage::without_caches(conn);
        let active = storage.list_all("", "").await?;
        Ok(Self {
            site,
            conn,
            cache: HashMap::new(),
            active,
        })
    }

    /// `RecipeConfigurator::getIncludedRecipe($include_path, $name)`.
    ///
    /// # Errors
    ///
    /// PHP's `UnknownRecipeException` message, or the errors of
    /// [`Self::create_from_directory`].
    pub async fn included_recipe(&mut self, include_path: &Path, name: &str) -> Result<Recipe> {
        let path = self.included_path(include_path, name);
        if let Some(r) = self.cache.get(&path) {
            return Ok(r.clone());
        }
        if path.join("recipe.yml").is_file() {
            let r = Box::pin(self.create_from_directory(&path)).await?;
            self.cache.insert(path, r.clone());
            return Ok(r);
        }
        let search = path
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        Err(RecipeError::UnknownRecipe(format!(
            "Can not find the {name} recipe, search path: {search}"
        )))
    }

    fn included_path(&self, include_path: &Path, name: &str) -> PathBuf {
        if name.contains('/') {
            self.site.recipe_root.join(name)
        } else {
            include_path.join(name)
        }
    }

    /// `Recipe::createFromDirectory($path)`.
    ///
    /// # Errors
    ///
    /// PHP's `RecipeFileException` (missing file, violations),
    /// `UnknownRecipeException`, `RecipeMissingExtensionsException`,
    /// `RecipePreExistingConfigException` messages.
    pub async fn create_from_directory(&mut self, path: &Path) -> Result<Recipe> {
        let path = path.to_path_buf();
        let file = path.join("recipe.yml");
        let data = self.parse(&file).await?;
        let include_path = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut recipes = Vec::new();
        for name in strings(data.get("recipes")) {
            recipes.push(self.included_recipe(&include_path, &name).await?);
        }
        let install = self.install_configurator(&strings(data.get("install")))?;
        let config_section = match data.get("config") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let config = self.config_configurator(config_section, &path).await?;
        let input = match data.get("input") {
            Some(Value::Array(a)) => a
                .iter()
                .map(|(k, v)| {
                    let def = v.as_array().cloned().unwrap_or_default();
                    Input {
                        name: key_text(k),
                        data_type: def
                            .get("data_type")
                            .and_then(Value::as_str)
                            .unwrap_or("string")
                            .to_owned(),
                        definition: def,
                    }
                })
                .collect(),
            _ => Vec::new(),
        };
        let content = Finder::new(&path.join("content"))?;
        let text = |k: &str| {
            data.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Ok(Recipe {
            name: text("name"),
            description: text("description"),
            r#type: text("type"),
            recipes,
            install,
            config,
            input,
            content,
            extra: match data.get("extra") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            },
            path,
        })
    }

    /// `Recipe::parse()`: the file, then the constraint collection; the
    /// violations in PHP's order and words.
    async fn parse(&mut self, file: &Path) -> Result<PhpArray> {
        let shown = file.display().to_string();
        if !file.is_file() {
            return Err(RecipeError::File(format!("There is no {shown} file")));
        }
        let raw = std::fs::read(file).map_err(|e| RecipeError::File(format!("{shown}: {e}")))?;
        if raw.is_empty() {
            return Err(RecipeError::File(format!(
                "{shown} does not exist or could not be read."
            )));
        }
        let data = match rupal_yaml::decode(&raw) {
            Ok(Value::Array(a)) => a,
            Ok(_) => PhpArray::new(),
            Err(e) => return Err(RecipeError::File(e.to_string())),
        };
        let include_path = file
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let own_name = file
            .parent()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let violations = self.validate(&data, &include_path, &own_name).await?;
        if !violations.is_empty() {
            let mut lines = vec![format!("Validation errors were found in {shown}:")];
            for (p, m) in violations {
                lines.push(format!("- {p}: {m}"));
            }
            return Err(RecipeError::File(lines.join("\n")));
        }
        Ok(data)
    }

    #[allow(clippy::too_many_lines)]
    async fn validate(
        &mut self,
        data: &PhpArray,
        include_path: &Path,
        own_name: &str,
    ) -> Result<Violations> {
        const FIELDS: [&str; 9] = [
            "name",
            "description",
            "type",
            "recipes",
            "install",
            "input",
            "config",
            "content",
            "extra",
        ];
        let mut v: Violations = Vec::new();
        // name
        match data.get("name") {
            None => v.push(("[name]".into(), "This field is missing.".into())),
            Some(name) => {
                label_checks(
                    &mut v,
                    "[name]",
                    name,
                    true,
                    "Recipe names cannot span multiple lines or contain control characters.",
                    false,
                );
            }
        }
        if let Some(d) = data.get("description") {
            label_checks(
                &mut v,
                "[description]",
                d,
                false,
                "The recipe description cannot contain control characters, only visible characters.",
                true,
            );
        }
        if let Some(t) = data.get("type") {
            label_checks(
                &mut v,
                "[type]",
                t,
                true,
                "Recipe type cannot span multiple lines or contain control characters.",
                false,
            );
        }
        if let Some(Value::Array(recipes)) = data.get("recipes") {
            for (k, r) in recipes.iter() {
                let p = format!("[recipes][{}]", key_text(k));
                let Some(name) = string_check(&mut v, &p, r) else {
                    continue;
                };
                if name.is_empty() {
                    v.push((p, "This value should not be blank.".into()));
                    continue;
                }
                if name == own_name {
                    v.push((p, format!("The \"{name}\" recipe cannot depend on itself.")));
                    continue;
                }
                match self.included_recipe(include_path, &name).await {
                    Ok(_) => {}
                    Err(RecipeError::UnknownRecipe(_)) => {
                        v.push((p, format!("The {name} recipe does not exist.")));
                    }
                    Err(e) => return Err(e),
                }
            }
        }
        if let Some(Value::Array(install)) = data.get("install") {
            for (k, e) in install.iter() {
                let p = format!("[install][{}]", key_text(k));
                let Some(name) = string_check(&mut v, &p, e) else {
                    continue;
                };
                if name.is_empty() {
                    v.push((p, "This value should not be blank.".into()));
                    continue;
                }
                let name = dependency_name(&name);
                if self.site.extensions.get(&name).is_none() {
                    v.push((p, format!("\"{name}\" is not a known module or theme.")));
                }
            }
        }
        if let Some(input) = data.get("input") {
            self.validate_input(&mut v, input);
        }
        if let Some(config) = data.get("config") {
            self.validate_config(&mut v, config, data, include_path)
                .await?;
        }
        if let Some(c) = data.get("content")
            && !matches!(c, Value::Array(_))
        {
            v.push((
                "[content]".into(),
                "This value should be of type array.".into(),
            ));
        }
        if let Some(extra) = data.get("extra") {
            match extra {
                Value::Array(a) if !is_list(a) || a.is_empty() => {
                    for (k, _) in a.iter() {
                        let name = key_text(k);
                        if !is_function_name(&name) {
                            v.push((
                                "[extra]".into(),
                                format!("{name} is not a valid extension name."),
                            ));
                        }
                    }
                }
                _ => v.push((
                    "[extra]".into(),
                    "This value should be of type associative_array.".into(),
                )),
            }
        }
        for (k, _) in data.iter() {
            let key = key_text(k);
            if !FIELDS.contains(&key.as_str()) {
                v.push((format!("[{key}]"), "This field was not expected.".into()));
            }
        }
        Ok(v)
    }

    fn validate_input(&self, v: &mut Violations, input: &Value) {
        let Value::Array(input) = input else {
            v.push((
                "[input]".into(),
                "This value should be of type associative_array.".into(),
            ));
            return;
        };
        for (k, def) in input.iter() {
            let base = format!("[input][{}]", key_text(k));
            let Value::Array(def) = def else {
                v.push((base, "This value should be of type array.".into()));
                continue;
            };
            for field in ["description", "data_type", "default"] {
                if !def.contains_key(field) {
                    v.push((format!("{base}[{field}]"), "This field is missing.".into()));
                }
            }
            if let Some(Value::Array(d)) = def.get("default") {
                match d.get("source").and_then(Value::as_str) {
                    None => v.push((
                        format!("{base}[default][source]"),
                        "This field is missing.".into(),
                    )),
                    Some(src) if !["value", "config", "env"].contains(&src) => v.push((
                        format!("{base}[default][source]"),
                        "The value you selected is not a valid choice.".into(),
                    )),
                    Some(src) => {
                        if !d.contains_key(src) {
                            v.push((
                                format!("{base}[default]"),
                                format!("The '{src}' key is required."),
                            ));
                        }
                    }
                }
            }
        }
    }

    async fn validate_config(
        &mut self,
        v: &mut Violations,
        config: &Value,
        data: &PhpArray,
        include_path: &Path,
    ) -> Result<()> {
        let Value::Array(config) = config else {
            v.push((
                "[config]".into(),
                "This value should be of type array.".into(),
            ));
            return Ok(());
        };
        if let Some(Value::Array(import)) = config.get("import") {
            for (k, names) in import.iter() {
                let p = format!("[config][import][{}]", key_text(k));
                let ok = match names {
                    Value::Null => true,
                    Value::String(s) => s.as_slice() == b"*",
                    Value::Array(a) => a.iter().all(|(_, n)| config_name_ok(n)),
                    _ => false,
                };
                if !ok {
                    v.push((p, "This value should satisfy at least one of the following constraints: [1] This value should be identical to string \"*\". [2] Each element of this collection should satisfy its own set of constraints.".into()));
                }
            }
        }
        if let Some(strict) = config.get("strict") {
            let ok = match strict {
                Value::Bool(_) | Value::Null => true,
                Value::Array(a) => a.iter().all(|(_, n)| config_name_ok(n)),
                _ => false,
            };
            if !ok {
                v.push((
                    "[config][strict]".into(),
                    "This value must be a boolean, or a list of config names.".into(),
                ));
            }
        }
        if let Some(Value::Array(actions)) = config.get("actions") {
            for (k, list) in actions.iter() {
                let name = key_text(k);
                let p = format!("[config][actions][{name}]");
                match list {
                    Value::Array(a) if !a.is_empty() => {}
                    Value::Array(_) | Value::Null => {
                        v.push((p, "This value should not be blank.".into()));
                        continue;
                    }
                    _ => {
                        v.push((p.clone(), "This value should be of type array.".into()));
                        continue;
                    }
                }
                if let Some(m) = self
                    .validate_config_actions(&name, data, include_path)
                    .await?
                {
                    v.push((p, m));
                }
            }
        }
        for (k, _) in config.iter() {
            let key = key_text(k);
            if !["import", "strict", "actions"].contains(&key.as_str()) {
                v.push((
                    format!("[config][{key}]"),
                    "This field was not expected.".into(),
                ));
            }
        }
        Ok(())
    }

    /// `Recipe::validateConfigActions()`.
    async fn validate_config_actions(
        &mut self,
        config_name: &str,
        data: &PhpArray,
        include_path: &Path,
    ) -> Result<Option<String>> {
        if config_name.starts_with('?') {
            return Ok(None);
        }
        let provider = config_name.split('.').next().unwrap_or_default();
        if provider == "core" {
            return Ok(None);
        }
        let mut all: Vec<String> = self.site.modules.clone();
        all.extend(self.site.themes.iter().cloned());
        all.extend(strings(data.get("install")));
        for name in strings(data.get("recipes")) {
            let r = self.included_recipe(include_path, &name).await?;
            for x in std::iter::once(&r).chain(r.all_recipes()) {
                all.extend(x.install.modules.iter().cloned());
                all.extend(x.install.themes.iter().cloned());
            }
        }
        all.extend(
            self.site
                .extensions
                .of_kind(ExtensionKind::Module)
                .filter(|e| e.required)
                .map(|e| e.name.clone()),
        );
        if all.iter().any(|e| e == provider) {
            return Ok(None);
        }
        Ok(Some(format!(
            "Config actions cannot be applied to {config_name} because the {provider} extension is not installed, and is not installed by this recipe or any of the recipes it depends on."
        )))
    }

    /// `new InstallConfigurator($extensions, ...)`.
    fn install_configurator(&self, extensions: &[String]) -> Result<InstallConfigurator> {
        let site = self.site;
        let mut names: Vec<String> = Vec::new();
        for e in extensions {
            let n = dependency_name(e);
            if !names.contains(&n) {
                names.push(n);
            }
        }
        let mut modules: Vec<String> = names
            .iter()
            .filter(|n| site.is_module(n))
            .cloned()
            .collect();
        let mut themes: Vec<String> = names.iter().filter(|n| site.is_theme(n)).cloned().collect();
        let mut missing: Vec<String> = names
            .iter()
            .filter(|n| !modules.contains(n) && !themes.contains(n))
            .cloned()
            .collect();
        for t in themes.clone() {
            if let Some(ext) = site.extensions.get(&t) {
                for d in &ext.dependencies {
                    if site.is_module(d) {
                        modules.push(d.clone());
                    }
                }
            }
        }
        let graph = site.extensions.module_graph(&site.profile);
        for m in modules.clone() {
            modules.extend(graph.requires(&m).iter().cloned());
        }
        let mut unique: Vec<String> = Vec::new();
        for m in modules {
            if !unique.contains(&m) && !site.modules.contains(&m) {
                unique.push(m);
            }
        }
        for m in &unique {
            if site.extensions.get(m).is_none() && !missing.contains(m) {
                missing.push(m.clone());
            }
        }
        // Base themes (`requires` minus the module dependencies).
        let mut i = 0;
        while i < themes.len() {
            if let Some(base) = site
                .extensions
                .get(&themes[i])
                .and_then(|t| t.info.get("base theme"))
                .and_then(Value::as_str)
                && !themes.iter().any(|x| x == base)
            {
                themes.push(base.to_owned());
            }
            i += 1;
        }
        themes.retain(|t| !site.themes.contains(t));
        for t in &themes {
            if site.extensions.get(t).is_none() && !missing.contains(t) {
                missing.push(t.clone());
            }
        }
        if !missing.is_empty() {
            missing.sort();
            return Err(RecipeError::MissingExtensions(format!(
                "The following extensions are missing and are required for this recipe: {}",
                missing.join(", ")
            )));
        }
        // arsort(): descending `sort`, stable.
        unique.sort_by_key(|m| std::cmp::Reverse(graph.weight(m)));
        Ok(InstallConfigurator {
            modules: unique,
            themes,
        })
    }

    /// `new ConfigConfigurator(...)`: the strict check against the active
    /// configuration.
    async fn config_configurator(
        &self,
        config: PhpArray,
        path: &Path,
    ) -> Result<ConfigConfigurator> {
        let dir = path.join("config");
        let strict = match config.get("strict") {
            None | Some(Value::Bool(true)) => Strict::All,
            Some(Value::Array(a)) if !a.is_empty() => Strict::Names(
                a.iter()
                    .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                    .collect(),
            ),
            _ => Strict::None,
        };
        let configurator = ConfigConfigurator {
            config,
            recipe_config_directory: dir.is_dir().then_some(dir),
            strict,
        };
        let recipe_storage = configurator.config_storage(self.site, &self.active)?;
        let names: Vec<String> = match &configurator.strict {
            Strict::All => recipe_storage.keys().cloned().collect(),
            Strict::None => Vec::new(),
            Strict::Names(n) => n.clone(),
        };
        let storage = DatabaseStorage::without_caches(self.conn);
        for name in names {
            let Some(Value::Array(mut active)) = storage.read("", &name).await? else {
                continue;
            };
            if active.is_empty() {
                continue;
            }
            active.remove("uuid");
            active.remove("_core");
            if php_empty(active.get("dependencies")) {
                active.remove("dependencies");
            }
            let mut recipe = recipe_storage.get(&name).cloned().unwrap_or_default();
            if php_empty(recipe.get("dependencies")) {
                recipe.remove("dependencies");
            }
            if sort_recursive(&active) != sort_recursive(&recipe) {
                return Err(RecipeError::PreExistingConfig(format!(
                    "The configuration '{name}' exists already and does not match the recipe's configuration"
                )));
            }
        }
        Ok(configurator)
    }
}

/// `SortArray::sortByKeyRecursive()`.
fn sort_recursive(a: &PhpArray) -> PhpArray {
    let mut items: Vec<(ArrayKey, Value)> = a
        .iter()
        .map(|(k, v)| {
            let v = match v {
                Value::Array(inner) => Value::Array(sort_recursive(inner)),
                other => other.clone(),
            };
            (k.clone(), v)
        })
        .collect();
    // ksort(): integer keys before string keys compare numerically / as
    // strings; the recipe files only have one kind per array.
    items.sort_by(|(a, _), (b, _)| match (a, b) {
        (ArrayKey::Int(x), ArrayKey::Int(y)) => x.cmp(y),
        _ => a.to_php_string().cmp(&b.to_php_string()),
    });
    items.into_iter().collect()
}

/// PHP `empty()`.
pub(crate) fn php_empty(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::Bool(b)) => !b,
        Some(Value::Int(i)) => *i == 0,
        Some(Value::Float(f)) => *f == 0.0,
        Some(Value::String(s)) => s.is_empty() || s.as_slice() == b"0",
        Some(Value::Array(a)) => a.is_empty(),
        Some(_) => false,
    }
}

/// `array_is_list()`.
pub(crate) fn is_list(a: &PhpArray) -> bool {
    a.iter()
        .enumerate()
        .all(|(i, (k, _))| *k == ArrayKey::Int(i64::try_from(i).unwrap_or(-1)))
}

/// The strings of a list value.
pub(crate) fn strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|(_, v)| v.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

/// `Dependency::createFromString($value)->getName()`.
pub(crate) fn dependency_name(d: &str) -> String {
    let d = d.split_once(':').map_or(d, |(_, n)| n);
    d.split(['(', ' '])
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// `ExtensionDiscovery::PHP_FUNCTION_PATTERN`.
fn is_function_name(s: &str) -> bool {
    let mut bytes = s.bytes();
    let ok_first = |b: u8| b.is_ascii_alphabetic() || b == b'_' || b >= 0x7f;
    match bytes.next() {
        Some(b) if ok_first(b) => bytes.all(|b| ok_first(b) || b.is_ascii_digit()),
        _ => false,
    }
}

/// A config name of `import`/`strict`: a non-blank string with a dot after
/// the first character (`/^.+\./`).
fn config_name_ok(v: &Value) -> bool {
    v.as_str()
        .is_some_and(|s| s.char_indices().skip(1).any(|(_, c)| c == '.'))
}

/// `Type('string')` of a list element: the string, or a violation.
fn string_check(v: &mut Violations, path: &str, value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(String::from_utf8_lossy(s).into_owned()),
        Value::Null => {
            v.push((path.into(), "This value should not be blank.".into()));
            None
        }
        _ => {
            v.push((path.into(), "This value should be of type string.".into()));
            None
        }
    }
}

/// The checks of `name`, `description` and `type`: `Type('string')` (when
/// `typed`), `NotBlank`, and the control character regex (`multiline`:
/// tab, line feed and carriage return are allowed).
fn label_checks(
    v: &mut Violations,
    path: &str,
    value: &Value,
    typed: bool,
    message: &str,
    multiline: bool,
) {
    if typed && !matches!(value, Value::String(_) | Value::Null) {
        v.push((path.into(), "This value should be of type string.".into()));
    }
    if php_empty(Some(value)) && !matches!(value, Value::String(s) if s.as_slice() == b"0") {
        v.push((path.into(), "This value should not be blank.".into()));
    }
    if let Value::String(s) = value {
        let text = String::from_utf8_lossy(s);
        let bad = text.chars().any(|c| {
            is_control_or_unassigned(c) && !(multiline && matches!(c, '\t' | '\n' | '\r'))
        });
        if bad {
            v.push((path.into(), message.into()));
        }
    }
}

/// Unicode category `C` (`\p{C}`: control, format, surrogate, private use,
/// unassigned) for the characters a recipe file has: the C0/C1 controls and
/// the common format characters.
fn is_control_or_unassigned(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{ad}'
                | '\u{600}'..='\u{605}'
                | '\u{61c}'
                | '\u{6dd}'
                | '\u{70f}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{206f}'
                | '\u{feff}'
                | '\u{fff9}'..='\u{fffb}'
                | '\u{e000}'..='\u{f8ff}'
        )
}

/// The recipe name of a folder (`basename($path)`).
#[must_use]
pub fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_follow_php() {
        assert_eq!(dependency_name("drupal:text (>=8)"), "text");
        assert!(is_function_name("bad_name"));
        assert!(!is_function_name("bad-name"));
        assert!(config_name_ok(&Value::str("node.settings")));
        assert!(!config_name_ok(&Value::str("notaname")));
        assert!(!config_name_ok(&Value::str(".x")));
        let mut v = Vec::new();
        label_checks(
            &mut v,
            "[description]",
            &Value::str("Two\x07lines"),
            false,
            "m",
            true,
        );
        assert_eq!(v.len(), 1);
        let mut v = Vec::new();
        label_checks(
            &mut v,
            "[description]",
            &Value::str("Two\nlines"),
            false,
            "m",
            true,
        );
        assert!(v.is_empty());
    }
}
