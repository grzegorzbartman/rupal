//! Config validation (`TypedConfigInterface::validate()`).
//!
//! The walk is `RecursiveContextualValidator::validateNode()`: the constraints
//! of a node, then its children (pre-order), unless the node is empty.
//! Messages are formatted like Drupal's `DrupalTranslator` +
//! `FormattableMarkup` (`{{ x }}` parameters become `%x`, `%x` is wrapped in
//! `<em class="placeholder">`, `@x` is escaped).
//!
//! Constraints that need runtime data (plugin managers, the config storage,
//! the extension lists, bundle info, choice callbacks) ask a
//! [`ValidationServices`] implementation.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;
use rupal_component::html::escape;
use rupal_component::nested_array::php_truthy;
use rupal_php_compat::{PhpArray, Value};

use super::registry::{SchemaRegistry, type_string};
use super::resolve::{
    ResolveContext, php_float_string, php_string, php_strtr, resolve_dynamic_type_name,
    resolve_expression,
};
use super::typed::{ElementClass, Node, NodeId, TypedConfig};
use super::{SchemaError, key_str};

/// One violation: the property path (relative to the config object) and the
/// message (HTML, as PHP renders the `TranslatableMarkup`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// `ConstraintViolation::getPropertyPath()`.
    pub property_path: String,
    /// `(string) ConstraintViolation::getMessage()`.
    pub message: String,
}

/// The result of a validation.
#[derive(Debug, Clone, Default)]
pub struct ValidationReport {
    /// The violations, in PHP order.
    pub violations: Vec<Violation>,
    /// Constraints that Rupal does not implement yet (they were skipped).
    pub unsupported: BTreeSet<String>,
}

/// Runtime data that some constraints need. The caller implements it (the
/// kernel with real services, tests with a fake built from PHP data).
pub trait ValidationServices {
    /// Whether the plugin manager service `manager` exists.
    fn has_plugin_manager(&self, manager: &str) -> bool;
    /// Whether `manager` has a plugin definition `plugin_id`.
    fn plugin_exists(&self, manager: &str, plugin_id: &str) -> bool;
    /// `FallbackPluginManagerInterface::getFallbackPluginId()`, or `None`
    /// when the manager has no fallback.
    fn fallback_plugin_id(&self, manager: &str, plugin_id: &str) -> Option<String>;
    /// Whether the class of plugin `plugin_id` implements `interface`.
    fn plugin_implements(&self, manager: &str, plugin_id: &str, interface: &str) -> bool;
    /// `ConfigFactoryInterface::listAll($prefix)`.
    fn config_names(&self, prefix: &str) -> Vec<String>;
    /// `ModuleHandlerInterface::moduleExists()`.
    fn module_exists(&self, name: &str) -> bool;
    /// `ThemeHandlerInterface::themeExists()`.
    fn theme_exists(&self, name: &str) -> bool;
    /// `ExtensionList::exists()` for `module`, `theme` or `profile`.
    fn extension_available(&self, extension_type: &str, name: &str) -> bool;
    /// The install profile.
    fn install_profile(&self) -> Option<String>;
    /// The bundles of an entity type (`EntityTypeBundleInfo::getBundleInfo()`).
    fn bundles(&self, entity_type_id: &str) -> Vec<String>;
    /// The result of a `Choice` constraint `callback`, or `None` if unknown.
    fn choices(&self, callback: &str) -> Option<Vec<Value>>;
    /// `ConfigManager::getEntityTypeIdByName()`.
    fn config_entity_type_id_by_name(&self, name: &str) -> Option<String>;
    /// The region machine names of an installed theme
    /// (`Extension::listAllRegions()`), or `None` for an unknown theme.
    fn theme_regions(&self, theme: &str) -> Option<Vec<String>>;
    /// A `Callback` constraint that Rupal does not implement itself: the
    /// violation messages (already formatted), or `None` if unknown.
    fn callback(&self, _callback: &str, _value: &Value) -> Option<Vec<String>> {
        None
    }
    /// `NoFieldItemsExistWithHigherCardinality`: `MAX(delta) + 1` of a field
    /// (0 without items); `Some(None)` when the field storage config does not
    /// exist or has custom storage; `None` when unknown (not checked).
    fn field_item_count(&self, _entity_type: &str, _field_name: &str) -> Option<Option<i64>> {
        None
    }
    /// `MenuLinkTreeInterface::maxDepth()`, or `None` for the default (9).
    fn menu_max_depth(&self) -> Option<i64> {
        None
    }
    /// `is_file($path)` relative to the Drupal root, or `None` if unknown.
    fn file_exists(&self, _path: &str) -> Option<bool> {
        None
    }
    /// A `ClassResolver` constraint: the result of
    /// `$service->$method($value) === TRUE`, or `None` if unknown.
    fn class_resolver_call(
        &self,
        _class_or_service: &str,
        _method: &str,
        _value: &Value,
    ) -> Option<bool> {
        None
    }
    /// The data of config object `name` (`ConfigEntity::load()`):
    /// `Some(None)` when it does not exist, `None` when unknown (the
    /// constraint that needs it is not checked).
    fn config_data(&self, _name: &str) -> Option<Option<PhpArray>> {
        None
    }
    /// The enabled modules in module list order (`core.extension`), or
    /// `None` when unknown.
    fn module_list(&self) -> Option<Vec<String>> {
        None
    }
}

/// A validation constraint of a module crate (a `#[Constraint]` plugin that
/// this validator does not know itself), registered with
/// `inventory::submit!`: ckeditor5's `CKEditor5*` constraints. A constraint
/// without a registration is reported as unsupported.
#[derive(Debug)]
pub struct ModuleConstraint {
    /// The constraint ID (`#[Constraint(id: ...)]`).
    pub name: &'static str,
    /// `ConstraintValidator::validate()`.
    pub validate: fn(&mut ConstraintContext<'_>) -> Result<(), ValidationException>,
}

inventory::collect!(ModuleConstraint);

/// The `callback` of a `Choice` constraint that a module crate implements
/// (when [`ValidationServices::choices`] does not know it): ckeditor5's
/// `Heading::validChoices`.
#[derive(Debug)]
pub struct ModuleChoices {
    /// The callback as the schema names it (a leading `\` is ignored).
    pub callback: &'static str,
    /// The choices.
    pub choices: fn() -> Vec<Value>,
}

inventory::collect!(ModuleChoices);

/// What a [`ModuleConstraint`] sees: the validated value, the constraint's
/// options, the root of the typed config and the services; it adds
/// violations (`ExecutionContext::buildViolation()`).
pub struct ConstraintContext<'a> {
    /// The value of the validated element (`TypedData::getValue()`).
    pub value: &'a Value,
    /// The constraint's options (`$constraint->...` properties).
    pub options: &'a PhpArray,
    /// The runtime services.
    pub services: &'a dyn ValidationServices,
    tree: &'a TypedConfig,
    path: &'a str,
    violations: &'a mut Vec<Violation>,
    unsupported: bool,
}

impl std::fmt::Debug for ConstraintContext<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConstraintContext")
            .field("value", self.value)
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl ConstraintContext<'_> {
    /// `getRoot()->getDataDefinition()->getDataType()`: the type of the
    /// validated config object (`editor.editor.*`, or the type name of data
    /// created with `createFromNameAndData()` of a type).
    #[must_use]
    pub fn root_type(&self) -> &str {
        self.tree.node(self.tree.root()).data_type()
    }

    /// `getRoot()->getValue()`.
    #[must_use]
    pub fn root_value(&self) -> &Value {
        &self.tree.node(self.tree.root()).value
    }

    /// The property path of the validated element (`''` at the root).
    #[must_use]
    pub fn path(&self) -> &str {
        self.path
    }

    /// `count($this->context->getViolations())`: the violations so far.
    #[must_use]
    pub fn violation_count(&self) -> usize {
        self.violations.len()
    }

    /// `buildViolation($template)->setParameter(...)->addViolation()`: the
    /// message is formatted like `DrupalTranslator` (`%x` emphasized, `@x`
    /// escaped).
    pub fn add(&mut self, template: &str, params: &[(&str, String)]) {
        let path = self.path.to_string();
        self.add_at_path(path, template, params);
    }

    /// `buildViolation(...)->atPath($sub_path)->addViolation()`
    /// (`PropertyPath::append()`).
    pub fn add_at(&mut self, sub_path: &str, template: &str, params: &[(&str, String)]) {
        let path = if self.path.is_empty() {
            sub_path.to_string()
        } else if sub_path.is_empty() {
            self.path.to_string()
        } else {
            format!("{}.{sub_path}", self.path)
        };
        self.add_at_path(path, template, params);
    }

    fn add_at_path(&mut self, property_path: String, template: &str, params: &[(&str, String)]) {
        self.violations.push(Violation {
            property_path,
            message: translate(template, params, None),
        });
    }

    /// The constraint cannot be checked here (a service lacks the data):
    /// it is reported as unsupported, like a constraint without a Rupal
    /// implementation.
    pub fn unsupported(&mut self) {
        self.unsupported = true;
    }
}

/// `Bytes::validate()`.
fn bytes_valid(s: &str) -> bool {
    const SUFFIXES: [&str; 37] = [
        "",
        "b",
        "byte",
        "bytes",
        "k",
        "kb",
        "kilobyte",
        "kilobytes",
        "m",
        "mb",
        "megabyte",
        "megabytes",
        "g",
        "gb",
        "gigabyte",
        "gigabytes",
        "t",
        "tb",
        "terabyte",
        "terabytes",
        "p",
        "pb",
        "petabyte",
        "petabytes",
        "e",
        "eb",
        "exabyte",
        "exabytes",
        "z",
        "zb",
        "zettabyte",
        "zettabytes",
        "y",
        "yb",
        "yottabyte",
        "yottabytes",
        "",
    ];
    if !s.starts_with(|c: char| c.is_ascii_digit()) {
        return false;
    }
    let rest = s.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    let rest = rest.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b']);
    SUFFIXES.contains(&rest.to_lowercase().as_str())
}

