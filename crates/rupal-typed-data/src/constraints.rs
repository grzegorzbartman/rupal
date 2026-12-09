//! The core validation constraints that TypedData and the Entity API use:
//! `NotNull`, `NotBlank`, `Length`, `Range`, `Count`, `AllowedValues`,
//! `Choice`, `Regex`, `Email`, `Uuid`, `PrimitiveType`, `ComplexData`.
//! Messages and parameters are those of the Drupal constraint classes (or the
//! Symfony classes that Drupal registers).
//!
//! Each constraint is a plugin of type [`Constraint`] with the options as
//! configuration. [`simple_constraint!`](crate::simple_constraint) registers
//! a constraint whose validator is a function.

use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::data_type::{DataTypeKind, PrimitiveKind, cast, data_type};
use crate::php;
use crate::typed_data::TypedData;
use crate::validation::{ExecutionContext, ValidationError};

/// Registers a constraint plugin whose validator is a function
/// `fn(&PhpArray, &TypedData, &Value, &mut ExecutionContext) -> Result<(), ValidationError>`.
///
/// ```ignore
/// rupal_typed_data::simple_constraint!(NotNullConstraint, "NotNull", "NotNull", "core", not_null);
/// ```
#[macro_export]
macro_rules! simple_constraint {
    ($ty:ident, $id:literal, $label:literal, $module:literal, $validate:path) => {
        #[doc = concat!("The `", $id, "` constraint.")]
        #[::rupal_plugin::plugin($crate::Constraint, id = $id, module = $module, definition = $crate::ConstraintDefinition {
            label: ::std::borrow::Cow::Borrowed($label),
            types: &[],
        })]
        #[derive(Debug, Clone, PartialEq)]
        pub struct $ty(pub ::rupal_php_compat::PhpArray);

        impl ::rupal_plugin::CreatePlugin<$crate::Constraint> for $ty {
            fn create(
                args: ::rupal_plugin::CreateArgs<'_, $crate::Constraint>,
            ) -> Result<Self, ::rupal_plugin::PluginError> {
                Ok(Self(args.configuration))
            }
        }

        impl $crate::ConstraintPlugin for $ty {
            fn validate<'t, 'd>(
                &self,
                data: &'t $crate::TypedData<'d>,
                value: &::rupal_php_compat::Value,
                ctx: &mut $crate::ExecutionContext<'t, 'd>,
            ) -> Result<(), $crate::ValidationError> {
                $validate(&self.0, data, value, ctx)
            }
        }
    };
}

/// A string option, or the default.
#[must_use]
pub fn opt_message(options: &PhpArray, key: &str, default: &str) -> String {
    options
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or(default)
        .to_string()
}

fn opt(options: &PhpArray, key: &str) -> Option<Value> {
    options
        .get(key)
        .filter(|v| !matches!(v, Value::Null))
        .cloned()
}

fn is_null(v: &Value) -> bool {
    matches!(v, Value::Null)
}

/// `NotNullConstraintValidator`: an empty list or complex data counts as NULL.
///
/// # Errors
///
/// Never.
pub fn not_null(
    options: &PhpArray,
    data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    let null = is_null(value) || (data.is_container() && data.is_empty());
    if null {
        let msg = opt_message(options, "message", "This value should not be null.");
        ctx.add_violation(&msg, &[("{{ value }}", "null".into())], None);
    }
    Ok(())
}

/// Symfony `NotBlankValidator`.
///
/// # Errors
///
/// Never.
pub fn not_blank(
    options: &PhpArray,
    _data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    if options.get("allowNull").is_some_and(php::to_bool) && is_null(value) {
        return Ok(());
    }
    // `false === $value || (empty($value) && '0' != $value)`.
    let empty = !php::to_bool(value);
    let loose_zero = match value {
        Value::Int(0) => true,
        Value::Float(f) => *f == 0.0,
        Value::String(s) => s == b"0",
        _ => false,
    };
    if matches!(value, Value::Bool(false)) || (empty && !loose_zero) {
        let msg = opt_message(options, "message", "This value should not be blank.");
        ctx.add_violation(&msg, &[("{{ value }}", php::format_value(value))], None);
    }
    Ok(())
}

