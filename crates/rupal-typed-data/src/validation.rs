//! Validation: the `Constraint` plugin type, the execution context,
//! violations and the recursive validator
//! (`RecursiveContextualValidator::validateNode()`).
//!
//! The walk: the constraints of a node (`getConstraints()` of its definition
//! plus class constraints), then its children in order, unless the node is
//! empty. A node validated with given constraints (ComplexData) does not
//! recurse. Messages are rendered like `DrupalTranslator` (see
//! [`crate::php::translate`]).

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt;
use std::sync::OnceLock;

use rupal_hook::ModuleName;
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, PluginId, compiled_in};
use rupal_service::ServiceContainer;

use crate::data_type::data_type;
use crate::php::{self, translate};
use crate::typed_data::{Name, TypedData};

/// The definition of a validation constraint (attribute `#[Constraint]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstraintDefinition {
    /// `label`
    pub label: Cow<'static, str>,
    /// `type`: the data types that the constraint applies to (empty: any).
    pub types: &'static [&'static str],
}

/// A constraint instance (Symfony `Constraint` + its validator).
pub trait ConstraintPlugin: fmt::Debug {
    /// The message templates: (option name, template).
    fn messages(&self) -> Vec<(&'static str, &str)> {
        Vec::new()
    }

    /// `ConstraintValidator::validate($value, $constraint)`. `data` is the
    /// typed data node (`getTypedData()`), `value` its canonical value.
    ///
    /// # Errors
    ///
    /// The cases where PHP throws (`UnexpectedValueException`, ...).
    fn validate<'t, 'd>(
        &self,
        data: &'t TypedData<'d>,
        value: &Value,
        ctx: &mut ExecutionContext<'t, 'd>,
    ) -> Result<(), ValidationError> {
        let _ = (data, value, ctx);
        Ok(())
    }

    /// False for constraints whose validator is not ported yet: the validator
    /// records them as unsupported.
    fn supported(&self) -> bool {
        true
    }
}

rupal_plugin::declare_plugin_type! {
    /// Validation constraints (`validation.constraint`, attribute `#[Constraint]`).
    /// Configuration: the constraint options (Drupal `$options`).
    pub struct Constraint: "validation.constraint" {
        definition = ConstraintDefinition;
        instance = dyn ConstraintPlugin;
        configuration = PhpArray;
    }
}

/// A PHP exception during validation (class and message).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ValidationError(pub String);

impl ValidationError {
    /// Symfony `UnexpectedValueException`.
    #[must_use]
    pub fn unexpected_value(value: &Value, expected: &str) -> Self {
        Self(format!(
            "Symfony\\Component\\Validator\\Exception\\UnexpectedValueException: Expected argument of type \"{expected}\", \"{}\" given",
            php::debug_type(value)
        ))
    }
}

/// One violation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// `getPropertyPath()`, for example `title.0.value`.
    pub property_path: String,
    /// The rendered message (HTML).
    pub message: String,
    /// The constraint plugin ID.
    pub constraint: String,
}

/// Data from outside the typed data tree that some validators need (the
/// entity storage, the current user, options providers). Each method returns
/// `None` when the environment cannot answer; the validator then records the
/// constraint as unsupported instead of guessing.
pub trait ValidationEnvironment: fmt::Debug {
    /// `OptionsProviderInterface::getSettableValues()` of an options-providing
    /// node (field items, `filter_format`).
    fn settable_values(&self, data: &TypedData<'_>) -> Option<Vec<Value>> {
        let _ = data;
        None
    }

    /// True if the entity exists (`ValidReference`).
    fn entity_exists(&self, entity_type: &str, id: &Value) -> Option<bool> {
        let _ = (entity_type, id);
        None
    }

    /// True if another entity than `exclude_id` has this field value
    /// (`UniqueField`, case-insensitive like the SQL query).
    fn field_value_taken(
        &self,
        entity_type: &str,
        field: &str,
        value: &Value,
        exclude_id: Option<&Value>,
    ) -> Option<bool> {
        let _ = (entity_type, field, value, exclude_id);
        None
    }

    /// The stored `changed` time of an entity translation (`EntityChanged`).
    fn stored_changed_time(&self, entity_type: &str, id: &Value, langcode: &str) -> Option<i64> {
        let _ = (entity_type, id, langcode);
        None
    }

