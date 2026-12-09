//! What the Field UI forms need to know about a bundle of node, user,
//! block_content and taxonomy_term: the
//! bundle's label and config dependency, the base fields whose display is
//! configurable, the extra fields (`hook_entity_extra_field_info()`), and
//! the [`DisplaySpec`] of `EntityDisplayBase::init()`.

use rupal_field::crud::{self, BundleDependency, DisplayContext, DisplaySpec};
use rupal_field::entity_view::{ExtraField, FieldDisplayDefault};
use rupal_page::PageConfig;
use rupal_php_compat::Value;

use crate::{Target, arr};

/// A base field or extra field row of the display forms.
#[derive(Debug, Clone, Copy)]
pub struct BaseRow {
    /// The field name.
    pub name: &'static str,
    /// The label (`getLabel()`).
    pub label: &'static str,
    /// The field type.
    pub field_type: &'static str,
}

/// An extra field (`hook_entity_extra_field_info()`) with its label.
#[derive(Debug, Clone)]
pub struct Extra {
    /// Name, weight, visible.
    pub field: ExtraField,
    /// The label.
    pub label: &'static str,
}

/// Whether users may set their own time zone (`system.date`
/// `timezone.user.configurable`: user's `timezone` extra field).
#[must_use]
pub fn timezone_configurable(config: &PageConfig) -> bool {
    !matches!(
        config.value("system.date", &["timezone", "user", "configurable"]),
        Some(Value::Bool(false) | Value::Int(0)) | None
    )
}

fn opt(name: &str, configurable: bool, pairs: &[(&str, Value)]) -> FieldDisplayDefault {
    FieldDisplayDefault {
        name: name.to_owned(),
        configurable,
        options: arr(pairs),
    }
}

impl Target {
    /// `getBundleConfigDependency()`.
    #[must_use]
    pub fn bundle_dependency(&self) -> BundleDependency {
        match self.bundle_config_name() {
            Some(n) => BundleDependency::Config(n),
            None => BundleDependency::Module(self.entity_type.clone()),
        }
    }

    /// The config name of the bundle entity (`None` for user).
    #[must_use]
    pub fn bundle_config_name(&self) -> Option<String> {
        let prefix = match self.entity_type.as_str() {
            "node" => "node.type.",
            "block_content" => "block_content.type.",
            "taxonomy_term" => "taxonomy.vocabulary.",
            "media" => "media.type.",
            _ => return None,
        };
        Some(format!("{prefix}{}", self.bundle))
    }

    /// The bundle's label (`EntityTypeBundleInfo`).
    #[must_use]
    pub fn bundle_label(&self, config: &PageConfig) -> String {
        let key = match self.entity_type.as_str() {
            "block_content" | "media" => "label",
            "user" => return "User".to_owned(),
            _ => "name",
        };
        self.bundle_config_name()
            .and_then(|n| config.string(&n, &[key]))
            .unwrap_or_else(|| self.bundle.clone())
    }