/// Drupal `LengthConstraint` (Symfony `LengthValidator`, code points).
///
/// # Errors
///
/// A non-scalar value.
pub fn length(
    options: &PhpArray,
    _data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    if is_null(value) {
        return Ok(());
    }
    let Some(text) = php::scalar_string(value) else {
        return Err(ValidationError::unexpected_value(value, "string"));
    };
    let exactly = opt(options, "exactly").map(|v| php::to_int(&v));
    let min = opt(options, "min").map(|v| php::to_int(&v)).or(exactly);
    let max = opt(options, "max").map(|v| php::to_int(&v)).or(exactly);
    let length = i64::try_from(text.chars().count()).unwrap_or(i64::MAX);
    let exact_msg = opt_message(
        options,
        "exactMessage",
        "This value should have exactly %limit character.|This value should have exactly %limit characters.",
    );
    let text_value = php::format_value(&Value::str(&text));
    if let Some(max) = max
        && length > max
    {
        let msg = if min == Some(max) {
            exact_msg
        } else {
            opt_message(
                options,
                "maxMessage",
                "This value is too long. It should have %limit character or less.|This value is too long. It should have %limit characters or less.",
            )
        };
        ctx.add_violation(
            &msg,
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
            opt_message(
                options,
                "minMessage",
                "This value is too short. It should have %limit character or more.|This value is too short. It should have %limit characters or more.",
            )
        };
        ctx.add_violation(
            &msg,
            &[
                ("{{ value }}", text_value),
                ("{{ limit }}", min.to_string()),
            ],
            Some(min),
        );
    }
    Ok(())
}

/// Drupal `RangeConstraint` (Symfony `RangeValidator`).
///
/// # Errors
///
/// Never.
pub fn range(
    options: &PhpArray,
    _data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    if is_null(value) {
        return Ok(());
    }
    let Some(number) = php::numeric(value) else {
        let msg = opt_message(
            options,
            "invalidMessage",
            "This value should be a valid number.",
        );
        ctx.add_violation(&msg, &[("{{ value }}", php::format_value(value))], None);
        return Ok(());
    };
    let min = opt(options, "min");
    let max = opt(options, "max");
    let below = min
        .as_ref()
        .and_then(php::numeric)
        .is_some_and(|m| number < m);
    let above = max
        .as_ref()
        .and_then(php::numeric)
        .is_some_and(|m| number > m);
    let v = php::format_value(value);
    match (min, max) {
        (Some(lo), Some(hi)) => {
            if below || above {
                ctx.add_violation(
                    "This value should be between %min and %max.",
                    &[
                        ("{{ value }}", v),
                        ("{{ min }}", php::format_value(&lo)),
                        ("{{ max }}", php::format_value(&hi)),
                    ],
                    None,
                );
            }
        }
        (None, Some(hi)) if above => ctx.add_violation(
            "This value should be %limit or less.",
            &[("{{ value }}", v), ("{{ limit }}", php::format_value(&hi))],
            None,
        ),
        (Some(lo), None) if below => ctx.add_violation(
            "This value should be %limit or more.",
            &[("{{ value }}", v), ("{{ limit }}", php::format_value(&lo))],
            None,
        ),
        _ => {}
    }
    Ok(())
}

/// Drupal `CountConstraint` (Symfony `CountValidator`).
///
/// # Errors
///
/// A value that is not an array or a list.
pub fn count(
    options: &PhpArray,
    data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    if is_null(value) {
        return Ok(());
    }
    let n = match value {
        Value::Array(a) => a.len(),
        _ if data.is_container() => data.count(),
        _ => {
            return Err(ValidationError::unexpected_value(
                value,
                "array|\\Countable",
            ));
        }
    };
    let n = i64::try_from(n).unwrap_or(i64::MAX);
    let exactly = opt(options, "exactly").map(|v| php::to_int(&v));
    let min = opt(options, "min").map(|v| php::to_int(&v)).or(exactly);
    let max = opt(options, "max").map(|v| php::to_int(&v)).or(exactly);
    let exact = min.is_some() && min == max;
    let exact_msg = opt_message(
        options,
        "exactMessage",
        "This collection should contain exactly %limit element.|This collection should contain exactly %limit elements.",
    );
    let params = |limit: i64| {
        [
            ("{{ count }}", n.to_string()),
            ("{{ limit }}", limit.to_string()),
        ]
    };
    if let Some(max) = max
        && n > max
    {
        let msg = if exact {
            exact_msg
        } else {
            opt_message(
                options,
                "maxMessage",
                "This collection should contain %limit element or less.|This collection should contain %limit elements or less.",
            )
        };
        ctx.add_violation(&msg, &params(max), Some(max));
        return Ok(());
    }
    if let Some(min) = min
        && n < min
    {
        let msg = if exact {
            exact_msg
        } else {
            opt_message(
                options,
                "minMessage",
                "This collection should contain %limit element or more.|This collection should contain %limit elements or more.",
            )
        };
        ctx.add_violation(&msg, &params(min), Some(min));
    }
    Ok(())
}