    /// The current user has the permission.
    fn has_permission(&self, permission: &str) -> Option<bool> {
        let _ = permission;
        None
    }

    /// The values of an `AllowedValues` `callback` option (a PHP static
    /// method such as `Drupal\user\Entity\User::getAllowedTimezones`).
    fn callback_values(&self, callback: &str) -> Option<Vec<Value>> {
        let _ = callback;
        None
    }

    /// The stored value (main property of the first item) of a field of a
    /// saved entity (`loadUnchanged()`): `Some(None)` when the field is empty.
    fn stored_field_value(
        &self,
        entity_type: &str,
        id: &Value,
        field: &str,
    ) -> Option<Option<Value>> {
        let _ = (entity_type, id, field);
        None
    }

    /// The ID of the current user.
    fn current_user_id(&self) -> Option<i64> {
        None
    }
}

/// An environment that answers nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoEnvironment;

impl ValidationEnvironment for NoEnvironment {}

/// The result of a validation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidationReport {
    /// The violations in PHP order.
    pub violations: Vec<Violation>,
    /// Constraints that were skipped (no plugin, or the environment could
    /// not answer).
    pub unsupported: BTreeSet<String>,
}

/// The execution context (`ExecutionContextInterface`).
#[derive(Debug)]
pub struct ExecutionContext<'t, 'd> {
    path: String,
    /// The typed data nodes from the root to the current node.
    stack: Vec<&'t TypedData<'d>>,
    env: &'t dyn ValidationEnvironment,
    constraint: String,
    report: ValidationReport,
}

/// `PropertyPath::append()`.
#[must_use]
pub fn append_path(base: &str, sub: &str) -> String {
    if sub.is_empty() {
        base.to_owned()
    } else if base.is_empty() {
        sub.to_owned()
    } else if sub.starts_with('[') {
        format!("{base}{sub}")
    } else {
        format!("{base}.{sub}")
    }
}

impl<'t, 'd> ExecutionContext<'t, 'd> {
    /// The property path of the current node.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The environment.
    #[must_use]
    pub fn env(&self) -> &'t dyn ValidationEnvironment {
        self.env
    }

    /// The ID of the constraint being validated.
    #[must_use]
    pub fn constraint_name(&self) -> &str {
        &self.constraint
    }

    /// The ancestors of the current node, root first (without the node).
    #[must_use]
    pub fn ancestors(&self) -> &[&'t TypedData<'d>] {
        let n = self.stack.len().saturating_sub(1);
        self.stack.get(..n).unwrap_or(&[])
    }

    /// The root (`getRoot()`).
    #[must_use]
    pub fn root(&self) -> Option<&'t TypedData<'d>> {
        self.stack.first().copied()
    }

    /// `addViolation($template, $params)` at the current path. `plural` is
    /// `setPlural()`.
    pub fn add_violation(
        &mut self,
        template: &str,
        params: &[(&str, String)],
        plural: Option<i64>,
    ) {
        let path = self.path.clone();
        self.add_violation_at(path, template, params, plural);
    }

    /// `buildViolation()->atPath($sub)->addViolation()`.
    pub fn add_violation_at_sub(
        &mut self,
        sub: &str,
        template: &str,
        params: &[(&str, String)],
        plural: Option<i64>,
    ) {
        let path = append_path(&self.path, sub);
        self.add_violation_at(path, template, params, plural);
    }

    fn add_violation_at(
        &mut self,
        path: String,
        template: &str,
        params: &[(&str, String)],
        plural: Option<i64>,
    ) {
        self.report.violations.push(Violation {
            property_path: path,
            message: translate(template, params, plural),
            constraint: self.constraint.clone(),
        });
    }

    /// Records a constraint that could not be checked.
    pub fn unsupported(&mut self, what: impl Into<String>) {
        self.report.unsupported.insert(what.into());
    }

    /// Validates `data` (a node below the current one, `inContext()->validate()`)
    /// with the given constraints, at the path of the current node plus the
    /// data name. It does not recurse into the data.
    ///
    /// # Errors
    ///
    /// A validator throws.
    pub fn validate_with(
        &mut self,
        data: &'t TypedData<'d>,
        constraints: &[(String, Value)],
    ) -> Result<(), ValidationError> {
        validate_node(self, data, Some(constraints), false)
    }
}

fn services() -> Option<&'static ServiceContainer> {
    static SERVICES: OnceLock<Option<ServiceContainer>> = OnceLock::new();
    SERVICES
        .get_or_init(|| ServiceContainer::build(&[ModuleName::CORE]).ok())
        .as_ref()
}