    /// `strtolower()` of the bundle entity type's label, or "entity type"
    /// (`FieldConfigDeleteForm::submitForm()`).
    #[must_use]
    pub fn source_label(&self) -> &'static str {
        match self.entity_type.as_str() {
            "node" => "content type",
            "block_content" => "block type",
            "taxonomy_term" => "taxonomy vocabulary",
            "media" => "media type",
            _ => "entity type",
        }
    }

    /// The configurable fields of the bundle: `(name, type)` from the
    /// `field.field.<type>.<bundle>.*` config.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn config_fields(
        &self,
        conn: &rupal_database::Connection,
    ) -> Result<Vec<(String, String)>, crud::CrudError> {
        let mut out = Vec::new();
        let prefix = format!("field.field.{}.{}.", self.entity_type, self.bundle);
        for name in crud::list_config(conn, &prefix).await? {
            if let Some(data) = crud::read_config(conn, &name).await? {
                let s = |k: &str| data.get(k).map(rupal_form::php::to_str).unwrap_or_default();
                out.push((s("field_name"), s("field_type")));
            }
        }
        Ok(out)
    }

    /// The display spec of the bundle in a mode (`mode_config`: the mode's
    /// config entity of a mode other than `default`).
    #[must_use]
    pub fn display_spec(
        &self,
        context: DisplayContext,
        mode: &str,
        config_fields: Vec<(String, String)>,
        langcode: &str,
        timezone_configurable: bool,
    ) -> DisplaySpec {
        if self.entity_type == "node" {
            let mut spec = rupal_module_node::node_type::display_spec(
                context,
                &self.bundle,
                mode,
                config_fields,
                langcode,
            );
            spec.mode_config = self.mode_config(context, mode);
            return spec;
        }
        DisplaySpec {
            context,
            entity_type: self.entity_type.clone(),
            bundle: self.bundle.clone(),
            mode: mode.to_owned(),
            base_fields: base_field_defaults(&self.entity_type, context),
            extra: extra_fields(&self.entity_type, context, timezone_configurable)
                .into_iter()
                .map(|e| e.field)
                .collect(),
            config_fields,
            bundle_config: self.bundle_dependency(),
            langcode: langcode.to_owned(),
            mode_config: self.mode_config(context, mode),
        }
    }

    /// `EntityDisplayRebuilder::rebuildEntityTypeDisplays()` (field's
    /// `hook_field_config_insert()`): every stored view and form display of
    /// the bundle in a mode of the entity type is saved again, so a new field
    /// lands in their `hidden`.
    ///
    /// # Errors
    ///
    /// A config or database error.
    pub async fn rebuild_displays(
        &self,
        conn: &rupal_database::Connection,
        langcode: &str,
        timezone_configurable: bool,
    ) -> Result<(), crud::CrudError> {
        let fields = self.config_fields(conn).await?;
        for (context, kind) in [
            (DisplayContext::View, "view"),
            (DisplayContext::Form, "form"),
        ] {
            let prefix = format!("core.entity_{kind}_mode.{}.", self.entity_type);
            let mut modes = vec!["default".to_owned()];
            for name in crud::list_config(conn, &prefix).await? {
                modes.push(name.trim_start_matches(prefix.as_str()).to_owned());
            }
            for mode in modes {
                let name = format!(
                    "{}{}.{}.{mode}",
                    context.prefix(),
                    self.entity_type,
                    self.bundle
                );
                if crud::read_config(conn, &name).await?.is_none() {
                    continue;
                }
                let spec = self.display_spec(
                    context,
                    &mode,
                    fields.clone(),
                    langcode,
                    timezone_configurable,
                );
                crud::EntityDisplay::load(conn, spec)
                    .await?
                    .save(conn)
                    .await?;
            }
        }
        Ok(())
    }

    fn mode_config(&self, context: DisplayContext, mode: &str) -> Option<String> {
        (mode != "default").then(|| {
            let kind = match context {
                DisplayContext::Form => "form",
                DisplayContext::View => "view",
            };
            format!("core.entity_{kind}_mode.{}.{mode}", self.entity_type)
        })
    }
}

/// The base fields' display options of an entity type in a context
/// (`getDisplayOptions()`, `isDisplayConfigurable()`), as
/// `EntityDisplayBase::init()` reads them.
#[must_use]
pub fn base_field_defaults(entity_type: &str, context: DisplayContext) -> Vec<FieldDisplayDefault> {
    match (entity_type, context) {
        ("node", DisplayContext::Form) => rupal_module_node::node_type::form_display_base_fields(),
        ("node", DisplayContext::View) => rupal_module_node::node_type::view_display_base_fields(),
        ("user", DisplayContext::Form) => {
            vec![opt("langcode", false, &[("region", Value::str("hidden"))])]
        }
        // `created`: `['region' => 'hidden']`, configurable.
        ("user", DisplayContext::View) => {
            vec![opt("created", true, &[("region", Value::str("hidden"))])]
        }
        ("block_content", DisplayContext::Form) => {
            rupal_module_block_content::form::base_field_form_options()
        }
        ("taxonomy_term", DisplayContext::Form) => {
            rupal_module_taxonomy::term::term_base_field_form_options()
                .into_iter()
                .map(|mut d| {
                    d.configurable =
                        !matches!(d.name.as_str(), "langcode" | "revision_log_message");
                    // `Term::baseFieldDefinitions()` asks for `text_textfield`;
                    // the stored display keeps it (the widget manager falls
                    // back to `text_textarea` only when it renders).
                    if d.name == "description" {
                        d.options.insert("type", Value::str("text_textfield"));
                    }
                    d
                })
                .collect()
        }
        ("media", DisplayContext::Form) => {
            rupal_module_media::media_form::base_field_form_options()
        }
        ("media", DisplayContext::View) => ["uid", "thumbnail", "created"]
            .into_iter()
            .filter_map(|name| {
                rupal_module_media::view::base_display_options(name).map(|options| {
                    FieldDisplayDefault {
                        name: name.to_owned(),
                        configurable: true,
                        options,
                    }
                })
            })
            .collect(),
        ("taxonomy_term", DisplayContext::View) => vec![
            opt(
                "name",
                false,
                &[
                    ("label", Value::str("hidden")),
                    ("type", Value::str("string")),
                    ("weight", Value::Int(-5)),
                ],
            ),
            opt(
                "description",
                true,
                &[
                    ("label", Value::str("hidden")),
                    ("type", Value::str("text_default")),
                    ("weight", Value::Int(0)),
                ],
            ),
        ],
        _ => Vec::new(),
    }
}

