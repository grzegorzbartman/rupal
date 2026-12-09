//! The plugins of the `link` module: widget `link_default`, formatters
//! `link` and `link_separate`, and the 5 constraints. The field type `link`
//! is registered on [`LinkItem`](crate::LinkItem) in `item.rs`.
//!
//! The plugin IDs and attribute fields match PHP Drupal
//! (`tests/fixtures/plugins.json`, test `plugins_parity.rs`).

use crate::formatter::{self, LinkFormatterSettings};
use crate::widget::{self, LinkWidgetSettings};
use rupal_entity::plugin::{
    Constraint, ConstraintDefinition, ConstraintPlugin, FieldFormatter, FieldFormatterDefinition,
    Formatter,
};
use rupal_field::widget::{FieldWidget, Widget, WidgetDefinition};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, PluginId, plugin};
use std::borrow::Cow;

fn config_error(id: &PluginId, message: String) -> PluginError {
    PluginError::Configuration {
        plugin_id: id.to_string(),
        message,
    }
}

/// PHP `(bool)` of a config value.
fn php_bool(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Int(n) => *n != 0,
        Value::Float(f) => *f != 0.0,
        Value::String(s) => !(s.is_empty() || s == b"0"),
        Value::Array(a) => !a.is_empty(),
        _ => true,
    }
}

/// A string setting (`getSetting()` used as a string).
fn php_string(value: &Value, key: &str, id: &PluginId) -> Result<String, PluginError> {
    match value {
        Value::Null => Ok(String::new()),
        Value::String(s) => String::from_utf8(s.clone())
            .map_err(|_| config_error(id, format!("setting {key:?} is not UTF-8"))),
        Value::Int(n) => Ok(n.to_string()),
        Value::Bool(b) => Ok(if *b { "1".to_owned() } else { String::new() }),
        _ => Err(config_error(
            id,
            format!("setting {key:?} must be a string"),
        )),
    }
}

/// `LinkFormatterSettings` from stored settings merged over `defaultSettings()`.
///
/// # Errors
///
/// A setting with a type that PHP would not accept either.
pub fn formatter_settings(
    settings: &PhpArray,
    id: &PluginId,
) -> Result<LinkFormatterSettings, PluginError> {
    let mut out = LinkFormatterSettings::default();
    if let Some(value) = settings.get("trim_length") {
        out.trim_length = match value {
            Value::Null => None,
            Value::Int(n) => Some(usize::try_from(*n).unwrap_or(0)),
            Value::String(s) if s.is_empty() => None,
            Value::String(s) => Some(
                std::str::from_utf8(s)
                    .ok()
                    .and_then(|s| s.trim().parse().ok())
                    .ok_or_else(|| config_error(id, "trim_length is not a number".to_owned()))?,
            ),
            _ => {
                return Err(config_error(
                    id,
                    "trim_length must be an integer".to_owned(),
                ));
            }
        };
    }
    if let Some(value) = settings.get("url_only") {
        out.url_only = php_bool(value);
    }
    if let Some(value) = settings.get("url_plain") {
        out.url_plain = php_bool(value);
    }
    if let Some(value) = settings.get("rel") {
        out.rel = php_string(value, "rel", id)?;
    }
    if let Some(value) = settings.get("target") {
        out.target = php_string(value, "target", id)?;
    }
    Ok(out)
}

/// The `link_default` widget (`LinkWidget`).
#[plugin(FieldWidget, id = "link_default", definition = WidgetDefinition {
    label: Cow::Borrowed("Link"),
    field_types: &["link"],
    class: crate::widget_form::CLASS,
    behavior: Some(&crate::widget_form::LinkWidgetBehavior),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkWidget {
    /// The settings.
    pub settings: LinkWidgetSettings,
}

impl CreatePlugin<FieldWidget> for LinkWidget {
    fn create(args: CreateArgs<'_, FieldWidget>) -> Result<Self, PluginError> {
        let s = &args.configuration.settings;
        let get = |key: &str| {
            s.get(key)
                .map_or(Ok(String::new()), |v| php_string(v, key, args.plugin_id))
        };
        Ok(Self {
            settings: LinkWidgetSettings {
                placeholder_url: get("placeholder_url")?,
                placeholder_title: get("placeholder_title")?,
            },
        })
    }
}

impl Widget for LinkWidget {
    fn settings_summary(&self) -> Vec<String> {
        widget::settings_summary(&self.settings)
    }
}

fn create_formatter(
    args: &CreateArgs<'_, FieldFormatter>,
) -> Result<LinkFormatterSettings, PluginError> {
    formatter_settings(&args.configuration.settings, args.plugin_id)
}

/// The `link` formatter (`LinkFormatter`).
#[plugin(FieldFormatter, id = "link", definition = FieldFormatterDefinition {
    label: Cow::Borrowed("Link"),
    field_types: &["link"],
    ..FieldFormatterDefinition::DEFAULT
})]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkFormatter {
    /// The settings.
    pub settings: LinkFormatterSettings,
}