/// An error that PHP throws during validation (an exception, not a
/// violation): wrong value types for some constraints, invalid schema.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ValidationException(pub String);

impl From<SchemaError> for ValidationException {
    fn from(e: SchemaError) -> Self {
        Self(e.to_string())
    }
}

/// The ordered constraint names of a node (`DataDefinition::getConstraints()`).
pub(crate) fn constraint_names(
    registry: &SchemaRegistry,
    node: &Node,
) -> Result<Vec<String>, SchemaError> {
    Ok(constraints(registry, node)?
        .iter()
        .map(|(k, _)| key_str(k))
        .collect())
}

/// `DataDefinition::getConstraints()` with
/// `TypedDataManager::getDefaultConstraints()`.
pub(crate) fn constraints(registry: &SchemaRegistry, node: &Node) -> Result<PhpArray, SchemaError> {
    let mut list = node
        .definition
        .get("constraints")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let owned;
    let type_definition = match registry.definition_ref(node.data_type()) {
        Some(d) => d,
        None => {
            owned = registry.get_definition(node.data_type())?;
            &owned
        }
    };
    let mut defaults = PhpArray::new();
    let class = type_definition
        .get("class")
        .and_then(Value::as_str)
        .map(ElementClass::from_class);
    if class.is_some_and(|c| c.is_primitive()) {
        defaults.insert("PrimitiveType", Value::Array(PhpArray::new()));
    }
    if let Some(Value::Array(type_constraints)) = type_definition.get("constraints") {
        for (k, v) in type_constraints.iter() {
            if !defaults.contains_key(k.clone()) {
                defaults.insert(k.clone(), v.clone());
            }
        }
    }
    let required = node.is_required();
    if required {
        defaults.insert("NotNull", Value::Array(PhpArray::new()));
    }
    for (k, v) in defaults.iter() {
        if !list.contains_key(k.clone()) {
            list.insert(k.clone(), v.clone());
        }
    }
    if required && let Some(not_blank) = list.get_mut("NotBlank") {
        if !matches!(not_blank, Value::Array(_)) {
            *not_blank = Value::Array(PhpArray::new());
        }
        if let Value::Array(a) = not_blank {
            a.insert("allowNull", Value::Bool(true));
        }
    }
    Ok(list)
}

/// Validates a typed config object.
pub fn validate(
    registry: &SchemaRegistry,
    tree: &TypedConfig,
    services: &dyn ValidationServices,
) -> Result<ValidationReport, ValidationException> {
    let mut v = Validator {
        registry,
        tree,
        services,
        report: ValidationReport::default(),
        dynamic_cache: std::cell::RefCell::default(),
    };
    v.validate_node(tree.root())?;
    Ok(v.report)
}

struct Validator<'a> {
    registry: &'a SchemaRegistry,
    tree: &'a TypedConfig,
    services: &'a dyn ValidationServices,
    report: ValidationReport,
    /// `getDynamicallyValidKeys()` only depends on the unresolved type.
    dynamic_cache: std::cell::RefCell<std::collections::HashMap<String, DynamicKeys>>,
}

/// Possible type => valid keys.
type DynamicKeys = Vec<(String, Vec<String>)>;

/// The context of one constraint check: the node and its property path.
#[derive(Clone, Copy)]
struct Ctx<'a> {
    node: NodeId,
    path: &'a str,
}