/// PHP `settype($choice, gettype($value))` for scalars.
fn settype_like(choice: &Value, like: &Value) -> Value {
    match like {
        Value::String(_) => Value::str(&php::to_string(choice).unwrap_or_default()),
        Value::Int(_) => Value::Int(php::to_int(choice)),
        Value::Float(_) => Value::Float(php::to_float(choice)),
        Value::Bool(_) => Value::Bool(php::to_bool(choice)),
        _ => choice.clone(),
    }
}

fn identical(a: &Value, b: &Value) -> bool {
    a == b
}

fn choices_of(options: &PhpArray) -> Option<Vec<Value>> {
    match options.get("choices") {
        Some(Value::Array(a)) => Some(a.iter().map(|(_, v)| v.clone()).collect()),
        _ => None,
    }
}

fn choice_violation(
    options: &PhpArray,
    value: &Value,
    choices: &[Value],
    ctx: &mut ExecutionContext<'_, '_>,
) {
    let msg = opt_message(
        options,
        "message",
        "The value you selected is not a valid choice.",
    );
    let text = choices
        .iter()
        .map(php::format_value)
        .collect::<Vec<_>>()
        .join(", ");
    ctx.add_violation(
        &msg,
        &[
            ("{{ value }}", php::format_value(value)),
            ("{{ choices }}", text),
        ],
        None,
    );
}

/// Symfony `ChoiceValidator` (strict, single value).
///
/// # Errors
///
/// No choices.
pub fn choice(
    options: &PhpArray,
    _data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    let Some(choices) = choices_of(options) else {
        return Err(ValidationError(
            "Symfony\\Component\\Validator\\Exception\\ConstraintDefinitionException: Either \"choices\" or \"callback\" must be specified on constraint Choice.".into(),
        ));
    };
    if is_null(value) {
        return Ok(());
    }
    if !choices.iter().any(|c| identical(c, value)) {
        choice_violation(options, value, &choices, ctx);
    }
    Ok(())
}

/// `AllowedValuesConstraintValidator`: options providers (field items,
/// `filter_format`) give the choices through the environment; complex data
/// checks its main property; the value is cast to the data type and the
/// choices are cast to the value's PHP type.
///
/// # Errors
///
/// Non-primitive data without options.
pub fn allowed_values<'t, 'd>(
    options: &PhpArray,
    data: &'t TypedData<'d>,
    value: &Value,
    ctx: &mut ExecutionContext<'t, 'd>,
) -> Result<(), ValidationError> {
    let info = data_type(&data.definition.data_type);
    let mut options = options.clone();
    let mut target = data;
    let mut value = value.clone();
    if info.is_some_and(|t| t.options_provider) {
        let Some(allowed) = ctx.env().settable_values(data) else {
            ctx.unsupported(format!("AllowedValues:{}", data.definition.data_type));
            return Ok(());
        };
        let mut a = PhpArray::new();
        for v in allowed {
            a.push(v);
        }
        options.insert("choices", Value::Array(a));
        if data.is_container() {
            let main = match &data.definition.kind {
                crate::DefinitionKind::Complex { main_property, .. } => main_property.clone(),
                _ => None,
            };
            let Some(main) = main else {
                return Err(ValidationError(
                    "LogicException: Cannot validate allowed values for complex data without a main property.".into(),
                ));
            };
            let Some(prop) = data.get(&main) else {
                return Ok(());
            };
            target = prop;
            value = prop.value();
        }
    }
    if is_null(&value) {
        return Ok(());
    }
    if !options.contains_key("choices")
        && let Some(callback) = options.get("callback").and_then(Value::as_str)
    {
        let Some(allowed) = ctx.env().callback_values(callback) else {
            ctx.unsupported(format!("AllowedValues:{callback}"));
            return Ok(());
        };
        let mut a = PhpArray::new();
        for v in allowed {
            a.push(v);
        }
        options.insert("choices", Value::Array(a));
    }
    let kind = match data_type(&target.definition.data_type).map(|t| t.kind) {
        Some(DataTypeKind::Primitive(kind)) => kind,
        _ => {
            return Err(ValidationError(
                "LogicException: The data type must be a PrimitiveInterface at this point.".into(),
            ));
        }
    };
    let casted = cast(kind, &target.value());
    let Some(choices) = choices_of(&options) else {
        return Err(ValidationError(
            "Symfony\\Component\\Validator\\Exception\\ConstraintDefinitionException: Either \"choices\" or \"callback\" must be specified on constraint Choice.".into(),
        ));
    };
    let choices: Vec<Value> = choices.iter().map(|c| settype_like(c, &casted)).collect();
    if !choices.iter().any(|c| identical(c, &casted)) {
        choice_violation(&options, &casted, &choices, ctx);
    }
    Ok(())
}