/// Makes a constraint instance (`ConstraintManager::create($name, $options)`).
/// `Ok(None)` if no plugin has this ID (PHP: `PluginNotFoundException`).
///
/// # Errors
///
/// A list as options, or invalid options.
pub fn create_constraint(
    name: &str,
    options: &Value,
) -> Result<Option<Box<dyn ConstraintPlugin>>, ValidationError> {
    let options = match options {
        Value::Null => PhpArray::new(),
        Value::Array(a) => {
            if !a.is_empty() && php::is_list(a) {
                return Err(ValidationError(
                    "InvalidArgumentException: $options must be an associative array or NULL."
                        .into(),
                ));
            }
            a.clone()
        }
        other => {
            let mut a = PhpArray::new();
            a.insert("value", other.clone());
            a
        }
    };
    let Some(registration) = compiled_in::<Constraint>().find(|r| r.id == name) else {
        return Ok(None);
    };
    let Some(services) = services() else {
        return Ok(None);
    };
    let plugin_id = PluginId::from_static(registration.id);
    (registration.create)(CreateArgs {
        plugin_id: &plugin_id,
        definition: &registration.definition,
        configuration: options,
        services,
    })
    .map(Some)
    .map_err(|e| ValidationError(format!("InvalidOptionsException: {e}")))
}

/// The constraints of a node: `getConstraints()` of the definition, then the
/// class constraints of field items and lists.
#[must_use]
pub fn node_constraints(data: &TypedData<'_>) -> Vec<(String, Value)> {
    let mut out: Vec<(String, Value)> = data
        .definition
        .get_constraints()
        .into_iter()
        .map(|(k, v)| (key_string(&k), v))
        .collect();
    out.extend(data.definition.class_constraints.iter().cloned());
    let removed = &data.definition.class_removed_constraints;
    if !removed.is_empty() {
        out.retain(|(name, _)| !removed.contains(name));
    }
    out
}

fn key_string(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

/// True if the canonical representation of the node is the typed data object
/// (`unwrap_for_canonical_representation: FALSE`: entities, field items and
/// field item lists).
#[must_use]
pub fn canonical_is_object(data: &TypedData<'_>) -> bool {
    let def = data.definition.item_definition().unwrap_or(data.definition);
    data_type(&def.data_type).is_some_and(|t| !t.unwrap)
}

/// Validates typed data (`TypedDataInterface::validate()`).
///
/// # Errors
///
/// A validator throws (PHP exception).
pub fn validate(
    data: &TypedData<'_>,
    env: &dyn ValidationEnvironment,
) -> Result<ValidationReport, ValidationError> {
    let mut ctx = ExecutionContext {
        path: String::new(),
        stack: Vec::new(),
        env,
        constraint: String::new(),
        report: ValidationReport::default(),
    };
    validate_node(&mut ctx, data, None, true)?;
    Ok(ctx.report)
}

fn validate_node<'t, 'd>(
    ctx: &mut ExecutionContext<'t, 'd>,
    data: &'t TypedData<'d>,
    constraints: Option<&[(String, Value)]>,
    root: bool,
) -> Result<(), ValidationError> {
    let previous_path = ctx.path.clone();
    let previous_constraint = ctx.constraint.clone();
    if !root && !matches!(data.name, Name::Root) {
        ctx.path = append_path(&previous_path, &data.name.as_path_element());
    }
    ctx.stack.push(data);
    let value = data.value();
    let given = constraints.is_some();
    let own;
    let list = match constraints {
        Some(c) => c,
        None => {
            own = node_constraints(data);
            &own
        }
    };
    let result = (|| {
        for (name, options) in list {
            let Some(plugin) = create_constraint(name, options)? else {
                ctx.unsupported(name.clone());
                continue;
            };
            if !plugin.supported() {
                ctx.unsupported(name.clone());
                continue;
            }
            ctx.constraint.clone_from(name);
            plugin.validate(data, &value, ctx)?;
        }
        if (root || !given) && data.is_container() && !data.is_empty() {
            for child in data.children() {
                validate_node(ctx, child, None, false)?;
            }
        }
        Ok(())
    })();
    ctx.stack.pop();
    ctx.path = previous_path;
    ctx.constraint = previous_constraint;
    result
}