impl Validator<'_> {
    fn validate_node(&mut self, id: NodeId) -> Result<(), ValidationException> {
        let node = self.tree.node(id);
        let path = self.tree.relative_path(id);
        let list = constraints(self.registry, node)?;
        for (name, options) in list.iter() {
            let name = key_str(name);
            let options = options.as_array().cloned().unwrap_or_default();
            self.check(
                Ctx {
                    node: id,
                    path: &path,
                },
                &name,
                &options,
                &node.value,
            )?;
        }
        if node.class.is_array_element() && php_truthy(&node.value) {
            for child in node.children.clone() {
                self.validate_node(child)?;
            }
        }
        Ok(())
    }

    fn add(
        &mut self,
        ctx: Ctx<'_>,
        template: &str,
        params: &[(&str, String)],
        plural: Option<i64>,
    ) {
        self.add_at(ctx.path.to_string(), template, params, plural);
    }

    fn add_at(
        &mut self,
        path: String,
        template: &str,
        params: &[(&str, String)],
        plural: Option<i64>,
    ) {
        let message = translate(template, params, plural);
        self.report.violations.push(Violation {
            property_path: path,
            message,
        });
    }

    #[allow(clippy::too_many_lines)]
    fn check(
        &mut self,
        ctx: Ctx<'_>,
        name: &str,
        options: &PhpArray,
        value: &Value,
    ) -> Result<(), ValidationException> {
        let node = self.tree.node(ctx.node);
        let opt_str = |k: &str| options.get(k).and_then(Value::as_str).map(str::to_string);
        match name {
            "FullyValidatable" => {}
            "PrimitiveType" => {
                if matches!(value, Value::Null) {
                    return Ok(());
                }
                if !primitive_valid(&node.class, value)? {
                    self.add(
                        ctx,
                        "This value should be of the correct primitive type.",
                        &[],
                        None,
                    );
                }
            }
            "NotNull" => {
                if matches!(value, Value::Null) {
                    let msg = opt_str("message")
                        .unwrap_or_else(|| "This value should not be null.".into());
                    self.add(ctx, &msg, &[("{{ value }}", format_value(value))], None);
                }
            }
            "NotBlank" => {
                let allow_null = options.get("allowNull").is_some_and(php_truthy);
                if allow_null && matches!(value, Value::Null) {
                    return Ok(());
                }
                let blank = match value {
                    Value::Bool(false) => true,
                    Value::String(s) => s.is_empty(),
                    v => !php_truthy(v) && !matches!(v, Value::String(_)),
                };
                // `!$value && '0' != $value`: 0 == '0' and 0.0 == '0'.
                let is_zero =
                    matches!(value, Value::Int(0)) || matches!(value, Value::Float(f) if *f == 0.0);
                if blank && !is_zero {
                    let msg = opt_str("message")
                        .unwrap_or_else(|| "This value should not be blank.".into());
                    self.add(ctx, &msg, &[("{{ value }}", format_value(value))], None);
                }
            }
            "Choice" => self.check_choice(ctx, options, value)?,
            "Range" => self.check_range(ctx, options, value)?,
            "Length" => self.check_length(ctx, options, value)?,
            "Regex" | "ExtensionName" => {
                let (pattern, default_message) = if name == "ExtensionName" {
                    (
                        "/^[a-zA-Z_\\x7f-\\xff][a-zA-Z0-9_\\x7f-\\xff]*$/".to_string(),
                        "This value is not a valid extension name.",
                    )
                } else {
                    (
                        opt_str("pattern").unwrap_or_default(),
                        "This value is not valid.",
                    )
                };
                if matches!(value, Value::Null) || matches!(value, Value::String(s) if s.is_empty())
                {
                    return Ok(());
                }
                let Some(text) = scalar_string(value) else {
                    return Err(unexpected_value(value, "string"));
                };
                let matched = php_preg_match(&pattern, &text).ok_or_else(|| {
                    ValidationException(format!("unsupported regular expression {pattern}"))
                })?;
                let expected = options.get("match").is_none_or(php_truthy);
                if matched != expected {
                    let msg = opt_str("message").unwrap_or_else(|| default_message.into());
                    self.add(
                        ctx,
                        &msg,
                        &[
                            ("{{ value }}", format_value(&Value::str(&text))),
                            ("{{ pattern }}", pattern),
                        ],
                        None,
                    );
                }
            }
            "Uuid" => {
                if matches!(value, Value::Null) || matches!(value, Value::String(s) if s.is_empty())
                {
                    return Ok(());
                }
                let Some(text) = scalar_string(value) else {
                    return Err(unexpected_value(value, "string"));
                };
                if !uuid_strict_valid(&text) {
                    let msg =
                        opt_str("message").unwrap_or_else(|| "This is not a valid UUID.".into());
                    self.add(
                        ctx,
                        &msg,
                        &[("{{ value }}", format_value(&Value::str(&text)))],
                        None,
                    );
                }
            }
            "Email" => {
                if matches!(value, Value::Null) || matches!(value, Value::String(s) if s.is_empty())
                {
                    return Ok(());
                }
                let Some(text) = scalar_string(value) else {
                    return Err(unexpected_value(value, "string"));
                };
                if !email_valid(&text) {
                    let msg = opt_str("message")
                        .unwrap_or_else(|| "This value is not a valid email address.".into());
                    self.add(
                        ctx,
                        &msg,
                        &[("{{ value }}", format_value(&Value::str(&text)))],
                        None,
                    );
                }
            }
            "PositiveOrZero" => {
                if matches!(value, Value::Null) {
                    return Ok(());
                }
                if !php_ge_zero(value) {
                    let msg = opt_str("message")
                        .unwrap_or_else(|| "This value should be either positive or zero.".into());
                    self.add(
                        ctx,
                        &msg,
                        &[
                            ("{{ value }}", format_value(value)),
                            ("{{ compared_value }}", "0".into()),
                            ("{{ compared_value_type }}", "int".into()),
                        ],
                        None,
                    );
                }
            }
            "IdenticalTo" => {
                let expected = options.get("value").cloned().unwrap_or(Value::Null);
                if !matches!(value, Value::Null) && value != &expected {
                    let msg = opt_str("message").unwrap_or_else(|| "This value should be identical to {{ compared_value_type }} {{ compared_value }}.".into());
                    self.add(
                        ctx,
                        &msg,
                        &[
                            ("{{ value }}", format_value(value)),
                            ("{{ compared_value }}", format_value(&expected)),
                            ("{{ compared_value_type }}", debug_type(&expected)),
                        ],
                        None,
                    );
                }
            }
            "ValidKeys" => self.check_valid_keys(ctx, options, value)?,
            "ValidSequenceKeys" => self.check_valid_sequence_keys(ctx, options, value)?,
            "PluginExists" => self.check_plugin_exists(ctx, options, value)?,
            "ConfigExists" => {
                if matches!(value, Value::Null) {
                    return Ok(());
                }
                let prefix = opt_str("prefix").unwrap_or_default();
                let prefix = resolve_dynamic_type_name(
                    &prefix,
                    &ResolveContext::for_node(self.tree, ctx.node),
                )?;
                let full = format!("{prefix}{}", php_string(value).unwrap_or_default());
                if !self.services.config_names(&prefix).contains(&full) {
                    let msg = opt_str("message")
                        .unwrap_or_else(|| "The '@name' config does not exist.".into());
                    self.add(ctx, &msg, &[("@name", full)], None);
                }
            }
            "ExtensionExists" => {
                let ty = opt_str("type").unwrap_or_default();
                if matches!(value, Value::Null) {
                    return Ok(());
                }
                let name = php_string(value).unwrap_or_default();
                match ty.as_str() {
                    "module" => {
                        if matches!(value, Value::String(s) if s == b"core") {
                            return Ok(());
                        }
                        if !self.services.module_exists(&name) {
                            let msg = opt_str("moduleMessage")
                                .unwrap_or_else(|| "Module '@name' is not installed.".into());
                            self.add(ctx, &msg, &[("@name", name)], None);
                        }
                    }
                    "theme" => {
                        if !self.services.theme_exists(&name) {
                            let msg = opt_str("themeMessage")
                                .unwrap_or_else(|| "Theme '@name' is not installed.".into());
                            self.add(ctx, &msg, &[("@name", name)], None);
                        }
                    }
                    other => {
                        return Err(ValidationException(format!(
                            "Unknown extension type: '{other}'"
                        )));
                    }
                }
            }
            "ExtensionAvailable" => self.check_extension_available(ctx, options, value)?,
            "EntityBundleExists" => {
                let Value::String(_) = value else {
                    return Err(unexpected_value(value, "string"));
                };
                let bundle = php_string(value).unwrap_or_default();
                let entity_type_option = opt_str("entityTypeId").unwrap_or_default();
                let entity_type_id = resolve_dynamic_type_name(
                    &format!("[{entity_type_option}]"),
                    &ResolveContext::for_node(self.tree, ctx.node),
                )?;
                if !self.services.bundles(&entity_type_id).contains(&bundle) {
                    let msg = opt_str("message").unwrap_or_else(|| "The '@bundle' bundle does not exist on the '@entity_type_id' entity type.".into());
                    self.add(
                        ctx,
                        &msg,
                        &[("@bundle", bundle), ("@entity_type_id", entity_type_id)],
                        None,
                    );
                }
            }
            "LangcodeRequiredIfTranslatableValues" => {
                let config_name = self
                    .tree
                    .node(self.tree.root())
                    .name
                    .clone()
                    .unwrap_or_default();
                let translatable = self.has_translatable_elements(ctx.node);
                let is_entity = self
                    .services
                    .config_entity_type_id_by_name(&config_name)
                    .is_some();
                let has_langcode = value.as_array().is_some_and(|a| a.contains_key("langcode"));
                if (translatable || is_entity) && !has_langcode {
                    let msg = if is_entity {
                        opt_str("entityMessage").unwrap_or_else(|| "The @name config object must specify a language code, because it is a configuration entity.".into())
                    } else {
                        opt_str("missingMessage").unwrap_or_else(|| "The @name config object must specify a language code, because it contains translatable values.".into())
                    };
                    self.add(ctx, &msg, &[("@name", config_name)], None);
                }
            }
            "Callback" => {
                let callback = callback_name(options.get("callback"));
                if callback == "Drupal\\Component\\Utility\\Bytes::validateConstraint" {
                    if matches!(value, Value::Array(_)) {
                        return Err(ValidationException(
                            "TypeError: Bytes::validateConstraint(): Argument #1 ($value) must be of type string|int|float|null, array given".into(),
                        ));
                    }
                    if !matches!(value, Value::Null)
                        && !bytes_valid(&php_string(value).unwrap_or_default())
                    {
                        self.add(
                            ctx,
                            "This value must be a number of bytes, optionally with a unit such as \"MB\" or \"megabytes\". %value does not represent a number of bytes.",
                            &[("%value", php_string(value).unwrap_or_default())],
                            None,
                        );
                    }
                    return Ok(());
                }
                if callback == "Drupal\\block\\Entity\\Block::validateRegion" {
                    if matches!(value, Value::Array(_)) {
                        return Err(ValidationException(format!(
                            "TypeError: Drupal\\block\\Entity\\Block::validateRegion(): Argument #1 ($region) must be of type ?string, {} given",
                            debug_type(value)
                        )));
                    }
                    let theme = self
                        .tree
                        .get("theme")
                        .map(|t| self.tree.node(t).value.clone())
                        .ok_or_else(|| {
                            ValidationException(
                                "The configuration property theme doesn't exist.".into(),
                            )
                        })?;
                    if php_truthy(&theme) {
                        let theme = php_string(&theme).unwrap_or_default();
                        let region = php_string(value).unwrap_or_default();
                        let ok = self
                            .services
                            .theme_regions(&theme)
                            .is_some_and(|r| r.contains(&region));
                        if !ok {
                            self.add(
                                ctx,
                                "This is not a valid region of the %theme theme.",
                                &[("%theme", theme)],
                                None,
                            );
                        }
                    } else {
                        self.add(
                            ctx,
                            "This block does not say which theme it appears in.",
                            &[],
                            None,
                        );
                    }
                    return Ok(());
                }
                match self.services.callback(&callback, value) {
                    Some(messages) => {
                        for m in messages {
                            self.report.violations.push(Violation {
                                property_path: ctx.path.to_string(),
                                message: m,
                            });
                        }
                    }
                    None => {
                        self.report
                            .unsupported
                            .insert(format!("Callback:{callback}"));
                    }
                }
            }
            "Sequentially" => {
                let before = self.report.violations.len();
                for (inner_name, inner_options) in nested_constraints(options) {
                    self.check(ctx, &inner_name, &inner_options, value)?;
                    if self.report.violations.len() > before {
                        break;
                    }
                }
            }
            "AtLeastOneOf" => {
                let mut messages = vec![opt_str("message").unwrap_or_else(|| {
                    "This value should satisfy at least one of the following constraints:".into()
                })];
                let include = options
                    .get("includeInternalMessages")
                    .is_none_or(php_truthy);
                let saved = std::mem::take(&mut self.report.violations);
                let mut satisfied = false;
                for (i, (inner_name, inner_options)) in
                    nested_constraints(options).into_iter().enumerate()
                {
                    self.check(ctx, &inner_name, &inner_options, value)?;
                    let inner = std::mem::take(&mut self.report.violations);
                    if inner.is_empty() {
                        satisfied = true;
                        break;
                    }
                    if include {
                        let last = inner.last().map(|v| v.message.clone()).unwrap_or_default();
                        messages.push(format!(" [{}] {last}", i + 1));
                    }
                }
                self.report.violations = saved;
                if !satisfied {
                    self.report.violations.push(Violation {
                        property_path: ctx.path.to_string(),
                        message: messages.concat(),
                    });
                }
            }
            "NoFieldItemsExistWithHigherCardinality" => {
                let cardinality = php_int_cast(value);
                if cardinality == -1 {
                    return Ok(());
                }
                let node_ctx = ResolveContext::for_node(self.tree, ctx.node);
                let entity_type =
                    resolve_expression(&opt_str("entityType").unwrap_or_default(), &node_ctx)?;
                let field_name =
                    resolve_expression(&opt_str("fieldName").unwrap_or_default(), &node_ctx)?;
                match self.services.field_item_count(&entity_type, &field_name) {
                    None => {
                        self.report.unsupported.insert(name.to_string());
                    }
                    Some(Some(max_delta)) if max_delta > cardinality => {
                        let msg = opt_str("message").unwrap_or_else(|| {
                            "The field '@field_name' of entity type '@entity_type' has more entries (@max_delta) than the cardinality (@cardinality) allows.".into()
                        });
                        self.add(
                            ctx,
                            &msg,
                            &[
                                ("@entity_type", entity_type),
                                ("@field_name", field_name),
                                ("@max_delta", max_delta.to_string()),
                                ("@cardinality", cardinality.to_string()),
                            ],
                            None,
                        );
                    }
                    Some(_) => {}
                }
            }
            "Image" => {
                if matches!(value, Value::Null) || matches!(value, Value::String(s) if s.is_empty())
                {
                    return Ok(());
                }
                let Some(path) = scalar_string(value) else {
                    return Err(unexpected_value(value, "string"));
                };
                match self.services.file_exists(&path) {
                    Some(false) => {
                        let msg = opt_str("notFoundMessage")
                            .unwrap_or_else(|| "The file could not be found.".into());
                        self.add(
                            ctx,
                            &msg,
                            &[("{{ file }}", format_value(&Value::str(&path)))],
                            None,
                        );
                    }
                    // The image checks (MIME type, size) are not ported.
                    Some(true) | None => {
                        self.report.unsupported.insert(name.to_string());
                    }
                }
            }
            "Serialized" => match value {
                Value::Null => {}
                Value::String(s) => {
                    if s != b"b:0;"
                        && rupal_php_compat::unserialize_with(
                            s,
                            &rupal_php_compat::UnserializeOptions::default(),
                        )
                        .is_err()
                    {
                        let msg = opt_str("message")
                            .unwrap_or_else(|| "This value should be a serialized object.".into());
                        self.add(ctx, &msg, &[], None);
                    }
                }
                other => {
                    let msg = opt_str("wrongTypeMessage").unwrap_or_else(|| {
                        "This value should be a string, \"{type}\" given.".into()
                    });
                    self.add(ctx, &msg, &[("{type}", php_gettype(other))], None);
                }
            },
            "IgnoreActiveTrail" => {
                let Value::Array(a) = value else {
                    return Err(unexpected_value(value, "array"));
                };
                let truthy = |k: &str| a.get(k).is_some_and(php_truthy);
                let level_above_one = a
                    .get("level")
                    .filter(|v| !matches!(v, Value::Null))
                    .and_then(php_numeric)
                    .is_some_and(|l| l > 1.0);
                let depth_not_one = a.get("depth").and_then(php_numeric) != Some(1.0);
                if truthy("ignore_active_trail")
                    && (level_above_one || (!truthy("expand_all_items") && depth_not_one))
                {
                    self.add(
                        ctx,
                        "The \"ignore_active_trail\" setting on a system menu block cannot be enabled if \"level\" is greater than 1 or \"expand_all_items\" is not enabled and \"depth\" is greater than 1.",
                        &[],
                        None,
                    );
                }
            }
            "CssSelector" => {
                let Value::String(s) = value else {
                    return Err(unexpected_value(value, "string"));
                };
                // DesignTokenInterface::DOT_CONVERSION_CHARACTER is ':', it
                // does not change the check for `{`, `}` and `;`.
                if s.iter().any(|b| matches!(b, b'{' | b'}' | b';')) {
                    let msg = opt_str("message")
                        .unwrap_or_else(|| "The CSS selector @scope is invalid.".into());
                    self.add(
                        ctx,
                        &msg,
                        &[("@scope", php_string(value).unwrap_or_default())],
                        None,
                    );
                }
            }
            "CountryCode" | "UserCancelMethod" => {
                let choices = self.services.choices(name).unwrap_or_else(|| {
                    let list: &[&str] = if name == "CountryCode" {
                        &COUNTRY_CODES
                    } else {
                        &USER_CANCEL_METHODS
                    };
                    list.iter().map(|c| Value::str(c)).collect()
                });
                let mut list = PhpArray::new();
                for c in choices {
                    list.push(c);
                }
                let mut choice_options = options.clone();
                choice_options.insert("choices", Value::Array(list));
                self.check_choice(ctx, &choice_options, value)?;
            }
            "MenuLinkDepth" => {
                // MenuTreeStorage::MAX_DEPTH unless the services know better.
                let max_depth = self.services.menu_max_depth().unwrap_or(9);
                let base = match options.get("baseLevel") {
                    Some(Value::String(s)) => resolve_dynamic_type_name(
                        &String::from_utf8_lossy(s),
                        &ResolveContext::for_node(self.tree, ctx.node),
                    )?,
                    Some(v) => php_string(v).unwrap_or_default(),
                    None => "0".into(),
                };
                let Some(base) = php_numeric(&Value::str(&base)) else {
                    return Err(ValidationException(
                        "The `base` option must be a number, or an expression that resolves to one."
                            .into(),
                    ));
                };
                #[allow(clippy::cast_possible_truncation)]
                let base = (base.max(0.0) as i64).min(max_depth);
                let mut max = max_depth - base;
                if max == 0 {
                    max = 1;
                }
                let mut range_options = options.clone();
                range_options.insert("max", Value::Int(max));
                self.check_range(ctx, &range_options, value)?;
            }
            "FieldStorageIndexes" => {
                let msg = |key: &str, default: &str| opt_message(options, key, default);
                let indexes = match value {
                    Value::Null => return Ok(()),
                    Value::Array(a) if a.is_empty() => return Ok(()),
                    Value::Array(a) => a,
                    _ => {
                        let m = msg(
                            "message",
                            "The field storage indexes definition is invalid.",
                        );
                        self.add(ctx, &m, &[], None);
                        return Ok(());
                    }
                };
                for (index_key, columns) in indexes.iter() {
                    let index = key_str(index_key);
                    let named =
                        matches!(index_key, rupal_php_compat::ArrayKey::Str(s) if !s.is_empty());
                    if !named {
                        let m = msg(
                            "invalidIndexNameMessage",
                            "The index key \"@index\" must be a non-empty string.",
                        );
                        self.add(ctx, &m, &[("@index", index)], None);
                        continue;
                    }
                    let Some(columns) = columns.as_array().filter(|c| is_list(c)) else {
                        let m = msg(
                            "invalidIndexMessage",
                            "The index \"@index\" must be a non-empty array of column definitions.",
                        );
                        self.add(ctx, &m, &[("@index", index)], None);
                        continue;
                    };
                    let invalid_column = "The index \"@index\" has an invalid column definition.";
                    for (_, column) in columns.iter() {
                        match column {
                            Value::String(s) if !s.is_empty() => {}
                            Value::Array(c) => {
                                if c.is_empty() || !is_list(c) || c.len() != 2 {
                                    let m = msg("invalidColumnMessage", invalid_column);
                                    self.add(ctx, &m, &[("@index", index.clone())], None);
                                    continue;
                                }
                                let name = match c.get(0) {
                                    Some(Value::String(n)) if !n.is_empty() => {
                                        String::from_utf8_lossy(n).into_owned()
                                    }
                                    _ => {
                                        let m = msg("invalidColumnMessage", invalid_column);
                                        self.add(ctx, &m, &[("@index", index.clone())], None);
                                        continue;
                                    }
                                };
                                if !matches!(c.get(1), Some(Value::Int(l)) if *l > 0) {
                                    let m = msg(
                                        "invalidColumnLengthMessage",
                                        "The index \"@index\" has an invalid length for column \"@column\".",
                                    );
                                    self.add(
                                        ctx,
                                        &m,
                                        &[("@index", index.clone()), ("@column", name)],
                                        None,
                                    );
                                }
                            }
                            _ => {
                                let m = msg("invalidColumnMessage", invalid_column);
                                self.add(ctx, &m, &[("@index", index.clone())], None);
                            }
                        }
                    }
                }
            }
            "UniqueLabelInList" => {
                let Value::Array(list) = value else {
                    return Ok(());
                };
                let label_key = opt_str("labelKey").unwrap_or_default();
                // array_count_values(array_column($list, $labelKey)): only
                // strings and integers are counted; "1" and 1 are one key.
                let mut counts: Vec<(rupal_php_compat::ArrayKey, usize)> = Vec::new();
                for (_, item) in list.iter() {
                    let label = match item.as_array().and_then(|a| a.get(label_key.as_str())) {
                        Some(Value::String(s)) => rupal_php_compat::ArrayKey::php(s),
                        Some(Value::Int(i)) => rupal_php_compat::ArrayKey::Int(*i),
                        _ => continue,
                    };
                    match counts.iter_mut().find(|(k, _)| *k == label) {
                        Some((_, n)) => *n += 1,
                        None => counts.push((label, 1)),
                    }
                }
                for (label, n) in counts {
                    if n > 1 {
                        let msg = opt_str("message")
                            .unwrap_or_else(|| "The label %label is not unique.".into());
                        self.add(ctx, &msg, &[("%label", key_str(&label))], None);
                    }
                }
            }
            "ClassResolver" => {
                let service = opt_str("classOrService").unwrap_or_default();
                let method = opt_str("method").unwrap_or_default();
                if matches!(value, Value::Array(_)) {
                    // The core method (`isValidScheme()`) uses the value as
                    // an array key: TypeError in PHP.
                    return Err(ValidationException(
                        "TypeError: Cannot access offset of type array on array".into(),
                    ));
                }
                match self.services.class_resolver_call(&service, &method, value) {
                    Some(true) => {}
                    Some(false) => {
                        let msg = opt_str("message").unwrap_or_else(|| {
                            "Calling '@method' method with value '@value' on '@classOrService' evaluated as invalid.".into()
                        });
                        let shown = php_string(value).unwrap_or_default();
                        self.add(
                            ctx,
                            &msg,
                            &[
                                ("@classOrService", service),
                                ("@method", method),
                                ("@value", shown),
                            ],
                            None,
                        );
                    }
                    None => {
                        self.report
                            .unsupported
                            .insert(format!("ClassResolver:{service}::{method}"));
                    }
                }
            }
            "RoleExists" => {
                if matches!(value, Value::Null) {
                    return Ok(());
                }
                if !matches!(value, Value::String(_)) {
                    return Err(unexpected_value(value, "string"));
                }
                let rid = php_string(value).unwrap_or_default();
                if !self
                    .services
                    .config_names("user.role.")
                    .contains(&format!("user.role.{rid}"))
                {
                    let msg = opt_str("message")
                        .unwrap_or_else(|| "The role with id '@rid' does not exist.".into());
                    self.add(ctx, &msg, &[("@rid", rid)], None);
                }
            }
            "UriHost" => {
                if matches!(value, Value::Null) || matches!(value, Value::String(s) if s.is_empty())
                {
                    return Ok(());
                }
                if !matches!(value, Value::String(_)) {
                    return Err(unexpected_value(value, "string"));
                }
                let host = php_string(value).unwrap_or_default();
                let ipv6 = host
                    .strip_prefix('[')
                    .and_then(|h| h.strip_suffix(']'))
                    .is_some_and(|a| a.parse::<std::net::Ipv6Addr>().is_ok());
                if !hostname_valid(&host) && !ipv6 {
                    let msg = opt_str("message").unwrap_or_else(|| {
                        "This value should conform to RFC 3986 URI host component.".into()
                    });
                    self.add(ctx, &msg, &[], None);
                }
            }
            "StringEqualsConcatenatedValues" => {
                let Value::String(_) = value else {
                    return Err(unexpected_value(value, "string"));
                };
                let text = php_string(value).unwrap_or_default();
                let separator = opt_str("separator").unwrap_or_default();
                let expressions: Vec<String> = match options.get("values") {
                    Some(Value::Array(a)) => a.iter().filter_map(|(_, v)| php_string(v)).collect(),
                    _ => Vec::new(),
                };
                let node_ctx = ResolveContext::for_node(self.tree, ctx.node);
                let mut resolved = Vec::new();
                for e in &expressions {
                    resolved.push(resolve_expression(e, &node_ctx)?);
                }
                let missing: Vec<String> = expressions
                    .iter()
                    .filter(|e| resolved.contains(e))
                    .cloned()
                    .collect();
                if !missing.is_empty() {
                    self.add(
                        ctx,
                        "This validation constraint is configured to inspect the properties %properties, but some do not exist: %missing_properties.",
                        &[("%properties", expressions.join(", ")), ("%missing_properties", missing.join(", "))],
                        None,
                    );
                    return Ok(());
                }
                if let (Some(Value::Array(reserved)), Some(substitute)) = (
                    options.get("reservedCharacters"),
                    opt_str("reservedCharactersSubstitute"),
                ) && !reserved.is_empty()
                    && !substitute.is_empty()
                {
                    let chars: Vec<String> =
                        reserved.iter().filter_map(|(_, v)| php_string(v)).collect();
                    for r in &mut resolved {
                        for c in &chars {
                            *r = r.replace(c.as_str(), &substitute);
                        }
                    }
                }
                let expected = resolved.join(&separator);
                if expected != text {
                    let format = expressions
                        .iter()
                        .map(|e| format!("<{e}>"))
                        .collect::<Vec<_>>()
                        .join(&separator);
                    let msg = opt_str("message").unwrap_or_else(|| {
                        "Expected '@expected_string', not '@value'. Format: '@expected_format'."
                            .into()
                    });
                    self.add(
                        ctx,
                        &msg,
                        &[
                            ("@value", text),
                            ("@expected_string", expected),
                            ("@expected_format", format),
                        ],
                        None,
                    );
                }
            }
            other => match inventory::iter::<ModuleConstraint>
                .into_iter()
                .find(|r| r.name == other)
            {
                Some(registration) => {
                    let mut cx = ConstraintContext {
                        value,
                        options,
                        services: self.services,
                        tree: self.tree,
                        path: ctx.path,
                        violations: &mut self.report.violations,
                        unsupported: false,
                    };
                    (registration.validate)(&mut cx)?;
                    if cx.unsupported {
                        self.report.unsupported.insert(other.to_string());
                    }
                }
                None => {
                    self.report.unsupported.insert(other.to_string());
                }
            },
        }
        Ok(())
    }

    fn check_choice(
        &mut self,
        ctx: Ctx<'_>,
        options: &PhpArray,
        value: &Value,
    ) -> Result<(), ValidationException> {
        if matches!(value, Value::Null) {
            return Ok(());
        }
        let multiple = options.get("multiple").is_some_and(php_truthy);
        if multiple && !matches!(value, Value::Array(_)) {
            return Err(unexpected_value(value, "array"));
        }
        let callback = options.get("callback").filter(|c| php_truthy(c));
        let choices: Vec<Value> = match (callback, options.get("choices")) {
            (Some(cb), _) => {
                let name = callback_name(Some(cb));
                let registered = || {
                    inventory::iter::<ModuleChoices>
                        .into_iter()
                        .find(|r| {
                            r.callback.trim_start_matches('\\') == name.trim_start_matches('\\')
                        })
                        .map(|r| (r.choices)())
                };
                let Some(c) = self.services.choices(&name).or_else(registered) else {
                    self.report.unsupported.insert(format!("Choice:{name}"));
                    return Ok(());
                };
                c
            }
            (None, Some(Value::Array(a))) => a.iter().map(|(_, v)| v.clone()).collect(),
            (None, _) => return Err(ValidationException(NO_CHOICES.into())),
        };
        let message = options
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("The value you selected is not a valid choice.")
            .to_string();
        let choices_text = choices
            .iter()
            .map(format_value)
            .collect::<Vec<_>>()
            .join(", ");
        if multiple {
            let Value::Array(values) = value else {
                return Ok(());
            };
            for (_, v) in values.iter() {
                if !choices.contains(v) {
                    let msg = options
                        .get("multipleMessage")
                        .and_then(Value::as_str)
                        .unwrap_or("One or more of the given values is invalid.")
                        .to_string();
                    self.add(
                        ctx,
                        &msg,
                        &[
                            ("{{ value }}", format_value(v)),
                            ("{{ choices }}", choices_text),
                        ],
                        None,
                    );
                    return Ok(());
                }
            }
            return Ok(());
        }
        if !choices.iter().any(|c| php_identical(c, value)) {
            self.add(
                ctx,
                &message,
                &[
                    ("{{ value }}", format_value(value)),
                    ("{{ choices }}", choices_text),
                ],
                None,
            );
        }
        Ok(())
    }

    fn check_range(
        &mut self,
        ctx: Ctx<'_>,
        options: &PhpArray,
        value: &Value,
    ) -> Result<(), ValidationException> {
        if matches!(value, Value::Null) {
            return Ok(());
        }
        let Some(number) = php_numeric(value) else {
            let msg = options
                .get("invalidMessage")
                .and_then(Value::as_str)
                .unwrap_or("This value should be a valid number.")
                .to_string();
            self.add(ctx, &msg, &[("{{ value }}", format_value(value))], None);
            return Ok(());
        };
        let min = options.get("min").filter(|v| !matches!(v, Value::Null));
        let max = options.get("max").filter(|v| !matches!(v, Value::Null));
        let below = min.and_then(php_numeric).is_some_and(|m| number < m);
        let above = max.and_then(php_numeric).is_some_and(|m| number > m);
        if let (Some(lo), Some(hi)) = (min, max) {
            if below || above {
                self.add(
                    ctx,
                    &opt_message(
                        options,
                        "notInRangeMessage",
                        "This value should be between %min and %max.",
                    ),
                    &[
                        ("{{ value }}", format_value(value)),
                        ("{{ min }}", format_value(lo)),
                        ("{{ max }}", format_value(hi)),
                    ],
                    None,
                );
            }
            return Ok(());
        }
        if let Some(hi) = max
            && above
        {
            self.add(
                ctx,
                &opt_message(
                    options,
                    "maxMessage",
                    "This value should be %limit or less.",
                ),
                &[
                    ("{{ value }}", format_value(value)),
                    ("{{ limit }}", format_value(hi)),
                ],
                None,
            );
            return Ok(());
        }
        if let Some(lo) = min
            && below
        {
            self.add(
                ctx,
                &opt_message(
                    options,
                    "minMessage",
                    "This value should be %limit or more.",
                ),
                &[
                    ("{{ value }}", format_value(value)),
                    ("{{ limit }}", format_value(lo)),
                ],
                None,
            );
        }
        Ok(())
    }

    fn check_length(
        &mut self,
        ctx: Ctx<'_>,
        options: &PhpArray,
        value: &Value,
    ) -> Result<(), ValidationException> {
        if matches!(value, Value::Null) {
            return Ok(());
        }
        let Some(text) = scalar_string(value) else {
            return Err(unexpected_value(value, "string"));
        };
        let exactly = options.get("exactly").and_then(Value::as_int);
        let min = options.get("min").and_then(Value::as_int).or(exactly);
        let max = options.get("max").and_then(Value::as_int).or(exactly);
        let length = i64::try_from(text.chars().count()).unwrap_or(i64::MAX);
        let exact_msg = "This value should have exactly %limit character.|This value should have exactly %limit characters.";
        let text_value = format_value(&Value::str(&text));
        if let Some(max) = max
            && length > max
        {
            let msg = if min == Some(max) {
                exact_msg
            } else {
                "This value is too long. It should have %limit character or less.|This value is too long. It should have %limit characters or less."
            };
            self.add(
                ctx,
                msg,
                &[
                    ("{{ value }}", text_value),
                    ("{{ limit }}", max.to_string()),
                ],
                Some(max),
            );
            return Ok(());
        }
        if let Some(min) = min
            && length < min
        {
            let msg = if max == Some(min) {
                exact_msg
            } else {
                "This value is too short. It should have %limit character or more.|This value is too short. It should have %limit characters or more."
            };
            self.add(
                ctx,
                msg,
                &[
                    ("{{ value }}", text_value),
                    ("{{ limit }}", min.to_string()),
                ],
                Some(min),
            );
        }
        Ok(())
    }

    fn check_plugin_exists(
        &mut self,
        ctx: Ctx<'_>,
        options: &PhpArray,
        value: &Value,
    ) -> Result<(), ValidationException> {
        let manager = options
            .get("manager")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if !self.services.has_plugin_manager(&manager) {
            // PHP throws ServiceNotFoundException. Rupal has no plugin
            // registry for most managers yet: skip and report.
            self.report
                .unsupported
                .insert(format!("PluginExists:{manager}"));
            return Ok(());
        }
        if matches!(value, Value::Null) {
            return Ok(());
        }
        let Some(plugin_id) = php_string(value).filter(|_| !matches!(value, Value::Array(_)))
        else {
            return Err(ValidationException(
                "TypeError: plugin ID must be a string".into(),
            ));
        };
        let mut exists = self.services.plugin_exists(&manager, &plugin_id);
        let mut checked_id = plugin_id.clone();
        if options.get("allowFallback").is_some_and(php_truthy)
            && let Some(fallback) = self.services.fallback_plugin_id(&manager, &plugin_id)
        {
            exists = self.services.plugin_exists(&manager, &fallback);
            checked_id = fallback;
        }
        if !exists {
            let msg = options
                .get("unknownPluginMessage")
                .and_then(Value::as_str)
                .unwrap_or("The '@plugin_id' plugin does not exist.")
                .to_string();
            self.add(ctx, &msg, &[("@plugin_id", plugin_id)], None);
            return Ok(());
        }
        let Some(interface) = options
            .get("interface")
            .and_then(Value::as_str)
            .filter(|i| !i.is_empty())
        else {
            return Ok(());
        };
        if !self
            .services
            .plugin_implements(&manager, &checked_id, interface)
        {
            let msg = options
                .get("invalidInterfaceMessage")
                .and_then(Value::as_str)
                .unwrap_or("The '@plugin_id' plugin must implement or extend @interface.")
                .to_string();
            self.add(
                ctx,
                &msg,
                &[
                    ("@plugin_id", plugin_id),
                    ("@interface", interface.to_string()),
                ],
                None,
            );
        }
        Ok(())
    }

    fn check_extension_available(
        &mut self,
        ctx: Ctx<'_>,
        options: &PhpArray,
        value: &Value,
    ) -> Result<(), ValidationException> {
        if matches!(value, Value::Null) {
            return Ok(());
        }
        let ty = options
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let name = php_string(value).unwrap_or_default();
        let install_profile = self.services.install_profile();
        // resolveProfile(): another profile only below core.extension.
        let mut profile = install_profile.clone();
        let node = self.tree.node(ctx.node);
        if let Some(parent) = node.parent
            && self.tree.node(parent).name.as_deref() == Some("core.extension")
        {
            let p = resolve_expression(
                "%parent.profile",
                &ResolveContext::for_node(self.tree, ctx.node),
            )?;
            if p != "%parent.profile" && Some(&p) != install_profile.as_ref() {
                profile = Some(p);
            }
        }
        if profile != install_profile {
            // ExtensionDiscovery of another profile: it must exist.
            let other = profile.clone().unwrap_or_default();
            if !self.services.extension_available("profile", &other) {
                if ty == "profile" {
                    let msg = opt_message(
                        options,
                        "profileNotExistsMessage",
                        "Profile '@name' is not available.",
                    );
                    self.add(ctx, &msg, &[("@name", name)], None);
                } else {
                    let msg = opt_message(
                        options,
                        "couldNotLoadProfileToCheckExtension",
                        "Profile '@profile' could not be loaded to check if the extension '@extension' is available.",
                    );
                    self.add(
                        ctx,
                        &msg,
                        &[("@profile", other), ("@extension", name)],
                        None,
                    );
                }
                return Ok(());
            }
            self.report
                .unsupported
                .insert("ExtensionAvailable:other-profile".into());
        }
        let is_string = matches!(value, Value::String(_));
        match ty.as_str() {
            "module" | "theme" | "profile" => {
                if ty == "module"
                    && is_string
                    && (name == "core" || Some(&name) == profile.as_ref())
                {
                    return Ok(());
                }
                if !is_string {
                    // extensionExists(string $type, string $name): strict types.
                    return Err(ValidationException(format!(
                        "TypeError: ExtensionAvailableConstraintValidator::extensionExists(): Argument #2 ($name) must be of type string, {} given",
                        debug_type(value)
                    )));
                }
                if !self.services.extension_available(&ty, &name) {
                    let (key, default) = match ty.as_str() {
                        "module" => ("moduleNotExistsMessage", "Module '@name' is not available."),
                        "theme" => ("themeNotExistsMessage", "Theme '@name' is not available."),
                        _ => (
                            "profileNotExistsMessage",
                            "Profile '@name' is not available.",
                        ),
                    };
                    let msg = opt_message(options, key, default);
                    self.add(ctx, &msg, &[("@name", name)], None);
                }
            }
            other => {
                return Err(ValidationException(format!(
                    "Unknown extension type: '{other}'"
                )));
            }
        }
        Ok(())
    }

    fn check_valid_sequence_keys(
        &mut self,
        ctx: Ctx<'_>,
        options: &PhpArray,
        value: &Value,
    ) -> Result<(), ValidationException> {
        let Value::Array(a) = value else {
            return Err(unexpected_value(value, "array"));
        };
        if a.is_empty() {
            return Ok(());
        }
        let before = self.report.violations.len();
        let inner: Vec<(String, PhpArray)> = match options.get("constraints") {
            Some(Value::Array(c)) => c
                .iter()
                .map(|(k, v)| (key_str(k), v.as_array().cloned().unwrap_or_default()))
                .collect(),
            _ => Vec::new(),
        };
        for (key, _) in a.iter() {
            let key_value = match key {
                rupal_php_compat::ArrayKey::Int(i) => Value::Int(*i),
                rupal_php_compat::ArrayKey::Str(s) => Value::String(s.clone()),
            };
            for (name, opts) in &inner {
                self.check(ctx, name, opts, &key_value)?;
            }
        }
        if self.report.violations.len() > before {
            let msg = options
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("The keys of the sequence do not match the given constraints.")
                .to_string();
            self.add(ctx, &msg, &[], None);
        }
        Ok(())
    }

    /// `ArrayElement::hasTranslatableElements()`.
    fn has_translatable_elements(&self, id: NodeId) -> bool {
        for child in &self.tree.node(id).children {
            let c = self.tree.node(*child);
            if matches!(c.definition.get("translatable"), Some(Value::Bool(true))) {
                return true;
            }
            if c.class.is_array_element() && self.has_translatable_elements(*child) {
                return true;
            }
        }
        false
    }

    #[allow(clippy::too_many_lines)]
    fn check_valid_keys(
        &mut self,
        ctx: Ctx<'_>,
        options: &PhpArray,
        value: &Value,
    ) -> Result<(), ValidationException> {
        let tree = self.tree;
        let node = tree.node(ctx.node);
        let Value::Array(array) = value else {
            if matches!(value, Value::Null) {
                return Ok(());
            }
            return Err(ValidationException(format!(
                "Expected argument of type \"array\", \"{}\" given",
                debug_type(value)
            )));
        };
        if !array.is_empty() && is_list(array) {
            self.add(
                ctx,
                "Numerically indexed arrays are not allowed.",
                &[],
                None,
            );
            return Ok(());
        }
        let resolved_type = node.data_type().to_string();
        let valid_keys = mapping_keys(node);
        let allowed = self.allowed_keys(options, &valid_keys, &resolved_type)?;
        let dynamic = self.dynamically_valid_keys(ctx.node)?;
        let all_dynamic: Vec<String> = dynamic.iter().flat_map(|(_, k)| k.clone()).collect();
        let value_keys: Vec<String> = array.iter().map(|(k, _)| key_str(k)).collect();
        for key in &value_keys {
            if !allowed.contains(key) && !all_dynamic.contains(key) {
                let path = if ctx.path.is_empty() {
                    key.clone()
                } else {
                    format!("{}.{key}", ctx.path)
                };
                let msg = options
                    .get("invalidKeyMessage")
                    .and_then(Value::as_str)
                    .unwrap_or("'@key' is not a supported key.")
                    .to_string();
                self.add_at(path, &msg, &[("@key", key.clone())], None);
            }
        }
        if !all_dynamic.is_empty() {
            let own: Vec<String> = dynamic
                .iter()
                .find(|(t, _)| *t == resolved_type)
                .map(|(_, k)| k.clone())
                .unwrap_or_default();
            let other: Vec<String> = all_dynamic
                .iter()
                .filter(|k| !own.contains(k))
                .cloned()
                .collect();
            for key in &value_keys {
                if other.contains(key) {
                    let mut params = vec![("@key", key.clone())];
                    params.extend(self.dynamic_message_parameters(ctx.node)?);
                    let msg = options.get("dynamicInvalidKeyMessage").and_then(Value::as_str).unwrap_or(
                        "'@key' is an unknown key because @dynamic_type_property_path is @dynamic_type_property_value (see config schema type @resolved_dynamic_type).",
                    ).to_string();
                    self.add(ctx, &msg, &params, None);
                }
            }
        }
        if !tree.root_and_static_root_opted_in(self.registry, ctx.node)? {
            return Ok(());
        }
        let required: Vec<String> = required_mapping_keys(node)
            .into_iter()
            .filter(|k| allowed.contains(k))
            .collect();
        for key in required.iter().filter(|k| !all_dynamic.contains(k)) {
            if !value_keys.contains(key) {
                let msg = options
                    .get("missingRequiredKeyMessage")
                    .and_then(Value::as_str)
                    .unwrap_or("'@key' is a required key.")
                    .to_string();
                self.add(ctx, &msg, &[("@key", key.clone())], None);
            }
        }
        for key in required.iter().filter(|k| all_dynamic.contains(k)) {
            if !value_keys.contains(key) {
                let mut params = vec![("@key", key.clone())];
                params.extend(self.dynamic_message_parameters(ctx.node)?);
                let msg = options.get("dynamicMissingRequiredKeyMessage").and_then(Value::as_str).unwrap_or(
                    "'@key' is a required key because @dynamic_type_property_path is @dynamic_type_property_value (see config schema type @resolved_dynamic_type).",
                ).to_string();
                self.add(ctx, &msg, &params, None);
            }
        }
        Ok(())
    }

    /// `ValidKeysConstraint::getAllowedKeys()`.
    fn allowed_keys(
        &self,
        options: &PhpArray,
        valid: &[String],
        resolved_type: &str,
    ) -> Result<Vec<String>, ValidationException> {
        match options.get("allowedKeys") {
            Some(Value::String(s)) if s == b"<infer>" => Ok(valid.to_vec()),
            Some(Value::Array(list)) => {
                let wanted: Vec<String> = list.iter().filter_map(|(_, v)| php_string(v)).collect();
                if wanted.iter().any(|k| !valid.contains(k)) {
                    return Err(ValidationException(format!(
                        "The type '{resolved_type}' explicitly specifies the allowed keys ({}), but they are not a subset of the statically defined mapping keys in the schema ({}).",
                        wanted.join(", "),
                        valid.join(", ")
                    )));
                }
                Ok(valid
                    .iter()
                    .filter(|k| wanted.contains(k))
                    .cloned()
                    .collect())
            }
            other => Err(ValidationException(format!(
                "'{}' is not a valid set of allowed keys.",
                other.and_then(php_string).unwrap_or_default()
            ))),
        }
    }

    /// `Mapping::getDynamicallyValidKeys()`: possible type => keys.
    fn dynamically_valid_keys(
        &self,
        id: NodeId,
    ) -> Result<Vec<(String, Vec<String>)>, ValidationException> {
        let tree = self.tree;
        if tree.node(id).parent.is_none() {
            return Ok(Vec::new());
        }
        let Some(original) = tree.original_type(id) else {
            return Ok(Vec::new());
        };
        if !original.contains(']') || original.starts_with('[') {
            return Ok(Vec::new());
        }
        if let Some(cached) = self.dynamic_cache.borrow().get(&original) {
            return Ok(cached.clone());
        }
        let possible = self.possible_types(&original);
        let mut per_type: Vec<(String, Vec<String>)> = Vec::new();
        // array_intersect_key($all_definitions, $possible): definition order.
        for type_name in self.registry.type_names() {
            if possible.contains(&type_name) {
                let def = self.registry.get_definition(&type_name)?;
                let keys = def
                    .get("mapping")
                    .and_then(Value::as_array)
                    .map(|m| m.iter().map(|(k, _)| key_str(k)).collect())
                    .unwrap_or_default();
                per_type.push((type_name, keys));
            }
        }
        if let Some(fallback) = self.registry.fallback_name(&original)
            && let Some(pos) = per_type.iter().position(|(t, _)| *t == fallback)
        {
            let (_, statically) = per_type.remove(pos);
            for (_, keys) in &mut per_type {
                keys.retain(|k| !statically.contains(k));
            }
        }
        self.dynamic_cache
            .borrow_mut()
            .insert(original, per_type.clone());
        Ok(per_type)
    }

    /// `Mapping::getPossibleTypes()`.
    fn possible_types(&self, name: &str) -> Vec<String> {
        static BRACKET: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\[[^\]]+\]").ok());
        let generic = match BRACKET.as_ref() {
            Some(re) => re.replace_all(name, "[]").into_owned(),
            None => name.to_string(),
        };
        let pattern = format!("^{}$", regex::escape(&generic).replace("\\[\\]", ".*"));
        let mut out: Vec<String> = match Regex::new(&pattern) {
            Ok(re) => self
                .registry
                .type_names()
                .into_iter()
                .filter(|t| re.is_match(t))
                .collect(),
            Err(_) => Vec::new(),
        };
        if let Some(fallback) = self.registry.fallback_name(&generic)
            && !out.contains(&fallback)
        {
            out.push(fallback);
        }
        out
    }

    /// `ValidKeysConstraintValidator::getDynamicMessageParameters()`.
    fn dynamic_message_parameters(
        &self,
        id: NodeId,
    ) -> Result<Vec<(&'static str, String)>, ValidationException> {
        let tree = self.tree;
        let node = tree.node(id);
        let unresolved = tree.original_type(id).unwrap_or_default();
        let resolved = node
            .definition
            .get("type")
            .and_then(type_string)
            .unwrap_or_default();
        let root_name = tree.node(tree.root()).name.clone().unwrap_or_default();
        let path = tree.property_path(id);
        let relative = path
            .strip_prefix(&format!("{root_name}."))
            .unwrap_or(&path)
            .to_string();
        let expression = unresolved
            .find('[')
            .and_then(|s| {
                unresolved[s + 1..]
                    .find(']')
                    .map(|e| unresolved[s + 1..s + 1 + e].to_string())
            })
            .unwrap_or_default();
        let instructions: Vec<&str> = expression.split('.').collect();
        let mut parts: Vec<String> = relative.split('.').map(str::to_string).collect();
        let mut params = vec![
            ("@unresolved_dynamic_type", unresolved.clone()),
            ("@resolved_dynamic_type", resolved),
        ];
        if instructions == ["%key"] {
            let key = parts.pop().unwrap_or_default();
            parts.push("%key".into());
            params.push(("@dynamic_type_property_path", parts.join(".")));
            params.push(("@dynamic_type_property_value", key));
            return Ok(params);
        }
        for instruction in instructions {
            if instruction == "%parent" {
                parts.pop();
            } else {
                parts.push(instruction.to_string());
            }
        }
        let resolved_path = parts.join(".");
        params.push(("@dynamic_type_property_path", resolved_path.clone()));
        let value = tree
            .get(&resolved_path)
            .map(|n| tree.node(n).value.clone())
            .ok_or_else(|| {
                ValidationException(format!(
                    "The configuration property {resolved_path} doesn't exist."
                ))
            })?;
        if matches!(value, Value::Null) {
            // Html::escape(NULL) is a TypeError in PHP.
            return Err(ValidationException(
                "TypeError: Drupal\\Component\\Utility\\Html::escape(): Argument #1 ($text) must be of type string, null given".into(),
            ));
        }
        params.push((
            "@dynamic_type_property_value",
            php_string(&value).unwrap_or_default(),
        ));
        Ok(params)
    }
}