/// Symfony `RegexValidator`.
///
/// # Errors
///
/// A non-scalar value or an unsupported pattern.
pub fn regex(
    options: &PhpArray,
    _data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    if is_null(value) || matches!(value, Value::String(s) if s.is_empty()) {
        return Ok(());
    }
    let Some(text) = php::scalar_string(value) else {
        return Err(ValidationError::unexpected_value(value, "string"));
    };
    let pattern = options
        .get("pattern")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let matched = php::preg_match(&pattern, &text)
        .ok_or_else(|| ValidationError(format!("unsupported regular expression {pattern}")))?;
    let expected = options.get("match").is_none_or(php::to_bool);
    if matched != expected {
        let msg = opt_message(options, "message", "This value is not valid.");
        ctx.add_violation(
            &msg,
            &[
                ("{{ value }}", php::format_value(&Value::str(&text))),
                ("{{ pattern }}", pattern),
            ],
            None,
        );
    }
    Ok(())
}

/// Drupal `EmailConstraint` (`EmailValidator`).
///
/// # Errors
///
/// A non-scalar value.
pub fn email(
    options: &PhpArray,
    _data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    if is_null(value) || matches!(value, Value::String(s) if s.is_empty()) {
        return Ok(());
    }
    let Some(text) = php::scalar_string(value) else {
        return Err(ValidationError::unexpected_value(value, "string"));
    };
    if text.is_empty() {
        return Ok(());
    }
    if !php::email_valid(&text) {
        let msg = opt_message(
            options,
            "message",
            "This value is not a valid email address.",
        );
        ctx.add_violation(
            &msg,
            &[("{{ value }}", php::format_value(&Value::str(&text)))],
            None,
        );
    }
    Ok(())
}

/// Drupal `UuidConstraint` (Symfony `UuidValidator`, strict).
///
/// # Errors
///
/// A non-scalar value.
pub fn uuid(
    options: &PhpArray,
    _data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    if is_null(value) || matches!(value, Value::String(s) if s.is_empty()) {
        return Ok(());
    }
    let Some(text) = php::scalar_string(value) else {
        return Err(ValidationError::unexpected_value(value, "string"));
    };
    if !php::uuid_strict_valid(&text) {
        let msg = opt_message(options, "message", "This is not a valid UUID.");
        ctx.add_violation(
            &msg,
            &[("{{ value }}", php::format_value(&Value::str(&text)))],
            None,
        );
    }
    Ok(())
}

