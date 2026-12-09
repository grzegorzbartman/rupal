//! Rupal port of the Drupal core module `field_ui` for the bundles of node,
//! user, block_content and taxonomy_term (guide `docs/guides/modules/field_ui.md`).
//!
//! - [`pages`]: `FieldConfigListController::listing()` (Manage fields),
//!   `FieldStorageAddController::getFieldSelectionLinks()` (Add field),
//!   `EntityViewDisplayOverviewController::overview()` (Manage display).
//! - [`forms`]: `FieldStorageAddForm` (label, machine name, field type of a
//!   category; the choice goes to the private tempstore `field_ui`),
//!   `FieldConfigAddController` + `FieldConfigEditForm` with the
//!   `FieldStorageConfigEditForm` subform (new and existing fields),
//!   `FieldConfigDeleteForm`, `FieldStorageReuseForm`,
//!   `FieldStorageAddController::resetField()`.
//! - [`display`]: `EntityFormDisplayEditForm` and `EntityViewDisplayEditForm`
//!   (`EntityDisplayFormBase`: field rows with weight, region and plugin, the
//!   plugin settings forms of the multistep buttons, the custom display
//!   settings of the default form mode) and
//!   `EntityViewDisplayStatusController::toggleStatus()`.
//! - [`bundles`]: what the forms need to know about the bundles of the four
//!   entity types (labels, dependencies, display specs).
//!
//! Field storage, field and display config are written by
//! `rupal_field::crud` (with the dedicated table DDL).

rupal_hook::module!("field_ui");

pub mod bundles;
pub mod default_value;
pub mod display;
pub mod field_settings;
pub mod form_alter;
pub mod forms;
pub mod help;
pub mod lists;
pub mod modes;
pub mod pages;
pub mod plugin_settings;

use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "field_ui";

/// Registers `FieldUiThemeHooks::preprocessFormElementNewStorageType()`:
/// the radio variant of the add field form.
#[rupal_hook::hook(rupal_page::hooks::RenderSetup)]
pub fn render_setup(args: &mut rupal_page::hooks::RenderSetupArgs<'_>) {
    args.preprocess.register(
        "field_ui_preprocess_form_element__new_storage_type",
        |v, _| {
            let variant = match v.get("element") {
                Some(Value::Array(el)) => el.get("#variant").cloned().unwrap_or(Value::Null),
                _ => Value::Null,
            };
            v.insert("variant", variant);
        },
    );
}

pub(crate) fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

pub(crate) fn list(items: &[&str]) -> Value {
    rupal_form::php::list(items)
}

pub(crate) fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

pub(crate) fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

/// The bundle of a Field UI route of the standard profile's fieldable
/// entity types (`field_ui_base_route` of node, user, block_content,
/// taxonomy_term) and of media.
#[derive(Debug, Clone)]
pub struct Target {
    /// `entity_type_id` of the route.
    pub entity_type: String,
    /// The bundle entity type's route parameter (`None` for user).
    pub bundle_param: Option<&'static str>,
    /// The bundle.
    pub bundle: String,
    /// The path of the `field_ui_base_route` without the leading slash.
    pub base_path: String,
}

impl Target {
    /// The target of the current route.
    ///
    /// # Errors
    ///
    /// Another entity type (501), or a route without its bundle parameter.
    pub fn of(ctx: &PageContext) -> Result<Self, PageError> {
        let entity_type = ctx
            .request
            .route_default("entity_type_id")
            .unwrap_or("node");
        let param = Self::bundle_param_of(entity_type).ok_or_else(|| {
            PageError::NotImplemented(format!("field_ui: the pages of {entity_type} bundles"))
        })?;
        let bundle = match param {
            Some(p) => ctx
                .request
                .raw_parameter(p)
                .map(str::to_owned)
                .ok_or_else(|| setup(format!("no {p} parameter")))?,
            None => entity_type.to_owned(),
        };
        Self::new(entity_type, &bundle)
            .ok_or_else(|| PageError::NotImplemented(format!("field_ui: {entity_type}")))
    }