/// The nested constraints of `Sequentially` / `AtLeastOneOf`: a list of
/// `{Name: options}`.
fn nested_constraints(options: &PhpArray) -> Vec<(String, PhpArray)> {
    let mut out = Vec::new();
    if let Some(Value::Array(list)) = options.get("constraints") {
        for (_, item) in list.iter() {
            if let Value::Array(item) = item {
                for (k, v) in item.iter() {
                    out.push((key_str(k), v.as_array().cloned().unwrap_or_default()));
                }
            }
        }
    }
    out
}

const NO_CHOICES: &str =
    "Either \"choices\" or \"callback\" must be specified on constraint Choice.";

/// PHP `(int) $value`.
fn php_int_cast(v: &Value) -> i64 {
    match v {
        Value::Null => 0,
        Value::Bool(b) => i64::from(*b),
        Value::Int(i) => *i,
        #[allow(clippy::cast_possible_truncation)]
        Value::Float(f) if f.is_finite() => *f as i64,
        Value::Float(_) => 0,
        Value::String(s) => php_string_to_int(&String::from_utf8_lossy(s)),
        Value::Array(a) => i64::from(!a.is_empty()),
        _ => 1,
    }
}

/// PHP `(int) "<string>"`: leading whitespace, then the longest numeric
/// prefix (an integer, or a float such as `1e3` that is truncated).
pub(crate) fn php_string_to_int(s: &str) -> i64 {
    let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    static LEADING: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"^[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)?").ok());
    let Some(m) = LEADING.as_ref().and_then(|re| re.find(t)) else {
        return 0;
    };
    let text = m.as_str();
    if let Ok(i) = text.parse::<i64>() {
        return i;
    }
    match text.parse::<f64>() {
        #[allow(clippy::cast_possible_truncation)]
        Ok(f) if f.is_finite() => f as i64,
        _ => 0,
    }
}