/// The base fields whose display is configurable in a context, in
/// definition order: the rows of the display forms.
#[must_use]
pub fn base_rows(entity_type: &str, context: DisplayContext) -> Vec<BaseRow> {
    const fn r(name: &'static str, label: &'static str, field_type: &'static str) -> BaseRow {
        BaseRow {
            name,
            label,
            field_type,
        }
    }
    match (entity_type, context) {
        ("node", DisplayContext::Form) => vec![
            r("title", "Title", "string"),
            r("uid", "Authored by", "entity_reference"),
            r("created", "Authored on", "created"),
            r("path", "URL alias", "path"),
            r("status", "Published", "boolean"),
            r("promote", "Promoted", "boolean"),
            r("sticky", "Sticky at top of lists", "boolean"),
        ],
        ("user", DisplayContext::View) => vec![r("created", "Created", "created")],
        ("block_content", DisplayContext::Form) => vec![r("info", "Block description", "string")],
        ("taxonomy_term", DisplayContext::Form) => vec![
            r("status", "Published", "boolean"),
            r("name", "Name", "string"),
            r("description", "Description", "text_long"),
            r("path", "URL alias", "path"),
        ],
        ("taxonomy_term", DisplayContext::View) => {
            vec![r("description", "Description", "text_long")]
        }
        // Media::baseFieldDefinitions() in definition order: `status` and
        // `uid` (EditorialContentEntityBase, EntityOwnerTrait), `name`,
        // `thumbnail`, `created`, then `path` (path module).
        ("media", DisplayContext::Form) => vec![
            r("status", "Published", "boolean"),
            r("uid", "Authored by", "entity_reference"),
            r("name", "Name", "string"),
            r("created", "Authored on", "created"),
            r("path", "URL alias", "path"),
        ],
        ("media", DisplayContext::View) => vec![
            r("uid", "Authored by", "entity_reference"),
            r("name", "Name", "string"),
            r("thumbnail", "Thumbnail", "image"),
            r("created", "Authored on", "created"),
        ],
        _ => Vec::new(),
    }
}

/// `hook_entity_extra_field_info()` of the enabled modules for an entity
/// type (`form` or `display`), in hook order.
#[must_use]
pub fn extra_fields(
    entity_type: &str,
    context: DisplayContext,
    timezone_configurable: bool,
) -> Vec<Extra> {
    let e = |name: &str, label: &'static str, weight: i64, visible: bool| Extra {
        field: ExtraField {
            name: name.to_owned(),
            weight,
            visible,
        },
        label,
    };
    match (entity_type, context) {
        ("node", DisplayContext::View) => vec![e("links", "Links", 100, true)],
        ("user", DisplayContext::Form) => {
            let mut out = vec![
                e("account", "User name and password", -10, true),
                e("language", "Language settings", 0, true),
            ];
            if timezone_configurable {
                out.push(e("timezone", "Timezone", 6, true));
            }
            out
        }
        ("user", DisplayContext::View) => {
            vec![e("member_for", "Member for (deprecated)", 5, false)]
        }
        _ => Vec::new(),
    }
}