impl CreatePlugin<FieldFormatter> for LinkFormatter {
    fn create(args: CreateArgs<'_, FieldFormatter>) -> Result<Self, PluginError> {
        Ok(Self {
            settings: create_formatter(&args)?,
        })
    }
}

impl Formatter for LinkFormatter {
    fn settings_summary(&self) -> Vec<String> {
        formatter::settings_summary("link", &self.settings)
    }
}

/// The `link_separate` formatter (`LinkSeparateFormatter`).
#[plugin(FieldFormatter, id = "link_separate", definition = FieldFormatterDefinition {
    label: Cow::Borrowed("Separate link text and URL"),
    field_types: &["link"],
    ..FieldFormatterDefinition::DEFAULT
})]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkSeparateFormatter {
    /// The settings.
    pub settings: LinkFormatterSettings,
}

impl CreatePlugin<FieldFormatter> for LinkSeparateFormatter {
    fn create(args: CreateArgs<'_, FieldFormatter>) -> Result<Self, PluginError> {
        Ok(Self {
            settings: create_formatter(&args)?,
        })
    }
}

impl Formatter for LinkSeparateFormatter {
    fn settings_summary(&self) -> Vec<String> {
        formatter::settings_summary("link_separate", &self.settings)
    }
}

/// A constraint with message options (Symfony: public message properties
/// that `$options` can override).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkConstraint {
    messages: Vec<(&'static str, String)>,
}

impl LinkConstraint {
    fn create(
        args: &CreateArgs<'_, Constraint>,
        defaults: &[(&'static str, &'static str)],
    ) -> Result<Self, PluginError> {
        let mut messages = Vec::with_capacity(defaults.len());
        for (name, default) in defaults {
            let message = match args.configuration.get(*name) {
                Some(value) => php_string(value, name, args.plugin_id)?,
                None => (*default).to_owned(),
            };
            messages.push((*name, message));
        }
        for (key, _) in args.configuration.iter() {
            let key = String::from_utf8_lossy(&key.to_php_string()).into_owned();
            if !defaults.iter().any(|(name, _)| *name == key) {
                // Symfony `InvalidOptionsException`.
                return Err(config_error(
                    args.plugin_id,
                    format!("the option {key:?} does not exist"),
                ));
            }
        }
        Ok(Self { messages })
    }
}

impl ConstraintPlugin for LinkConstraint {
    fn messages(&self) -> Vec<(&'static str, &str)> {
        self.messages
            .iter()
            .map(|(n, m)| (*n, m.as_str()))
            .collect()
    }
}

macro_rules! link_constraint {
    ($ty:ident, $id:literal, $label:literal, [$(($name:literal, $message:literal)),+ $(,)?]) => {
        #[doc = concat!("The `", $id, "` constraint (`", $id, "Constraint`).")]
        #[plugin(Constraint, id = $id, definition = ConstraintDefinition {
            label: Cow::Borrowed($label),
            types: &[],
        })]
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct $ty(pub LinkConstraint);

        impl CreatePlugin<Constraint> for $ty {
            fn create(args: CreateArgs<'_, Constraint>) -> Result<Self, PluginError> {
                LinkConstraint::create(&args, &[$(($name, $message)),+]).map(Self)
            }
        }

        impl ConstraintPlugin for $ty {
            fn messages(&self) -> Vec<(&'static str, &str)> {
                self.0.messages()
            }
        }
    };
}

link_constraint!(
    LinkTypeConstraint,
    "LinkType",
    "Link data valid for link type.",
    [
        ("invalidMessage", "The URL '@uri' is invalid."),
        (
            "onlyInternalMessage",
            "The URL '@uri' is external, but the @field-label field only supports internal paths."
        ),
        (
            "onlyExternalMessage",
            "The URL '@uri' is internal, but the @field-label field only supports external URLs."
        ),
    ]
);

link_constraint!(
    LinkAccessConstraint,
    "LinkAccess",
    "Link URI can be accessed by the user.",
    [("message", "The URL '@uri' is inaccessible."),]
);

link_constraint!(
    LinkExternalProtocolsConstraint,
    "LinkExternalProtocols",
    "No dangerous external protocols",
    [("message", "The URL '@uri' has an invalid protocol."),]
);

link_constraint!(
    LinkNotExistingInternalConstraint,
    "LinkNotExistingInternal",
    "No broken internal links",
    [
        ("notFoundMessage", "The URL '@uri' doesn't exist."),
        (
            "invalidParameterMessage",
            "The URL '@uri' has an invalid parameter."
        ),
        (
            "missingParameterMessage",
            "The URL '@uri' is missing a required parameter."
        ),
    ]
);

link_constraint!(
    LinkTitleRequiredConstraint,
    "LinkTitleRequired",
    "A link title was entered if a URL was entered.",
    [(
        "message",
        "The Link text field is required if there is URL input."
    ),]
);