/// `CountryManager::getStandardList()` keys (Drupal 12.0.0-rc1, no alter hooks).
const COUNTRY_CODES: [&str; 259] = [
    "AC", "AD", "AE", "AF", "AG", "AI", "AL", "AM", "AN", "AO", "AQ", "AR", "AS", "AT", "AU", "AW",
    "AX", "AZ", "BA", "BB", "BD", "BE", "BF", "BG", "BH", "BI", "BJ", "BL", "BM", "BN", "BO", "BQ",
    "BR", "BS", "BT", "BV", "BW", "BY", "BZ", "CA", "CC", "CD", "CF", "CG", "CH", "CI", "CK", "CL",
    "CM", "CN", "CO", "CP", "CQ", "CR", "CU", "CV", "CW", "CX", "CY", "CZ", "DE", "DG", "DJ", "DK",
    "DM", "DO", "DZ", "EA", "EC", "EE", "EG", "EH", "ER", "ES", "ET", "FI", "FJ", "FK", "FM", "FO",
    "FR", "GA", "GB", "GD", "GE", "GF", "GG", "GH", "GI", "GL", "GM", "GN", "GP", "GQ", "GR", "GS",
    "GT", "GU", "GW", "GY", "HK", "HM", "HN", "HR", "HT", "HU", "IC", "ID", "IE", "IL", "IM", "IN",
    "IO", "IQ", "IR", "IS", "IT", "JE", "JM", "JO", "JP", "KE", "KG", "KH", "KI", "KM", "KN", "KP",
    "KR", "KW", "KY", "KZ", "LA", "LB", "LC", "LI", "LK", "LR", "LS", "LT", "LU", "LV", "LY", "MA",
    "MC", "MD", "ME", "MF", "MG", "MH", "MK", "ML", "MM", "MN", "MO", "MP", "MQ", "MR", "MS", "MT",
    "MU", "MV", "MW", "MX", "MY", "MZ", "NA", "NC", "NE", "NF", "NG", "NI", "NL", "NO", "NP", "NR",
    "NU", "NZ", "OM", "PA", "PE", "PF", "PG", "PH", "PK", "PL", "PM", "PN", "PR", "PS", "PT", "PW",
    "PY", "QA", "QO", "RE", "RO", "RS", "RU", "RW", "SA", "SB", "SC", "SD", "SE", "SG", "SH", "SI",
    "SJ", "SK", "SL", "SM", "SN", "SO", "SR", "SS", "ST", "SV", "SX", "SY", "SZ", "TA", "TC", "TD",
    "TF", "TG", "TH", "TJ", "TK", "TL", "TM", "TN", "TO", "TR", "TT", "TV", "TW", "TZ", "UA", "UG",
    "UM", "US", "UY", "UZ", "VA", "VC", "VE", "VG", "VI", "VN", "VU", "WF", "WS", "XK", "YE", "YT",
    "ZA", "ZM", "ZW",
];