    /// The bundle parameter of an entity type's Field UI routes (`None`: not
    /// one of the four types; `Some(None)`: a type without bundle entities).
    fn bundle_param_of(entity_type: &str) -> Option<Option<&'static str>> {
        match entity_type {
            "node" => Some(Some("node_type")),
            "block_content" => Some(Some("block_content_type")),
            "taxonomy_term" => Some(Some("taxonomy_vocabulary")),
            "media" => Some(Some("media_type")),
            "user" => Some(None),
            _ => None,
        }
    }

    /// The target of a bundle of one of the four entity types.
    #[must_use]
    pub fn new(entity_type: &str, bundle: &str) -> Option<Self> {
        let param = Self::bundle_param_of(entity_type)?;
        let base_path = match entity_type {
            "node" => format!("admin/structure/types/manage/{bundle}"),
            "block_content" => format!("admin/structure/block-content/manage/{bundle}"),
            "taxonomy_term" => format!("admin/structure/taxonomy/manage/{bundle}/overview"),
            "media" => format!("admin/structure/media/manage/{bundle}"),
            _ => "admin/config/people/accounts".to_owned(),
        };
        Some(Self {
            entity_type: entity_type.to_owned(),
            bundle_param: param,
            base_path,
            bundle: bundle.to_owned(),
        })
    }

    /// The route parameters of the bundle plus `extra`.
    pub fn params<'a>(&'a self, extra: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
        let mut out: Vec<(&str, &str)> = self
            .bundle_param
            .map(|p| (p, self.bundle.as_str()))
            .into_iter()
            .collect();
        out.extend_from_slice(extra);
        out
    }

    /// `FieldUI::getRouteBundleParameter()` + `extra` as route parameters.
    pub fn param_array(&self, extra: &[(&str, &str)]) -> PhpArray {
        let mut p = PhpArray::new();
        for (k, v) in self.params(extra) {
            p.insert(k, Value::str(v));
        }
        p
    }

    /// A route of this entity type: `{prefix}{entity type}{suffix}`.
    pub fn route(&self, prefix: &str, suffix: &str) -> String {
        format!("{prefix}{}{suffix}", self.entity_type)
    }

    /// A route URL of this entity type with the bundle parameter.
    pub fn url(&self, prefix: &str, suffix: &str, extra: &[(&str, &str)]) -> rupal_routing::Url {
        route_url(&self.route(prefix, suffix), &self.params(extra))
    }
}

/// The site language.
pub(crate) fn langcode(ctx: &PageContext) -> String {
    ctx.config
        .string("system.site", &["default_langcode"])
        .unwrap_or_else(|| "en".into())
}

/// A route URL.
pub(crate) fn route_url(route: &str, params: &[(&str, &str)]) -> rupal_routing::Url {
    let mut p = PhpArray::new();
    for (k, v) in params {
        p.insert(*k, Value::str(v));
    }
    rupal_routing::Url::from_route(route, p, PhpArray::new())
}

/// `data-dialog-options` of a modal link (`Json::encode(['width' => ...])`).
pub(crate) fn dialog_options(width: Value) -> String {
    rupal_page::json::encode(&Value::Array(arr(&[("width", width)])))
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("field_ui", include_str!("../default_config/field_ui.yml"));

// `FieldUiHooks`: `hook_entity_bundle_create()` and the presave and delete
// hooks of view and form modes set the router rebuild needed.
inventory::submit! {
    rupal_page::hooks::RouterRebuildConfig {
        module: "field_ui",
        prefixes: rupal_page::hooks::BUNDLE_CONFIG_PREFIXES,
        needs: rupal_page::hooks::RouterRebuildConfig::created,
    }
}
inventory::submit! {
    rupal_page::hooks::RouterRebuildConfig {
        module: "field_ui",
        prefixes: &["core.entity_view_mode.", "core.entity_form_mode."],
        needs: rupal_page::hooks::RouterRebuildConfig::always,
    }
}