/// `PrimitiveTypeConstraintValidator`.
///
/// # Errors
///
/// `parse_url()` of an array (PHP `TypeError`).
pub fn primitive_type(
    options: &PhpArray,
    data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    if is_null(value) {
        return Ok(());
    }
    let Some(DataTypeKind::Primitive(kind)) = data_type(&data.definition.data_type).map(|t| t.kind)
    else {
        return Ok(());
    };
    let scalar = matches!(
        value,
        Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::String(_)
    );
    let valid = match kind {
        PrimitiveKind::Binary => false,
        PrimitiveKind::Boolean => match value {
            Value::Bool(_) => true,
            Value::Int(i) => *i == 0 || *i == 1,
            Value::String(s) => s == b"0" || s == b"1" || php::numeric(value) == Some(1.0),
            Value::Float(f) => *f == 1.0,
            _ => false,
        },
        PrimitiveKind::Float => php::filter_float(value),
        PrimitiveKind::Integer | PrimitiveKind::TimeSpan => php::filter_int(value),
        // `Timestamp` is also a `DateTimeInterface`: `getDateTime()` throws
        // for a value that is not numeric (`DateTimePlus::createFromTimestamp()`).
        PrimitiveKind::Timestamp => php::filter_int(value) && php::numeric(value).is_some(),
        PrimitiveKind::Decimal => php::preg_match(
            "/^[+-]?((\\d+(\\.\\d*)?)|(\\.\\d+))$/i",
            &php::to_string(value).unwrap_or_default(),
        )
        .unwrap_or(false),
        PrimitiveKind::Uri => match value {
            Value::Array(_) => {
                return Err(ValidationError(
                    "TypeError: parse_url(): Argument #1 ($url) must be of type string, array given"
                        .into(),
                ));
            }
            _ => php::uri_has_scheme(&php::to_string(value).unwrap_or_default()),
        },
        PrimitiveKind::String
        | PrimitiveKind::Email
        | PrimitiveKind::DateTimeIso8601
        | PrimitiveKind::DurationIso8601 => scalar,
        PrimitiveKind::Enum => true,
    };
    if !valid {
        let msg = opt_message(
            options,
            "message",
            "This value should be of the correct primitive type.",
        );
        let shown = match value {
            Value::Array(_) => "Array".to_string(),
            v => php::to_string(v).unwrap_or_default(),
        };
        ctx.add_violation(&msg, &[("%value", shown)], None);
    }
    Ok(())
}

/// `ComplexDataConstraintValidator`: validates each named property with the
/// given constraints (no recursion).
///
/// # Errors
///
/// The data is not complex, or a nested validator throws.
pub fn complex_data<'t, 'd>(
    options: &PhpArray,
    data: &'t TypedData<'d>,
    _value: &Value,
    ctx: &mut ExecutionContext<'t, 'd>,
) -> Result<(), ValidationError> {
    if !matches!(data.data, crate::Data::Complex { .. }) {
        return Err(ValidationError(
            "Symfony\\Component\\Validator\\Exception\\UnexpectedTypeException: ComplexData".into(),
        ));
    }
    let properties = match options.get("properties") {
        Some(Value::Array(p)) => p.clone(),
        _ => options.clone(),
    };
    for (name, constraints) in properties.iter() {
        let ArrayKey::Str(name) = name else { continue };
        let name = String::from_utf8_lossy(name);
        let Some(property) = data.get(&name) else {
            continue;
        };
        let list: Vec<(String, Value)> = match constraints {
            Value::Array(c) => c
                .iter()
                .map(|(k, v)| {
                    (
                        String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                        v.clone(),
                    )
                })
                .collect(),
            _ => Vec::new(),
        };
        ctx.validate_with(property, &list)?;
    }
    Ok(())
}

crate::simple_constraint!(NotNullConstraint, "NotNull", "NotNull", "core", not_null);
crate::simple_constraint!(
    NotBlankConstraint,
    "NotBlank",
    "Not blank",
    "core",
    not_blank
);
crate::simple_constraint!(LengthConstraint, "Length", "Length", "core", length);
crate::simple_constraint!(RangeConstraint, "Range", "Range", "core", range);
crate::simple_constraint!(CountConstraint, "Count", "Count", "core", count);
crate::simple_constraint!(ChoiceConstraint, "Choice", "Choice", "core", choice);
crate::simple_constraint!(
    AllowedValuesConstraint,
    "AllowedValues",
    "Allowed values",
    "core",
    allowed_values
);
crate::simple_constraint!(RegexConstraint, "Regex", "Regex", "core", regex);
crate::simple_constraint!(EmailConstraint, "Email", "Email", "core", email);
crate::simple_constraint!(
    UuidConstraint,
    "Uuid",
    "Universally Unique Identifier",
    "core",
    uuid
);
crate::simple_constraint!(
    PrimitiveTypeConstraint,
    "PrimitiveType",
    "Primitive type",
    "core",
    primitive_type
);
crate::simple_constraint!(
    ComplexDataConstraint,
    "ComplexData",
    "Complex data",
    "core",
    complex_data
);