/// `AccountCancellation::cancelMethods()` keys (no alter hooks).
const USER_CANCEL_METHODS: [&str; 4] = [
    "user_cancel_block",
    "user_cancel_block_unpublish",
    "user_cancel_reassign",
    "user_cancel_delete",
];

/// PHP `gettype()`.
fn php_gettype(v: &Value) -> String {
    match v {
        Value::Null => "NULL",
        Value::Bool(_) => "boolean",
        Value::Int(_) => "integer",
        Value::Float(_) => "double",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        _ => "object",
    }
    .to_string()
}

/// PHP `(float) "<string>"`: the longest numeric prefix, or 0.
pub(crate) fn php_string_to_float(s: &str) -> f64 {
    let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    static LEADING: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"^[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)?").ok());
    LEADING
        .as_ref()
        .and_then(|re| re.find(t))
        .and_then(|m| m.as_str().parse().ok())
        .unwrap_or(0.0)
}

/// A message option of a constraint, or the default.
fn opt_message(options: &PhpArray, key: &str, default: &str) -> String {
    options
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or(default)
        .to_string()
}

/// `filter_var($v, FILTER_VALIDATE_DOMAIN, FILTER_FLAG_HOSTNAME)`.
fn hostname_valid(host: &str) -> bool {
    let h = host.strip_suffix('.').unwrap_or(host);
    if h.is_empty() || h.len() > 253 {
        return false;
    }
    h.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    })
}

fn mapping_keys(node: &Node) -> Vec<String> {
    node.definition
        .get("mapping")
        .and_then(Value::as_array)
        .map(|m| m.iter().map(|(k, _)| key_str(k)).collect())
        .unwrap_or_default()
}

fn required_mapping_keys(node: &Node) -> Vec<String> {
    node.definition
        .get("mapping")
        .and_then(Value::as_array)
        .map(|m| {
            m.iter()
                .filter(|(_, d)| d.get("requiredKey").is_some_and(php_truthy))
                .map(|(k, _)| key_str(k))
                .collect()
        })
        .unwrap_or_default()
}

fn is_list(a: &PhpArray) -> bool {
    a.iter()
        .enumerate()
        .all(|(i, (k, _))| matches!(k, rupal_php_compat::ArrayKey::Int(n) if usize::try_from(*n).ok() == Some(i)))
}

fn callback_name(v: Option<&Value>) -> String {
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|(_, v)| php_string(v))
            .map(|s| s.trim_start_matches('\\').to_string())
            .collect::<Vec<_>>()
            .join("::"),
        Some(v) => php_string(v)
            .unwrap_or_default()
            .trim_start_matches('\\')
            .to_string(),
        None => String::new(),
    }
}

fn unexpected_value(value: &Value, expected: &str) -> ValidationException {
    ValidationException(format!(
        "Expected argument of type \"{expected}\", \"{}\" given",
        debug_type(value)
    ))
}

/// `get_debug_type()`.
fn debug_type(v: &Value) -> String {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        _ => "object",
    }
    .to_string()
}

/// A scalar as `(string)`, or `None` for arrays and objects.
fn scalar_string(v: &Value) -> Option<String> {
    match v {
        Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::String(_) => php_string(v),
        Value::Null => Some(String::new()),
        _ => None,
    }
}

/// Symfony `ConstraintValidator::formatValue()`.
pub(crate) fn format_value(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => php_float_string(*f),
        Value::String(s) => format!("\"{}\"", String::from_utf8_lossy(s)),
        Value::Array(_) => "array".into(),
        _ => "object".into(),
    }
}

/// `in_array($value, $choices, TRUE)` element check (`===`).
fn php_identical(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Float(x), Value::Float(y)) => x == y,
        _ => a == b,
    }
}

/// `is_numeric()` and the number.
fn php_numeric(v: &Value) -> Option<f64> {
    match v {
        Value::Int(i) => Some(*i as f64),
        Value::Float(f) => Some(*f),
        Value::String(s) => {
            let t = std::str::from_utf8(s).ok()?;
            let t = t.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
            let t = t.trim_end_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
            if NUMERIC.as_ref()?.is_match(t) {
                t.parse().ok()
            } else {
                None
            }
        }
        _ => None,
    }
}

static NUMERIC: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)?$").ok());
static INT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^[+-]?(0|[1-9][0-9]*)$").ok());

/// `$value >= 0` with PHP 8 comparison rules.
fn php_ge_zero(v: &Value) -> bool {
    match v {
        Value::Int(i) => *i >= 0,
        Value::Float(f) => *f >= 0.0,
        Value::Bool(_) | Value::Null | Value::Array(_) => true,
        Value::String(_) => match php_numeric(v) {
            Some(n) => n >= 0.0,
            // A non-numeric string is compared with "0" as a string.
            None => php_string(v).unwrap_or_default().as_str() >= "0",
        },
        _ => true,
    }
}

/// `PrimitiveTypeConstraintValidator` for the config element classes.
fn primitive_valid(class: &ElementClass, v: &Value) -> Result<bool, ValidationException> {
    Ok(match class {
        ElementClass::Boolean => match v {
            Value::Bool(_) => true,
            Value::Int(i) => *i == 0 || *i == 1,
            Value::Float(f) => *f == 1.0,
            Value::String(s) => s == b"0" || php_numeric(v) == Some(1.0) || s == b"1",
            _ => false,
        },
        ElementClass::Float => filter_float(v),
        ElementClass::Integer | ElementClass::Timestamp => filter_int(v),
        ElementClass::String | ElementClass::Email => {
            !matches!(v, Value::Array(_) | Value::Object(_))
        }
        ElementClass::Uri => match v {
            Value::Array(_) => {
                return Err(ValidationException(
                    "TypeError: parse_url(): Argument #1 ($url) must be of type string, array given".into(),
                ));
            }
            _ => uri_has_scheme(&php_string(v).unwrap_or_default()),
        },
        _ => true,
    })
}

fn filter_text(v: &Value) -> Option<String> {
    match v {
        Value::Bool(true) => Some("1".into()),
        Value::Bool(false) => Some(String::new()),
        Value::Int(_) | Value::Float(_) | Value::String(_) => php_string(v),
        _ => None,
    }
}

fn filter_trim(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\n', '\r', '\x0b'])
}

fn filter_int(v: &Value) -> bool {
    if let Value::Int(_) = v {
        return true;
    }
    let Some(text) = filter_text(v) else {
        return false;
    };
    let t = filter_trim(&text);
    INT.as_ref().is_some_and(|re| re.is_match(t)) && t.parse::<i64>().is_ok()
}

fn filter_float(v: &Value) -> bool {
    if let Value::Int(_) | Value::Float(_) = v {
        return true;
    }
    let Some(text) = filter_text(v) else {
        return false;
    };
    let t = filter_trim(&text);
    NUMERIC.as_ref().is_some_and(|re| re.is_match(t))
}

/// `parse_url($value, PHP_URL_SCHEME)` is not NULL/FALSE.
fn uri_has_scheme(s: &str) -> bool {
    let Some(colon) = s.find(':') else {
        return false;
    };
    let scheme = &s[..colon];
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return false;
    }
    // parse_url() treats "host:port" with a numeric port as a host, not a scheme.
    let rest = &s[colon + 1..];
    let port_digits = rest.chars().take_while(char::is_ascii_digit).count();
    !(port_digits > 0 && (port_digits == rest.len() || rest[port_digits..].starts_with('/')))
}

/// Symfony `UuidValidator` (strict mode, all versions).
fn uuid_strict_valid(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 36 {
        return false;
    }
    for (i, c) in b.iter().enumerate() {
        let ok = match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        };
        if !ok {
            return false;
        }
    }
    let version = b[14];
    if !(b'1'..=b'8').contains(&version) {
        return false;
    }
    matches!(b[19], b'8' | b'9' | b'a' | b'b' | b'A' | b'B')
}

/// Egulias strict mode, simplified: one `@`, a dot-atom local part and a
/// hostname.
fn email_valid(s: &str) -> bool {
    let Some((local, domain)) = s.rsplit_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() || local.len() > 64 {
        return false;
    }
    let atom_ok = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+/=?^_`{|}~-".contains(c))
    };
    local.split('.').all(atom_ok)
        && domain.split('.').all(|l| {
            !l.is_empty()
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                && !l.starts_with('-')
        })
}

/// `preg_match()` for the patterns of core schema (PCRE delimiters and the
/// `u`/`i` flags).
pub(crate) fn php_preg_match(pattern: &str, subject: &str) -> Option<bool> {
    let delimiter = pattern.chars().next()?;
    let end = pattern.rfind(delimiter)?;
    if end == 0 {
        return None;
    }
    let body = &pattern[delimiter.len_utf8()..end];
    let flags = &pattern[end + delimiter.len_utf8()..];
    let mut prefix = String::new();
    for f in flags.chars() {
        match f {
            'u' => {}
            'i' => prefix.push_str("(?i)"),
            's' => prefix.push_str("(?s)"),
            'm' => prefix.push_str("(?m)"),
            'x' => prefix.push_str("(?x)"),
            'D' => {}
            _ => return None,
        }
    }
    // PCRE `$` also matches before a final newline (no `D` flag).
    let body = if !flags.contains('D') && body.ends_with('$') && !body.ends_with("\\$") {
        format!("{}(?:\\n)?\\z", &body[..body.len() - 1])
    } else {
        body.to_string()
    };
    // PCRE `\x7f-\xff` without /u are bytes; schema uses them only in
    // ExtensionName (ASCII names in practice).
    let body = body.replace("\\x7f-\\xff", "\\x7f-\\x{ff}");
    let re = fancy_regex::Regex::new(&format!("{prefix}{body}")).ok()?;
    re.is_match(subject).ok()
}

/// `DrupalTranslator::trans()` + `FormattableMarkup::placeholderFormat()`.
pub(crate) fn translate(template: &str, params: &[(&str, String)], plural: Option<i64>) -> String {
    let mut template = template.to_string();
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (key, value) in params {
        let key = if let Some(inner) = key.strip_prefix("{{ ").and_then(|k| k.strip_suffix(" }}")) {
            format!("%{inner}")
        } else {
            (*key).to_string()
        };
        pairs.push((key, value.clone()));
    }
    if let Some(count) = plural
        && let Some((one, many)) = template.split_once('|')
    {
        template = if count == 1 {
            one.to_string()
        } else {
            many.to_string()
        };
        pairs.push(("@count".into(), count.to_string()));
    }
    let formatted: Vec<(String, String)> = pairs
        .into_iter()
        .filter_map(|(k, v)| {
            let replacement = match k.chars().next()? {
                '@' | ':' => escape(&v),
                '%' => format!("<em class=\"placeholder\">{}</em>", escape(&v)),
                _ => return None,
            };
            Some((k, replacement))
        })
        .collect();
    php_strtr(&template, &formatted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translate_formats_placeholders() {
        assert_eq!(
            translate(
                "The %value machine name is not valid.",
                &[("{{ value }}", "\"a<b\"".into())],
                None
            ),
            "The <em class=\"placeholder\">&quot;a&lt;b&quot;</em> machine name is not valid."
        );
        assert_eq!(
            translate(
                "This value should have exactly %limit character.|This value should have exactly %limit characters.",
                &[("{{ limit }}", "43".into())],
                Some(43)
            ),
            "This value should have exactly <em class=\"placeholder\">43</em> characters."
        );
    }

    #[test]
    fn preg_match_handles_core_patterns() {
        assert_eq!(php_preg_match("/^[a-z0-9_]+$/", "abc_1"), Some(true));
        assert_eq!(php_preg_match("/^[a-z0-9_]+$/", "abc\n"), Some(true));
        assert_eq!(php_preg_match("/([^\\PC])/u", "a\nb"), Some(true));
        assert_eq!(
            php_preg_match("/([^\\PC\\x09\\x0a\\x0d])/u", "a\nb"),
            Some(false)
        );
    }
}
