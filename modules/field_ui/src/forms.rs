//! The Field UI forms of a field: `FieldStorageAddForm`,
//! `FieldConfigEditForm` (with the `FieldStorageConfigEditForm` subform; new
//! fields through `FieldConfigAddController`) and `FieldConfigDeleteForm`.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_field::crud::{self, DisplayContext, EntityDisplay};
use rupal_form::php::{self, set, t as tr};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use serde_json::{Value as Json, json};

use crate::bundles::timezone_configurable;
use crate::{Target, arr, dialog_options, field_settings, form_err, langcode, list, setup};

const FIELD_PREFIX: &str = "field_";

/// The form state keys of the values that the settings validation computes
/// (`setValueForElement()` of PHP's `#element_validate` callbacks).
const VALIDATED_ALLOWED_VALUES: &str = "field_ui_allowed_values";
const VALIDATED_EXTENSIONS: &str = "field_ui_file_extensions";
const VALIDATED_MAX_RESOLUTION: &str = "field_ui_max_resolution";
const VALIDATED_MIN_RESOLUTION: &str = "field_ui_min_resolution";

/// The private tempstore `field_ui` of the current user.
pub(crate) fn tempstore(services: &RequestServices, uid: u64) -> rupal_keyvalue::PrivateTempStore {
    let factory = rupal_keyvalue::TempStoreFactory::new(
        Arc::new(rupal_keyvalue::DatabaseExpirableFactory::new(
            Arc::clone(&services.conn),
            Arc::clone(&services.time),
        )),
        Arc::new(rupal_keyvalue::DatabaseLockBackend::new(
            Arc::clone(&services.conn),
            Arc::clone(&services.time),
        )),
        Arc::clone(&services.time),
        None,
    );
    factory.private(
        "field_ui",
        rupal_keyvalue::CurrentUser { uid },
        Arc::clone(&services.session) as Arc<dyn rupal_keyvalue::TempStoreSession>,
    )
}

/// A form error as the page's error: an unported part answers 501.
fn form_page_error(e: rupal_form::FormError) -> PageError {
    match e {
        rupal_form::FormError::NotImplemented(m) => PageError::NotImplemented(m),
        e => PageError::Setup(format!("form: {e}")),
    }
}

pub(crate) async fn run(
    form: &dyn FormInterface,
    fctx: FormContext,
) -> Result<ControllerResponse, PageError> {
    let mut builder = rupal_form::FormBuilder::new(fctx);
    match builder
        .get_form(form, Vec::new())
        .await
        .map_err(form_page_error)?
    {
        rupal_form::BuildResult::Form(f) => {
            let title = php::get(&f, "#title").cloned();
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: rupal_render::Element::from_php(&f)?,
                title,
                parameters: Vec::new(),
            })))
        }
        rupal_form::BuildResult::Response(r) => Ok(match r.location {
            Some(location) => ControllerResponse::Redirect {
                status: r.status,
                location,
            },
            None => ControllerResponse::Response {
                status: r.status,
                body: r.content,
            },
        }),
    }
}

/// `FieldConfigEditForm` with its AJAX requests: a changed input of the
/// storage subform triggers `field_storage_submit` (`addAjaxCallbacks()`,
/// wrapper `field-combined`): the rebuilt form replaces the wrapper.
async fn run_storage_ajax(
    form: &dyn FormInterface,
    fctx: FormContext,
) -> Result<ControllerResponse, PageError> {
    if !rupal_form::ajax::is_ajax_form_request(&fctx.request) {
        return run(form, fctx).await;
    }
    let mut builder = rupal_form::FormBuilder::new(fctx);
    let mut state = FormState::new();
    state
        .build_info
        .insert("args", Value::Array(PhpArray::new()));
    let built = match builder
        .build_form_ajax(form, &mut state)
        .await
        .map_err(form_page_error)?
    {
        rupal_form::AjaxBuildResult::Ajax(b) => b,
        rupal_form::AjaxBuildResult::Build(rupal_form::BuildResult::Response(r)) => {
            return Ok(match r.location {
                Some(location) => ControllerResponse::Redirect {
                    status: r.status,
                    location,
                },
                None => ControllerResponse::Response {
                    status: r.status,
                    body: r.content,
                },
            });
        }
        rupal_form::AjaxBuildResult::Build(rupal_form::BuildResult::Form(f)) => f,
    };
    let mut response = rupal_render::ajax::AjaxResponse::new();
    response.add_insert_element(
        rupal_render::ajax::InsertMethod::ReplaceWith,
        Some("#field-combined"),
        rupal_render::Element::from_php(&built)?,
    );
    let old = php::str_of(&built, "#build_id_old");
    let new = php::str_of(&built, "#build_id");
    if built.contains_key("#build_id_old") && old != new {
        response.add_command(
            rupal_render::ajax::AjaxCommand::UpdateBuildId { old, new },
            true,
        );
    }
    Ok(ControllerResponse::Ajax(Box::new(response)))
}

/// `FieldStorageAddForm` for a bundle.
#[derive(Clone)]
pub struct StorageAddForm {
    target: Target,
    selected: String,
    group: bool,
    /// The field types of the category (`buildGroupForm()`): id, label,
    /// description lines.
    types: Vec<(String, String, Value, i64)>,
    existing: Vec<String>,
    services: RequestServices,
    uid: u64,
}

impl std::fmt::Debug for StorageAddForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StorageAddForm")
    }
}

#[async_trait]
impl FormInterface for StorageAddForm {
    fn form_id(&self) -> String {
        "field_ui_field_storage_add_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        set(
            &mut form,
            "actions",
            Value::Array(arr(&[("#type", Value::str("actions"))])),
        );
        set(
            &mut form,
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", tr("Label", &[])),
                ("#size", Value::Int(30)),
                ("#required", Value::Bool(true)),
                ("#maxlength", Value::Int(255)),
                ("#weight", Value::Int(-20)),
            ])),
        );
        set(
            &mut form,
            "field_name",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                ("#field_prefix", Value::str(FIELD_PREFIX)),
                ("#size", Value::Int(15)),
                (
                    "#description",
                    tr(
                        "A unique machine-readable name containing letters, numbers, and underscores.",
                        &[],
                    ),
                ),
                ("#maxlength", Value::Int(26)),
                (
                    "#machine_name",
                    Value::Array(arr(&[
                        ("source", list(&["label"])),
                        ("exists", Value::str("::fieldNameExists")),
                    ])),
                ),
                ("#required", Value::Bool(true)),
            ])),
        );
        let mut wrapper = arr(&[
            (
                "#prefix",
                Value::str("<div class=\"field-options-wrapper\">"),
            ),
            ("#suffix", Value::str("</div>")),
        ]);
        if self.group {
            // FieldStorageAddForm::buildGroupForm(): a label and one radio
            // per field type of the category (`form_element__new_storage_type`).
            wrapper.insert(
                "label",
                Value::Array(arr(&[
                    ("#type", Value::str("label")),
                    ("#title", tr("Choose a field type", &[])),
                    ("#required", Value::Bool(true)),
                ])),
            );
            let posted = php::get(&ctx.request.post, "field_options_wrapper").map(php::to_str);
            let mut fields = arr(&[
                ("#type", Value::str("container")),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["group-field-options"]))])),
                ),
            ]);
            for (id, label, description, weight) in &self.types {
                let (title, weight) = if id == "entity_reference" {
                    (tr("Other", &[]), 10)
                } else {
                    (Value::str(label), *weight)
                };
                let radio = arr(&[
                    ("#type", Value::str("radio")),
                    ("#theme_wrappers", list(&["form_element__new_storage_type"])),
                    ("#title", title),
                    ("#description", description.clone()),
                    ("#id", Value::str(&rupal_component::html::get_class(id))),
                    ("#weight", Value::Int(weight)),
                    ("#parents", list(&["field_options_wrapper"])),
                    (
                        "#attributes",
                        Value::Array(arr(&[
                            ("class", list(&["field-option-radio"])),
                            ("data-once", Value::str("field-click-to-select")),
                            (
                                "checked",
                                Value::Bool(posted.as_deref() == Some(id.as_str())),
                            ),
                        ])),
                    ),
                    (
                        "#wrapper_attributes",
                        Value::Array(arr(&[(
                            "class",
                            list(&["js-click-to-select", "subfield-option"]),
                        )])),
                    ),
                    ("#variant", Value::str("field-suboption")),
                    ("#return_value", Value::str(id)),
                ]);
                fields.insert(id.as_str(), Value::Array(radio));
            }
            wrapper.insert("fields", Value::Array(fields));
        }
        set(&mut form, "field_options_wrapper", Value::Array(wrapper));
        let back = self
            .target
            .url("field_ui.field_storage_config_add_", "", &[]);
        let actions = php::arr_mut(&mut form, "actions");
        actions.insert(
            "previous",
            Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", tr("Change field type", &[])),
                ("#url", rupal_theme::values::url_value(&back)),
                (
                    "#attributes",
                    Value::Array(arr(&[
                        ("class", list(&["button", "use-ajax"])),
                        ("data-dialog-type", Value::str("modal")),
                        (
                            "data-dialog-options",
                            Value::str(&dialog_options(Value::str("1100"))),
                        ),
                    ])),
                ),
            ])),
        );
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", tr("Continue", &[])),
                ("#submit", list(&["::submitForm"])),
                (
                    "#attributes",
                    Value::Array(arr(&[
                        ("class", list(&["button", "button--primary"])),
                        ("data-dialog-type", Value::str("modal")),
                        (
                            "data-dialog-options",
                            Value::str(&dialog_options(Value::str("1100"))),
                        ),
                    ])),
                ),
            ])),
        );
        set(
            &mut form,
            "translatable",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", Value::Bool(true)),
            ])),
        );
        set(
            &mut form,
            "#prefix",
            Value::str("<div id=\"field-storage-subfield\">"),
        );
        set(&mut form, "#suffix", Value::str("</div>"));
        set(
            &mut form,
            "#attached",
            Value::Array(arr(&[(
                "library",
                list(&[
                    "field_ui/drupal.field_ui",
                    "field_ui/drupal.field_ui.manage_fields",
                    rupal_template::library_map::core::DRUPAL_DIALOG_AJAX,
                ]),
            )])),
        );
        Ok(form)
    }

    async fn validate_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let value =
            |state: &FormState, k: &str| state.get_value(k).map(php::to_str).unwrap_or_default();
        let field_type = if self.group {
            value(state, "field_options_wrapper")
        } else {
            self.selected.clone()
        };
        if field_type.is_empty() {
            state.set_error_by_name(
                "field_options_wrapper",
                tr("You need to select a field type.", &[]),
            )?;
        }
        let label = value(state, "label");
        if label.is_empty() {
            state.set_error_by_name("label", tr("Label field is required.", &[]))?;
        }
        let name = value(state, "field_name");
        if name.is_empty() {
            state
                .set_error_by_name("label", tr("Machine-readable name field is required.", &[]))?;
            return Ok(());
        }
        let full = format!("{FIELD_PREFIX}{name}");
        if self.existing.contains(&full) {
            let el = php::arr(form, "field_name");
            state.set_error(
                &el,
                tr(
                    "The machine-readable name is already in use. It must be unique.",
                    &[],
                ),
            )?;
            return Ok(());
        }
        let el = php::arr(form, "field_name");
        state.set_value_for_element(&el, Value::str(&full));
        if !field_type.is_empty() && !label.is_empty() {
            // setTempStore(): what the field settings form needs; a
            // preconfigured option (`field_ui:entity_reference:node`) is its
            // field type with the preset storage settings.
            let (field_type, settings) = match field_type.strip_prefix("field_ui:") {
                Some(rest) => {
                    let (t, target) = rest.split_once(':').unwrap_or((rest, ""));
                    (t.to_owned(), json!({"target_type": target}))
                }
                None => (field_type.clone(), json!({})),
            };
            let et = &self.target.entity_type;
            tempstore(&self.services, self.uid)
                .set(
                    &format!("{et}:{full}"),
                    json!({
                        "field_storage": {"entity_type": et, "field_name": full, "type": field_type, "translatable": true, "settings": settings},
                        "field_config_values": {"field_name": full, "entity_type": et, "bundle": self.target.bundle, "label": label, "translatable": false},
                        "default_options": {},
                    }),
                )
                .await
                .map_err(form_err)?;
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let name = state
            .get_value("field_name")
            .map(php::to_str)
            .unwrap_or_default();
        let params = self.target.param_array(&[
            ("entity_type", self.target.entity_type.as_str()),
            ("field_name", &name),
        ]);
        state.set_redirect(&self.target.route("field_ui.field_add_", ""), params);
        Ok(())
    }

    async fn call_method(
        &self,
        name: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match name {
            "submitForm" => self.submit_form(form, state, ctx).await,
            "validateForm" => self.validate_form(form, state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(other.to_owned())),
        }
    }
}

/// `\Drupal\field_ui\Form\FieldStorageAddForm` (`field_ui.field_storage_config_add_sub_node`).
#[plugin(Controller, id = "Drupal\\field_ui\\Form\\FieldStorageAddForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\field_ui\\Form\\FieldStorageAddForm"),
})]
#[derive(Debug)]
pub struct StorageAddController;

impl CreatePlugin<Controller> for StorageAddController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for StorageAddController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented("needs the request".into()))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let target = Target::of(ctx)?;
            let selected = ctx
                .request
                .raw_parameter("selected_field_type")
                .unwrap_or_default()
                .to_owned();
            let group = ctx
                .request
                .raw_parameter("display_as_group")
                .unwrap_or_default()
                .contains("true");
            let mut types: Vec<(String, String, Value, i64)> = crate::pages::ui_field_types(ctx)
                .into_iter()
                .filter(|t| t.category == selected)
                .map(|t| {
                    (
                        t.id.to_owned(),
                        t.label.to_owned(),
                        crate::pages::description_value(t),
                        rupal_entity::field_type::field_type(t.id)
                            .map_or(0, |f| i64::from(f.weight)),
                    )
                })
                .collect();
            // EntityReferenceItem::getPreconfiguredOptions(): the common
            // reference targets (`field_ui:entity_reference:<type>`), in
            // the label order of getGroupedDefinitions().
            if let Some(weight) = types
                .iter()
                .find(|(id, _, _, _)| id == "entity_reference")
                .map(|(_, _, _, w)| *w)
            {
                for (target, label, singular, module) in [
                    ("node", "Content", "content item", "node"),
                    ("media", "Media", "media item", "media"),
                    (
                        "taxonomy_term",
                        "Taxonomy term",
                        "taxonomy term",
                        "taxonomy",
                    ),
                    ("user", "User", "user", "user"),
                ] {
                    if ctx.modules.iter().any(|m| m == module) {
                        types.push((
                            format!("field_ui:entity_reference:{target}"),
                            label.to_owned(),
                            tr(
                                "A reference to a(n) @item",
                                &[("@item", Value::str(singular))],
                            ),
                            weight,
                        ));
                    }
                }
                types.sort_by(|a, b| {
                    let label = |t: &(String, String, Value, i64)| {
                        if t.0 == "entity_reference" {
                            "Entity reference".to_owned()
                        } else {
                            t.1.clone()
                        }
                    };
                    label(a).cmp(&label(b))
                });
            }
            // uasort(sortByWeightProperty): stable by weight.
            types.sort_by_key(|(id, _, _, w)| if id == "entity_reference" { 10 } else { *w });
            let prefix = format!("field.storage.{}.", target.entity_type);
            let existing: Vec<String> = ctx
                .config
                .with_prefix(&prefix)
                .map(|(n, _)| n.trim_start_matches(prefix.as_str()).to_owned())
                .collect();
            let mut fctx = rupal_page::form::form_context(ctx, request);
            // FieldStorageAddForm::fieldNameExists(): with the prefix.
            let names = existing.clone();
            let mut callbacks = (*fctx.callbacks).clone();
            callbacks.exists("::fieldNameExists", move |v| {
                names.iter().any(|e| *e == format!("{FIELD_PREFIX}{v}"))
            });
            fctx.callbacks = Arc::new(callbacks);
            let form = StorageAddForm {
                target,
                selected,
                group,
                types,
                existing,
                services: request.services.clone(),
                uid: ctx.account.uid,
            };
            run(&form, fctx).await
        })
    }
}

/// `FieldConfigEditForm` (+ the field storage subform).
#[derive(Clone)]
pub struct FieldEditForm {
    target: Target,
    bundle_label: String,
    /// `timezone.user.configurable` (user's `timezone` extra field).
    timezone: bool,
    /// The field storage values (a new storage: not saved yet).
    storage: PhpArray,
    /// The field values.
    field: PhpArray,
    is_new: bool,
    services: RequestServices,
    langcode: String,
    uid: u64,
    /// The enabled text formats by weight (`filter_formats()`): (id, name).
    formats: Vec<(String, String)>,
    /// What the storage and field settings forms read.
    facts: field_settings::SettingsFacts,
    /// The widget of the default value form (`defaultValueWidget()`).
    default_widget: Option<crate::default_value::DefaultWidget>,
}

/// `FieldHooks::fieldConfigCreate()`: the selection handler of a reference
/// field is the derivative of its target type (`default:node`).
fn reference_handler(field: &mut PhpArray, storage: &PhpArray) {
    if !matches!(
        php::str_of(storage, "type").as_str(),
        "entity_reference" | "file" | "image"
    ) {
        return;
    }
    let target = php::str_of(&php::arr(storage, "settings"), "target_type");
    let settings = php::arr_mut(field, "settings");
    let handler = php::str_of(settings, "handler");
    if !target.is_empty() && (handler.is_empty() || handler == "default") {
        settings.insert("handler", Value::str(&format!("default:{target}")));
    }
}

/// The `default_image` of an image field as the form posts it without an
/// upload (`ImageItem::validateDefaultImageForm()`: the `uuid` is `''`).
fn posted_default_image(current: &PhpArray) -> PhpArray {
    let mut image = current.clone();
    if matches!(image.get("uuid"), None | Some(Value::Null)) {
        image.insert("uuid", Value::str(""));
    }
    image
}

/// The entity types of the target type select (`getEntityTypeLabels(TRUE)`
/// of the standard profile's modules): `(group, id, label, provider)`.
const ENTITY_TYPE_LABELS: &[(&str, &str, &str, &str)] = &[
    ("Content", "node", "Content", "node"),
    ("Content", "block_content", "Content block", "block_content"),
    ("Content", "comment", "Comment", "comment"),
    (
        "Content",
        "menu_link_content",
        "Custom menu link",
        "menu_link_content",
    ),
    ("Content", "file", "File", "file"),
    ("Content", "media", "Media", "media"),
    ("Content", "taxonomy_term", "Taxonomy term", "taxonomy"),
    ("Content", "path_alias", "URL alias", "path_alias"),
    ("Content", "user", "User", "user"),
    ("Configuration", "action", "Action", "system"),
    (
        "Configuration",
        "base_field_override",
        "Base field override",
        "core",
    ),
    ("Configuration", "block", "Block", "block"),
    (
        "Configuration",
        "block_content_type",
        "Block type",
        "block_content",
    ),
    ("Configuration", "comment_type", "Comment type", "comment"),
    ("Configuration", "node_type", "Content type", "node"),
    ("Configuration", "date_format", "Date format", "core"),
    ("Configuration", "design_token", "Design token", "core"),
    (
        "Configuration",
        "entity_form_display",
        "Entity form display",
        "core",
    ),
    (
        "Configuration",
        "entity_view_display",
        "Entity view display",
        "core",
    ),
    ("Configuration", "field_config", "Field", "field"),
    (
        "Configuration",
        "field_storage_config",
        "Field storage",
        "field",
    ),
    ("Configuration", "entity_form_mode", "Form mode", "core"),
    ("Configuration", "image_style", "Image style", "image"),
    (
        "Configuration",
        "configurable_language",
        "Language",
        "language",
    ),
    ("Configuration", "media_type", "Media type", "media"),
    ("Configuration", "menu", "Menu", "system"),
    ("Configuration", "user_role", "Role", "user"),
    (
        "Configuration",
        "taxonomy_vocabulary",
        "Taxonomy vocabulary",
        "taxonomy",
    ),
    ("Configuration", "editor", "Text editor", "editor"),
    ("Configuration", "filter_format", "Text format", "filter"),
    ("Configuration", "view", "View", "views"),
    ("Configuration", "entity_view_mode", "View mode", "core"),
    ("Configuration", "workflow", "Workflow", "workflows"),
];

/// The bundle entity type of a reference target: `(config prefix, label
/// key, bundle label)`.
fn target_bundles_of(target_type: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match target_type {
        "node" => ("node.type.", "name", "Content type"),
        "taxonomy_term" => ("taxonomy.vocabulary.", "name", "Vocabulary"),
        "block_content" => ("block_content.type.", "label", "Block type"),
        "media" => ("media.type.", "label", "Media type"),
        "comment" => ("comment.type.", "label", "Comment type"),
        _ => return None,
    })
}

/// What the storage and field settings forms read about the site.
async fn settings_facts(
    ctx: &PageContext,
    req: &ControllerRequest,
    storage: &PhpArray,
    stored: bool,
) -> Result<field_settings::SettingsFacts, PageError> {
    let modules = |m: &str| m == "core" || ctx.modules.iter().any(|x| x == m);
    let mut entity_types: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for group in ["Content", "Configuration"] {
        let mut list: Vec<(String, String)> = ENTITY_TYPE_LABELS
            .iter()
            .filter(|(g, _, _, p)| *g == group && modules(p))
            .map(|(_, id, label, _)| ((*id).to_owned(), (*label).to_owned()))
            .collect();
        list.sort_by(|a, b| a.1.cmp(&b.1));
        entity_types.push((group.to_owned(), list));
    }
    let settings = php::arr(storage, "settings");
    let target = php::str_of(&settings, "target_type");
    let (bundle_label, bundles) = match target_bundles_of(&target) {
        Some((prefix, key, label)) => {
            let mut b: Vec<(String, String)> = ctx
                .config
                .with_prefix(prefix)
                .map(|(n, d)| (n.trim_start_matches(prefix).to_owned(), php::str_of(d, key)))
                .collect();
            // natsort().
            b.sort_by(|x, y| natural_cmp(&x.1, &y.1));
            (label.to_owned(), b)
        }
        None => (String::new(), Vec::new()),
    };
    // "Sort by": the fields of each bundle (the selected ones are shown).
    let mut sort_fields: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let all: Vec<String> = if bundle_label.is_empty() {
        vec![target.clone()]
    } else {
        bundles.iter().map(|(b, _)| b.clone()).collect()
    };
    if !target.is_empty() {
        let objects: Vec<(&str, &PhpArray)> = rupal_field::definitions::CONFIG_PREFIXES
            .iter()
            .flat_map(|p| ctx.config.with_prefix(p))
            .map(|(n, d)| (n.as_str(), d))
            .collect();
        let set =
            rupal_field::definitions::FieldConfigSet::from_config(objects).unwrap_or_default();
        for bundle in &all {
            let mut fields: Vec<(String, String)> = Vec::new();
            let defs = rupal_field::definitions::field_definitions(&target, bundle, &set)
                .unwrap_or_default();
            for def in defs.iter().filter(|d| !d.computed) {
                let label = def.label.clone().unwrap_or_else(|| def.name.clone());
                let columns: Vec<String> = def
                    .storage
                    .schema
                    .as_ref()
                    .map(|s| {
                        php::arr(s, "columns")
                            .iter()
                            .map(|(k, _)| php::key_str(k))
                            .collect()
                    })
                    .unwrap_or_default();
                if columns.len() > 1 {
                    for c in columns {
                        fields.push((format!("{}.{c}", def.name), format!("{label} ({c})")));
                    }
                } else {
                    fields.push((def.name.clone(), label));
                }
            }
            sort_fields.push((bundle.clone(), fields));
        }
    }
    let mut roles: Vec<(String, String, i64)> = ctx
        .config
        .with_prefix("user.role.")
        .map(|(n, d)| {
            (
                n.trim_start_matches("user.role.").to_owned(),
                php::str_of(d, "label"),
                d.get("weight").and_then(Value::as_int).unwrap_or(0),
            )
        })
        .filter(|(id, _, _)| id != "anonymous" && id != "authenticated")
        .collect();
    roles.sort_by_key(|(_, _, w)| *w);
    let site = &req.services.settings;
    let mut schemes = vec![("public".to_owned(), "Public files".to_owned())];
    if site.file_private_path.is_some() {
        schemes.push(("private".to_owned(), "Private files".to_owned()));
    }
    let has_data = stored
        && crud::has_data(&req.services.conn, storage)
            .await
            .map_err(setup)?;
    #[allow(clippy::cast_precision_loss)]
    let upload_max = rupal_file::upload::format_size(site.upload_limits.upload_max_size() as f64);
    let in_use = if stored && field_settings::is_list(&php::str_of(storage, "type")) {
        crud::list_values_in_use(&req.services.conn, storage)
            .await
            .map_err(setup)?
    } else {
        Vec::new()
    };
    Ok(field_settings::SettingsFacts {
        has_data,
        entity_types,
        bundle_label,
        bundles,
        sort_fields,
        roles: roles.into_iter().map(|(i, l, _)| (i, l)).collect(),
        views: ctx.modules.iter().any(|m| m == "views"),
        schemes,
        upload_max,
        in_use,
    })
}

/// `strnatcmp()` of two labels (digit runs compared as numbers).
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(c) = x.peek().copied().filter(char::is_ascii_digit) {
                    n.push(c);
                    x.next();
                }
                let mut m = String::new();
                while let Some(d) = y.peek().copied().filter(char::is_ascii_digit) {
                    m.push(d);
                    y.next();
                }
                let o = n.len().cmp(&m.len()).then_with(|| n.cmp(&m));
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

/// `filter_formats()`: the enabled text formats by weight, then name.
fn text_formats(ctx: &PageContext) -> Vec<(String, String)> {
    let mut out: Vec<(String, String, i64)> = ctx
        .config
        .with_prefix("filter.format.")
        .filter(|(_, d)| !matches!(d.get("status"), Some(Value::Bool(false))))
        .map(|(n, d)| {
            (
                n.trim_start_matches("filter.format.").to_owned(),
                php::str_of(d, "name"),
                d.get("weight").and_then(Value::as_int).unwrap_or(0),
            )
        })
        .collect();
    out.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.1.cmp(&b.1)));
    out.into_iter().map(|(i, n, _)| (i, n)).collect()
}

/// `addAjaxCallbacks()`: every input element of the storage subform
/// triggers `field_storage_submit` on change.
fn add_ajax_callbacks(form: &mut PhpArray, info: &rupal_render::ElementInfoManager) {
    if let Some(t) = form.get("#type").map(php::to_str)
        && form.get("#ajax").is_none()
    {
        let ti = info.get_info(&t);
        if php::truthy(&ti, "#input") && !php::truthy(&ti, "#is_button") {
            form.insert(
                "#ajax",
                Value::Array(arr(&[
                    (
                        "trigger_as",
                        Value::Array(arr(&[("name", Value::str("field_storage_submit"))])),
                    ),
                    ("wrapper", Value::str("field-combined")),
                    ("event", Value::str("change")),
                ])),
            );
        }
    }
    for k in php::children(form, false) {
        if let Some(Value::Array(c)) = form.get_mut(k) {
            add_ajax_callbacks(c, info);
        }
    }
}

impl std::fmt::Debug for FieldEditForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FieldEditForm")
    }
}

impl FieldEditForm {
    fn type_id(&self) -> String {
        php::str_of(&self.storage, "type")
    }

    fn field_name(&self) -> String {
        php::str_of(&self.storage, "field_name")
    }

    fn label(&self) -> String {
        php::str_of(&self.field, "label")
    }

    /// "Set default value" is checked.
    fn set_default_value(&self, state: &FormState) -> bool {
        state
            .get_value("set_default_value")
            .is_some_and(|v| !rupal_render::markup::php_empty(v))
    }

    /// The default value element (`defaultValuesForm()`), before the
    /// edit form wraps it.
    fn default_value_element(&self) -> Option<PhpArray> {
        crate::default_value::element(
            self.default_widget.as_ref(),
            &self.type_id(),
            &php::arr(&self.field, "default_value"),
        )
    }

    /// `isset($form['default_value']) && (!isset($form['set_default_value'])
    /// || $form_state->getValue('set_default_value'))`.
    fn default_value_applies(&self, state: &FormState) -> bool {
        match self.default_value_element() {
            None => false,
            Some(el) => {
                crate::default_value::has_any_required(&el) || self.set_default_value(state)
            }
        }
    }

    /// The storage settings with the field type's defaults.
    fn storage_settings(&self) -> PhpArray {
        let defaults = rupal_entity::field_type::field_type(&self.type_id())
            .map(|t| (t.storage_settings)())
            .unwrap_or_default();
        crud::settings_with_defaults(&defaults, &php::arr(&self.storage, "settings"))
    }

    /// The field settings with the field type's defaults.
    fn current_field_settings(&self) -> PhpArray {
        let defaults = rupal_entity::field_type::field_type(&self.type_id())
            .map(|t| (t.field_settings)())
            .unwrap_or_default();
        let stored = php::arr(&self.field, "settings");
        let mut out = crud::settings_with_defaults(&defaults, &stored);
        // The defaults of `handler_settings` are empty: the merge would drop
        // the stored selection settings.
        if let Some(h) = stored.get("handler_settings") {
            out.insert("handler_settings", h.clone());
        }
        out
    }

    /// The allowed values of the table and its row count: the form state
    /// (after "Add another item" or "Remove"), else the stored values.
    fn allowed_values_state(&self, state: &FormState) -> (Vec<(String, String)>, usize) {
        let allowed: Vec<(String, String)> = match state.get(field_settings::ALLOWED_VALUES_KEY) {
            Some(Value::Array(a)) => a
                .iter()
                .map(|(k, v)| (php::key_str(k), php::to_str(v)))
                .collect(),
            _ => field_settings::allowed_values(&php::arr(&self.storage, "settings")),
        };
        let count = state
            .get(field_settings::ITEMS_COUNT_KEY)
            .and_then(Value::as_int)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(allowed.len());
        (allowed, count)
    }

    /// The posted rows of the allowed values table: `(key, label, weight)`.
    fn posted_allowed_rows(&self, state: &FormState) -> Vec<(String, String, i64)> {
        // The key of a value in use is disabled: the browser does not post
        // it and PHP takes the element's default value.
        let (allowed, _) = self.allowed_values_state(state);
        let input_table = state
            .input
            .as_ref()
            .and_then(|i| i.get("field_storage"))
            .and_then(Value::as_array)
            .map(|f| {
                php::arr(
                    &php::arr(
                        &php::arr(&php::arr(f, "subform"), "settings"),
                        "allowed_values",
                    ),
                    "table",
                )
            })
            .unwrap_or_default();
        let posted_key = |delta: usize| {
            php::arr(&php::arr(&input_table, &delta.to_string()), "item").contains_key("key")
        };
        Self::raw_allowed_rows(state)
            .into_iter()
            .enumerate()
            .map(|(delta, (key, label, weight))| match allowed.get(delta) {
                Some((default, _))
                    if key.is_empty()
                        && !posted_key(delta)
                        && self.facts.in_use.contains(default) =>
                {
                    (default.clone(), label, weight)
                }
                _ => (key, label, weight),
            })
            .collect()
    }

    /// The submitted rows of the allowed values table: `(key, label,
    /// weight)`.
    fn raw_allowed_rows(state: &FormState) -> Vec<(String, String, i64)> {
        let table = state
            .get_value("field_storage")
            .and_then(Value::as_array)
            .map(|f| {
                php::arr(
                    &php::arr(
                        &php::arr(&php::arr(f, "subform"), "settings"),
                        "allowed_values",
                    ),
                    "table",
                )
            })
            .unwrap_or_default();
        table
            .iter()
            .filter(|(_, v)| matches!(v, Value::Array(_)))
            .map(|(_, row)| {
                let row = row.as_array().cloned().unwrap_or_default();
                let item = php::arr(&row, "item");
                (
                    php::str_of(&item, "key").trim().to_owned(),
                    php::str_of(&item, "label").trim().to_owned(),
                    php::str_of(&row, "weight")
                        .trim()
                        .parse::<i64>()
                        .unwrap_or(0),
                )
            })
            .collect()
    }

    /// `ListItemBase::addMoreSubmit()` / `deleteSubmit()`: the rows of the
    /// form state.
    fn allowed_values_submit(&self, state: &mut FormState, delete: Option<usize>) {
        let (mut allowed, count) = self.allowed_values_state(state);
        let mut count = count;
        if let Some(d) = delete {
            // deleteSubmit(): the value whose label is the row's default
            // goes; the user input of the row is unset and the rows are
            // re-keyed, so the other rows keep what was typed.
            if let Some((_, label)) = allowed.get(d).cloned() {
                allowed.retain(|(_, l)| *l != label);
            }
            if let Some(input) = state.input.as_mut()
                && let Some(Value::Array(f)) = input.get_mut("field_storage")
                && let Some(Value::Array(sub)) = f.get_mut("subform")
                && let Some(Value::Array(settings)) = sub.get_mut("settings")
                && let Some(Value::Array(av)) = settings.get_mut("allowed_values")
                && let Some(Value::Array(table)) = av.get("table").cloned()
            {
                let mut rows = PhpArray::new();
                for (k, v) in table.iter() {
                    if php::key_str(k) != d.to_string() {
                        rows.push(v.clone());
                    }
                }
                av.insert("table", Value::Array(rows));
            }
            count = count.saturating_sub(1);
        } else {
            // addMoreSubmit().
            count += 1;
        }
        let mut a = PhpArray::new();
        for (k, l) in &allowed {
            a.insert(k.as_str(), Value::str(l));
        }
        state.set(field_settings::ALLOWED_VALUES_KEY, Value::Array(a));
        state.set(
            field_settings::ITEMS_COUNT_KEY,
            Value::Int(i64::try_from(count).unwrap_or(0)),
        );
        state.rebuild = true;
    }

    /// `FieldStorageConfigEditForm::form()` as the subform.
    fn storage_subform(&self, state: &FormState) -> PhpArray {
        let cardinality = self
            .storage
            .get("cardinality")
            .and_then(Value::as_int)
            .unwrap_or(1);
        let mut options = PhpArray::new();
        options.insert("number", tr("Limited", &[]));
        options.insert(-1, tr("Unlimited", &[]));
        // FieldStorageConfigEditForm::getCardinalityForm().
        let mut container = arr(&[
            ("#parents", list(&["field_storage", "subform"])),
            ("#type", Value::str("fieldset")),
            ("#title", tr("Allowed number of values", &[])),
            (
                "#attributes",
                Value::Array(arr(&[(
                    "class",
                    list(&["container-inline", "fieldgroup", "form-composite"]),
                )])),
            ),
            (
                "cardinality",
                Value::Array(arr(&[
                    ("#type", Value::str("select")),
                    ("#title", tr("Allowed number of values", &[])),
                    ("#title_display", Value::str("invisible")),
                    ("#options", Value::Array(options)),
                    (
                        "#default_value",
                        if cardinality == -1 {
                            Value::Int(-1)
                        } else {
                            Value::str("number")
                        },
                    ),
                ])),
            ),
            (
                "cardinality_number",
                Value::Array(arr(&[
                    ("#type", Value::str("number")),
                    (
                        "#default_value",
                        Value::Int(if cardinality == -1 { 1 } else { cardinality }),
                    ),
                    ("#min", Value::Int(1)),
                    ("#title", tr("Limit", &[])),
                    ("#title_display", Value::str("invisible")),
                    ("#size", Value::Int(2)),
                    (
                        "#states",
                        Value::Array(arr(&[
                            (
                                "visible",
                                Value::Array(arr(&[(
                                    ":input[name=\"field_storage[subform][cardinality]\"]",
                                    Value::Array(arr(&[("value", Value::str("number"))])),
                                )])),
                            ),
                            (
                                "disabled",
                                Value::Array(arr(&[(
                                    ":input[id=\"field_storage[subform][cardinality]\"]",
                                    Value::Array(arr(&[("value", Value::Int(-1))])),
                                )])),
                            ),
                        ])),
                    ),
                ])),
            ),
        ]);
        container.remove("#parents");
        container.insert("#parents", list(&["field_storage", "subform"]));
        let mut sub = arr(&[
            ("#parents", list(&["field_storage", "subform"])),
            (
                "field_storage_submit",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#name", Value::str("field_storage_submit")),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["js-hide"]))])),
                    ),
                    ("#value", tr("Update settings", &[])),
                    // `::processFieldStorageSubmit` replaces the default
                    // #process (no processButton: no formnovalidate).
                    ("#process", Value::Array(PhpArray::new())),
                    (
                        "#limit_validation_errors",
                        Value::Array({
                            let mut l = PhpArray::new();
                            l.push(list(&["field_storage", "subform"]));
                            l
                        }),
                    ),
                    ("#submit", list(&["::fieldStorageSubmit"])),
                ])),
            ),
        ]);
        if field_settings::is_list(&self.type_id())
            && let Some(Value::Array(button)) = sub.get_mut("field_storage_submit")
        {
            // ListItemBase::storageSettingsForm(): no validation.
            button.insert("#limit_validation_errors", Value::Array(PhpArray::new()));
        }
        // FieldStorageConfigEditForm::form(): `#prefix`, the cardinality
        // container, `settings` (weight -10).
        sub.insert(
            "#prefix",
            Value::str(&format!(
                "<p>{}</p>",
                php::to_str(&tr(
                    "These settings apply to the %field field everywhere it is used. Some also impact the way that data is stored and cannot be changed once data has been created.",
                    &[("%field", Value::str(&self.label()))],
                ))
            )),
        );
        sub.insert("cardinality_container", Value::Array(container));
        let mut settings = arr(&[("#weight", Value::Int(-10)), ("#tree", Value::Bool(true))]);
        // storageSettingsForm() of the field type.
        let type_id = self.type_id();
        let elements = if field_settings::is_list(&type_id) {
            let (allowed, count) = self.allowed_values_state(state);
            field_settings::allowed_values_form(&type_id, &allowed, count, &self.facts.in_use)
        } else {
            field_settings::storage_settings_form(&type_id, &self.storage_settings(), &self.facts)
        };
        for (k, v) in elements.iter() {
            settings.insert(k.clone(), v.clone());
        }
        sub.insert("settings", Value::Array(settings));
        add_ajax_callbacks(
            &mut sub,
            rupal_form::admin_elements::theme_element_info("default_admin"),
        );
        sub
    }

    /// `fieldSettingsForm()` of the core types with field settings.
    fn field_settings_form(&self, state: &FormState) -> PhpArray {
        let mut out = arr(&[("#tree", Value::Bool(true)), ("#weight", Value::Int(10))]);
        if matches!(
            self.type_id().as_str(),
            "text" | "text_long" | "text_with_summary"
        ) {
            // TextItemBase::fieldSettingsForm().
            let mut options = PhpArray::new();
            for (id, name) in &self.formats {
                options.insert(id.as_str(), Value::str(name));
            }
            let mut default = PhpArray::new();
            if let Some(Value::Array(a)) = php::arr(&self.field, "settings").get("allowed_formats")
            {
                for (_, v) in a.iter() {
                    default.push(v.clone());
                }
            }
            out.insert(
                "allowed_formats",
                Value::Array(arr(&[
                    ("#type", Value::str("checkboxes")),
                    ("#title", tr("Allowed text formats", &[])),
                    ("#options", Value::Array(options)),
                    ("#default_value", Value::Array(default)),
                    (
                        "#description",
                        tr(
                            "Select the allowed text formats. If no formats are selected, all available text formats will be displayed to the user.",
                            &[],
                        ),
                    ),
                ])),
            );
        }
        if matches!(self.type_id().as_str(), "integer" | "decimal" | "float") {
            let settings = php::arr(&self.field, "settings");
            let text = |k: &str| settings.get(k).map(php::to_str).unwrap_or_default();
            for (key, title, desc) in [
                (
                    "min",
                    "Minimum",
                    "The minimum value that should be allowed in this field. Leave blank for no minimum.",
                ),
                (
                    "max",
                    "Maximum",
                    "The maximum value that should be allowed in this field. Leave blank for no maximum.",
                ),
            ] {
                let mut el = arr(&[
                    ("#type", Value::str("number")),
                    ("#title", tr(title, &[])),
                    ("#default_value", Value::str(&text(key))),
                    ("#description", tr(desc, &[])),
                ]);
                // DecimalItem: `pow(0.1, scale)`; FloatItem: `any`.
                match self.type_id().as_str() {
                    "decimal" => {
                        let scale = self
                            .storage_settings()
                            .get("scale")
                            .and_then(Value::as_int)
                            .unwrap_or(2);
                        el.insert(
                            "#step",
                            Value::Float(0.1_f64.powi(i32::try_from(scale).unwrap_or(2))),
                        );
                    }
                    "float" => {
                        el.insert("#step", Value::str("any"));
                    }
                    _ => {}
                }
                out.insert(key, Value::Array(el));
            }
            for (key, title, desc) in [
                (
                    "prefix",
                    "Prefix",
                    "Define a string that should be prefixed to the value, like '$ ' or '&euro; '. Leave blank for none. Separate singular and plural values with a pipe ('pound|pounds').",
                ),
                (
                    "suffix",
                    "Suffix",
                    "Define a string that should be suffixed to the value, like ' m', ' kb/s'. Leave blank for none. Separate singular and plural values with a pipe ('pound|pounds').",
                ),
            ] {
                out.insert(
                    key,
                    Value::Array(arr(&[
                        ("#type", Value::str("textfield")),
                        ("#title", tr(title, &[])),
                        ("#default_value", Value::str(&text(key))),
                        ("#size", Value::Int(60)),
                        ("#maxlength", Value::Int(128)),
                        ("#description", tr(desc, &[])),
                    ])),
                );
            }
        }
        // The rebuilt form (after "Update form") builds the handler
        // settings from the submitted target bundles.
        let mut current = self.current_field_settings();
        if let Some(Value::Array(input)) = state.input.as_ref().and_then(|i| i.get("settings"))
            && let Some(Value::Array(handler)) = input.get("handler_settings")
        {
            let checked = field_settings::checked_values(
                handler.get("target_bundles").unwrap_or(&Value::Null),
            );
            php::arr_mut(&mut current, "handler_settings")
                .insert("target_bundles", Value::Array(checked));
        }
        let others = field_settings::field_settings_form(
            &self.type_id(),
            &current,
            &self.storage_settings(),
            &self.facts,
        );
        for (k, v) in others.iter() {
            out.insert(k.clone(), v.clone());
        }
        out
    }

    /// The field settings as submitted (schema cast: `min`/`max` are
    /// numbers or `NULL`).
    /// The storage settings of the subform as the storage stores them:
    /// the allowed values of a list as config data, the reference target
    /// type, the file settings.
    fn submitted_storage_settings(&self, state: &FormState, posted: &PhpArray) -> PhpArray {
        let type_id = self.type_id();
        let mut out = posted.clone();
        if field_settings::is_list(&type_id) {
            let values: Vec<(String, String)> = match state.get(VALIDATED_ALLOWED_VALUES) {
                Some(Value::Array(a)) => a
                    .iter()
                    .map(|(_, pair)| {
                        let pair = pair.as_array().cloned().unwrap_or_default();
                        (php::str_of(&pair, "0"), php::str_of(&pair, "1"))
                    })
                    .collect(),
                _ => field_settings::allowed_values(&php::arr(&self.storage, "settings")),
            };
            out.insert(
                "allowed_values",
                field_settings::allowed_values_config(&type_id, &values),
            );
            out.remove("allowed_values_function");
        }
        if type_id == "image" {
            out.insert(
                "default_image",
                Value::Array(posted_default_image(&php::arr(
                    &self.storage_settings(),
                    "default_image",
                ))),
            );
        }
        out
    }

    /// A list storage with data loses an allowed value that content uses.
    fn list_keys_lost_in_use(&self, submitted: &PhpArray) -> bool {
        if !field_settings::is_list(&self.type_id()) || !self.facts.has_data {
            return false;
        }
        let prior = field_settings::allowed_values(&php::arr(&self.storage, "settings"));
        let new = field_settings::allowed_values(submitted);
        prior
            .iter()
            .any(|(k, _)| !new.iter().any(|(n, _)| n == k) && self.facts.in_use.contains(k))
    }

    /// The array settings that `settings_with_defaults()` cannot merge (the
    /// defaults are empty arrays): the allowed values of a list.
    fn keep_array_settings(values: &mut PhpArray, submitted: &PhpArray) {
        // `default_image` too: the merge casts its empty `uuid` string to
        // the default's NULL.
        for key in ["allowed_values", "default_image"] {
            if let Some(v) = submitted.get(key) {
                php::arr_mut(values, "settings").insert(key, v.clone());
            }
        }
    }

    /// The selection handler settings of a reference field as submitted
    /// (`DefaultSelection::validateConfigurationForm()`: unchecked target
    /// bundles filtered, none is `NULL`; `target_bundles_update` dropped).
    fn submitted_handler_settings(&self, posted: &PhpArray, target_type: &str) -> PhpArray {
        let current = php::arr(&self.current_field_settings(), "handler_settings");
        let posted_handler = php::arr(posted, "handler_settings");
        let mut out = PhpArray::new();
        if target_type == "user" {
            out.insert(
                "include_anonymous",
                Value::Bool(!rupal_render::markup::php_empty(
                    posted_handler
                        .get("include_anonymous")
                        .unwrap_or(&Value::Null),
                )),
            );
            let filter = php::arr(&posted_handler, "filter");
            let filter_type = filter
                .get("type")
                .map_or_else(|| "_none".to_owned(), php::to_str);
            let role = if filter_type == "role" {
                Value::Array(field_settings::checked_values(
                    filter.get("role").unwrap_or(&Value::Null),
                ))
            } else {
                Value::Null
            };
            let mut f = arr(&[("type", Value::str(&filter_type))]);
            if filter_type == "role" {
                f.insert("role", role);
            }
            out.insert("filter", Value::Array(f));
        }
        let bundles = if self.facts.bundle_label.is_empty() {
            Value::Null
        } else {
            let checked = field_settings::checked_values(
                posted_handler.get("target_bundles").unwrap_or(&Value::Null),
            );
            if checked.is_empty() {
                Value::Null
            } else {
                Value::Array(checked)
            }
        };
        out.insert("target_bundles", bundles);
        let sort = php::arr(&posted_handler, "sort");
        let current_sort = php::arr(&current, "sort");
        let pick = |k: &str, d: &str| {
            sort.get(k)
                .or_else(|| current_sort.get(k))
                .map_or_else(|| d.to_owned(), php::to_str)
        };
        let default_field = if target_type == "taxonomy_term" {
            "name"
        } else {
            "_none"
        };
        let default_dir = if target_type == "taxonomy_term" {
            "asc"
        } else {
            "ASC"
        };
        out.insert(
            "sort",
            Value::Array(arr(&[
                ("field", Value::str(&pick("field", default_field))),
                ("direction", Value::str(&pick("direction", default_dir))),
            ])),
        );
        out.insert(
            "auto_create",
            Value::Bool(!rupal_render::markup::php_empty(
                posted_handler.get("auto_create").unwrap_or(&Value::Null),
            )),
        );
        if !self.facts.bundle_label.is_empty() {
            out.insert(
                "auto_create_bundle",
                posted_handler
                    .get("auto_create_bundle")
                    .cloned()
                    .unwrap_or(Value::str("")),
            );
        }
        out
    }

    fn submitted_field_settings(&self, state: &FormState, storage: &PhpArray) -> PhpArray {
        let defaults = rupal_entity::field_type::field_type(&self.type_id())
            .map(|t| (t.field_settings)())
            .unwrap_or_default();
        let mut posted = match state.get_value("settings") {
            Some(Value::Array(a)) => a.clone(),
            _ => php::arr(&self.field, "settings"),
        };
        // TextItemBase::validateAllowedFormats(): the checked formats, or
        // none when all are checked.
        if let Some(Value::Array(a)) = posted.get("allowed_formats").cloned() {
            let mut checked = PhpArray::new();
            for (_, v) in a.iter() {
                if !rupal_render::markup::php_empty(v) {
                    checked.push(Value::str(&php::to_str(v)));
                }
            }
            if checked.len() == self.formats.len() {
                checked = PhpArray::new();
            }
            posted.insert("allowed_formats", Value::Array(checked));
        }
        let _ = defaults;
        let type_id = self.type_id();
        match type_id.as_str() {
            "file" | "image" => {
                for (k, v) in [
                    ("file_extensions", state.get(VALIDATED_EXTENSIONS)),
                    ("max_resolution", state.get(VALIDATED_MAX_RESOLUTION)),
                    ("min_resolution", state.get(VALIDATED_MIN_RESOLUTION)),
                ] {
                    if let Some(v) = v {
                        posted.insert(k, v.clone());
                    }
                }
                let dir = php::str_of(&posted, "file_directory");
                posted.insert(
                    "file_directory",
                    Value::str(dir.trim_matches(|c| c == '/' || c == '\\')),
                );
                let size = php::str_of(&posted, "max_filesize");
                posted.insert("max_filesize", Value::str(size.trim()));
            }
            _ => {}
        }
        let mut out = crud::field_settings(&type_id, &posted);
        if type_id == "image" {
            out.insert(
                "default_image",
                Value::Array(posted_default_image(&php::arr(
                    &self.current_field_settings(),
                    "default_image",
                ))),
            );
        }
        if matches!(type_id.as_str(), "file" | "image") {
            // fieldConfigCreate(): `default:file`.
            let handler = php::str_of(&out, "handler");
            if handler.is_empty() || handler == "default" {
                out.insert("handler", Value::str("default:file"));
            }
        }
        if type_id == "entity_reference" {
            let target = php::str_of(storage, "target_type");
            let original = php::str_of(&php::arr(&self.storage, "settings"), "target_type");
            // fieldConfigCreate(): the derivative of the target type; a
            // changed target type resets the handler settings
            // (entityFormEntityBuild()).
            let handler = php::str_of(&posted, "handler");
            let base = handler.split(':').next().unwrap_or("default").to_owned();
            out.insert(
                "handler",
                Value::str(&if base == "default" {
                    format!("default:{target}")
                } else {
                    base
                }),
            );
            let handler_settings = if !self.is_new && target != original {
                PhpArray::new()
            } else {
                self.submitted_handler_settings(&posted, &target)
            };
            out.insert("handler_settings", Value::Array(handler_settings));
        }
        out
    }

    /// The `#element_validate` callbacks of the settings forms:
    /// `ListItemBase::validateAllowedValues()`, `FileItem::
    /// validateExtensions()` / `validateMaxFilesize()`, `ImageItem::
    /// validateResolution()`. The values they set are kept in the form
    /// state for the save.
    fn validate_settings(&self, state: &mut FormState) -> rupal_form::Result<()> {
        let type_id = self.type_id();
        if type_id == "entity_reference"
            && let Some(Value::Array(settings)) = state.get_value("settings")
            && php::str_of(settings, "handler") == "views"
        {
            return Err(rupal_form::FormError::NotImplemented(
                "field_ui: the settings of the views entity reference selection".into(),
            ));
        }
        if field_settings::is_list(&type_id) {
            let rows = self.posted_allowed_rows(state);
            if !rows.is_empty() {
                match field_settings::validate_allowed_values(&type_id, &rows, self.facts.has_data)
                {
                    Ok(values) => {
                        let mut list = PhpArray::new();
                        for (k, l) in values {
                            let mut pair = PhpArray::new();
                            pair.push(Value::str(&k));
                            pair.push(Value::str(&l));
                            list.push(Value::Array(pair));
                        }
                        state.set(VALIDATED_ALLOWED_VALUES, Value::Array(list));
                    }
                    Err(message) => state.set_error_by_name(
                        "field_storage][subform][settings][allowed_values",
                        message,
                    )?,
                }
            }
        }
        if matches!(type_id.as_str(), "file" | "image") {
            let settings = state
                .get_value("settings")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let extensions = php::str_of(&settings, "file_extensions");
            if !extensions.trim().is_empty() {
                match field_settings::validate_extensions(&extensions, false) {
                    Ok(v) => state.set(VALIDATED_EXTENSIONS, Value::str(&v)),
                    Err(m) => state.set_error_by_name("settings][file_extensions", m)?,
                }
            }
            let size = php::str_of(&settings, "max_filesize");
            if !size.trim().is_empty() && !field_settings::valid_bytes(&size) {
                state.set_error_by_name(
                    "settings][max_filesize",
                    tr(
                        "The \"@name\" option must contain a valid value. You may either leave the text field empty or enter a string like \"512\" (bytes), \"80 KB\" (kilobytes) or \"50 MB\" (megabytes).",
                        &[("@name", tr("Maximum upload size", &[]))],
                    ),
                )?;
            }
            if type_id == "image" {
                for (key, title, slot) in [
                    (
                        "max_resolution",
                        "Maximum image dimensions",
                        VALIDATED_MAX_RESOLUTION,
                    ),
                    (
                        "min_resolution",
                        "Minimum image dimensions",
                        VALIDATED_MIN_RESOLUTION,
                    ),
                ] {
                    let r = php::arr(&settings, key);
                    let (x, y) = (php::str_of(&r, "x"), php::str_of(&r, "y"));
                    let empty = |v: &str| rupal_render::markup::php_empty_str(v);
                    if empty(&x) && empty(&y) {
                        state.set(slot, Value::str(""));
                    } else if let Some(dim) = [("x", &x), ("y", &y)].iter().find(|(_, v)| empty(v))
                    {
                        state.set_error_by_name(
                            &format!("settings][{key}][{}", dim.0),
                            tr(
                                "Both a height and width value must be specified in the @name field.",
                                &[("@name", tr(title, &[]))],
                            ),
                        )?;
                    } else {
                        state.set(slot, Value::str(&format!("{x}x{y}")));
                    }
                }
            }
        }
        Ok(())
    }

    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let conn = &self.services.conn;
        let et = self.target.entity_type.as_str();
        let sub = match state.get_value("field_storage") {
            Some(Value::Array(a)) => php::arr(a, "subform"),
            _ => PhpArray::new(),
        };
        let cardinality = match sub.get("cardinality").map(php::to_str).as_deref() {
            Some("-1") => -1,
            _ => sub
                .get("cardinality_number")
                .map(php::to_str)
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(1),
        };
        let storage_settings = self.submitted_storage_settings(state, &php::arr(&sub, "settings"));
        let name = self.field_name();
        if self.is_new {
            let mut values =
                crud::new_field_storage(et, &name, &self.type_id(), &storage_settings, cardinality)
                    .map_err(form_err)?;
            Self::keep_array_settings(&mut values, &storage_settings);
            crud::create_field_storage(conn, values, &self.langcode)
                .await
                .map_err(form_err)?;
        } else if self.list_keys_lost_in_use(&storage_settings) {
            // OptionsHooks::fieldStorageConfigUpdateForbid(): the storage
            // save throws; FieldConfigEditForm::handleEntityStorageException()
            // reports it, the field itself is still saved.
            ctx.messenger.add_message(
                tr(
                    "An error occurred while saving the field: @error",
                    &[(
                        "@error",
                        Value::str(&format!(
                            "A list field '{name}' with existing data cannot have its keys changed."
                        )),
                    )],
                ),
                "error",
            );
            tempstore(&self.services, self.uid)
                .delete(&format!("{et}:{name}"))
                .await
                .map_err(form_err)?;
        } else {
            let mut values = self.storage.clone();
            values.insert("cardinality", Value::Int(cardinality));
            let defaults = rupal_entity::field_type::field_type(&self.type_id())
                .map(|t| (t.storage_settings)())
                .unwrap_or_default();
            let mut merged = php::arr(&self.storage, "settings");
            for (k, v) in crud::settings_with_defaults(&defaults, &storage_settings).iter() {
                if storage_settings.contains_key(k.clone()) {
                    merged.insert(k.clone(), v.clone());
                }
            }
            values.insert("settings", Value::Array(merged));
            Self::keep_array_settings(&mut values, &storage_settings);
            // onFieldStorageDefinitionUpdate(): a schema change recreates
            // the empty dedicated tables.
            crud::update_field_storage(conn, &self.storage, values, &self.langcode)
                .await
                .map_err(form_err)?;
        }
        let value = |k: &str| state.get_value(k).map(php::to_str).unwrap_or_default();
        let mut field = if self.is_new {
            crud::new_field(
                et,
                &self.target.bundle,
                &name,
                &self.type_id(),
                &value("label"),
                &self.target.bundle_dependency(),
            )
            .map_err(form_err)?
        } else {
            self.field.clone()
        };
        field.insert("label", Value::str(&value("label")));
        field.insert("description", Value::str(&value("description")));
        field.insert(
            "required",
            Value::Bool(!value("required").is_empty() && value("required") != "0"),
        );
        let field_settings = self.submitted_field_settings(state, &storage_settings);
        if self.type_id() == "entity_reference" {
            // EntityReferenceItem::calculateDependencies(): the target
            // bundles.
            field.insert(
                "dependencies",
                Value::Array(crud::field_dependencies(
                    et,
                    &name,
                    &self.type_id(),
                    &self.target.bundle_dependency(),
                    &php::str_of(&storage_settings, "target_type"),
                    &field_settings,
                )),
            );
        }
        field.insert("settings", Value::Array(field_settings));
        // FieldConfigEditForm::submitForm(): without "Set default value" the
        // default value is empty; with it, defaultValuesFormSubmit().
        let default_value = if self.default_value_applies(state) {
            crate::default_value::submit(self.default_widget.as_ref(), &self.type_id(), state)
        } else {
            PhpArray::new()
        };
        field.insert("default_value", Value::Array(default_value));
        if self.is_new {
            crud::create_field(conn, field, &self.langcode)
                .await
                .map_err(form_err)?;
            self.target
                .rebuild_displays(conn, &self.langcode, self.timezone)
                .await
                .map_err(form_err)?;
            // configureEntityFormDisplay() / configureEntityViewDisplay():
            // the default mode (no preconfigured options from the add form).
            let fields = self.target.config_fields(conn).await.map_err(form_err)?;
            for context in [DisplayContext::Form, DisplayContext::View] {
                let spec = self.target.display_spec(
                    context,
                    "default",
                    fields.clone(),
                    &self.langcode,
                    self.timezone,
                );
                let mut d = EntityDisplay::load(conn, spec).await.map_err(form_err)?;
                d.set_component(&name, PhpArray::new());
                d.save(conn).await.map_err(form_err)?;
            }
            // PHP deletes the tempstore entry only `if ($this->entity->isNew())`
            // after the save, which is never true: the entry stays.
        } else {
            crud::save_config_entity(conn, "field_config", field, &self.langcode, false)
                .await
                .map_err(form_err)?;
            crud::invalidate(conn, &["entity_field_info", "views_data"])
                .await
                .map_err(form_err)?;
        }
        ctx.messenger.add_message(
            tr(
                "Saved %label configuration.",
                &[("%label", Value::str(&value("label")))],
            ),
            "status",
        );
        state.set_redirect(
            &self.target.route("entity.", ".field_ui_fields"),
            self.target.param_array(&[]),
        );
        Ok(())
    }
}

#[async_trait]
impl FormInterface for FieldEditForm {
    fn form_id(&self) -> String {
        "field_config_edit_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("field_config_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let label = self.label();
        set(
            &mut form,
            "#title",
            tr(
                "%field settings for %bundle",
                &[
                    ("%field", Value::str(&label)),
                    ("%bundle", Value::str(&self.bundle_label)),
                ],
            ),
        );
        set(
            &mut form,
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", tr("Label", &[])),
                ("#default_value", Value::str(&label)),
                ("#required", Value::Bool(true)),
                ("#maxlength", Value::Int(255)),
                ("#weight", Value::Int(-20)),
            ])),
        );
        let description = php::str_of(&self.field, "description");
        set(
            &mut form,
            "description",
            Value::Array(arr(&[
                ("#type", Value::str("textarea")),
                ("#title", tr("Help text", &[])),
                ("#default_value", Value::str(&description)),
                ("#rows", Value::Int(5)),
                (
                    "#description",
                    Value::str(
                        "Instructions to present to the user below this field on the editing form.<br />Allowed HTML tags: &lt;a&gt; &lt;b&gt; &lt;big&gt; &lt;code&gt; &lt;del&gt; &lt;em&gt; &lt;i&gt; &lt;ins&gt; &lt;pre&gt; &lt;q&gt; &lt;small&gt; &lt;span&gt; &lt;strong&gt; &lt;sub&gt; &lt;sup&gt; &lt;tt&gt; &lt;ol&gt; &lt;ul&gt; &lt;li&gt; &lt;p&gt; &lt;br&gt; &lt;img&gt;<br />This field supports tokens.",
                    ),
                ),
                ("#weight", Value::Int(-10)),
            ])),
        );
        set(
            &mut form,
            "required",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", tr("Required field", &[])),
                (
                    "#default_value",
                    Value::Bool(matches!(
                        self.field.get("required"),
                        Some(Value::Bool(true))
                    )),
                ),
                ("#weight", Value::Int(-5)),
            ])),
        );
        set(
            &mut form,
            "field_storage",
            Value::Array(arr(&[
                ("#type", Value::str("fieldset")),
                ("#title", tr("Field Storage", &[])),
                ("#weight", Value::Int(-15)),
                ("#tree", Value::Bool(true)),
                ("subform", Value::Array(self.storage_subform(_state))),
            ])),
        );
        set(
            &mut form,
            "settings",
            Value::Array(self.field_settings_form(_state)),
        );
        set(
            &mut form,
            "third_party_settings",
            Value::Array(arr(&[
                ("#tree", Value::Bool(true)),
                ("#weight", Value::Int(11)),
            ])),
        );
        // FieldConfigEditForm::form(): the default value element.
        if let Some(element) = self.default_value_element() {
            let has_required = crate::default_value::has_any_required(&element);
            let mut element = element;
            for (k, v) in [
                ("#type", Value::str("details")),
                ("#title", tr("Default value", &[])),
                ("#open", Value::Bool(true)),
                ("#tree", Value::Bool(true)),
                (
                    "#description",
                    tr(
                        "The default value for this field, used when creating new content.",
                        &[],
                    ),
                ),
                ("#weight", Value::Int(12)),
            ] {
                element.insert(k, v);
            }
            if !has_required {
                let mut unchecked = PhpArray::new();
                unchecked.insert(
                    ":input[name=\"set_default_value\"]",
                    Value::Array(arr(&[("checked", Value::Bool(false))])),
                );
                element.insert(
                    "#states",
                    Value::Array(arr(&[("invisible", Value::Array(unchecked))])),
                );
                set(
                    &mut form,
                    "set_default_value",
                    Value::Array(arr(&[
                        ("#type", Value::str("checkbox")),
                        ("#title", tr("Set default value", &[])),
                        (
                            "#default_value",
                            Value::Bool(!php::arr(&self.field, "default_value").is_empty()),
                        ),
                        (
                            "#description",
                            tr("Provide a pre-filled value for the editing form.", &[]),
                        ),
                        ("#weight", Value::Int(12)),
                    ])),
                );
            }
            set(&mut form, "default_value", Value::Array(element));
        }
        set(
            &mut form,
            "#prefix",
            Value::str("<div id=\"field-combined\">"),
        );
        set(&mut form, "#suffix", Value::str("</div>"));
        set(
            &mut form,
            "#attached",
            Value::Array(arr(&[("library", list(&["field_ui/drupal.field_ui"]))])),
        );
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                (
                    "#value",
                    tr(if self.is_new { "Save" } else { "Save settings" }, &[]),
                ),
                ("#submit", list(&["::submitForm", "::save"])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        let link_attrs = |classes: &[&str]| {
            Value::Array(arr(&[
                ("class", list(classes)),
                ("data-dialog-type", Value::str("modal")),
                (
                    "data-dialog-options",
                    Value::str(&dialog_options(Value::str("1100"))),
                ),
            ]))
        };
        let name = self.field_name();
        if self.is_new {
            actions.insert(
                "back",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#weight", Value::Int(1)),
                    ("#title", tr("Change field type", &[])),
                    ("#attributes", link_attrs(&["button", "use-ajax"])),
                    (
                        "#url",
                        rupal_theme::values::url_value(&self.target.url(
                            "field_ui.field_storage_config_reset_add_",
                            "",
                            &[
                                ("field_name", &name),
                                ("entity_type", &self.target.entity_type),
                            ],
                        )),
                    ),
                ])),
            );
        } else {
            let id = php::str_of(&self.field, "id");
            actions.insert(
                "delete",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", tr("Delete", &[])),
                    (
                        "#url",
                        rupal_theme::values::url_value(&self.target.url(
                            "entity.field_config.",
                            "_field_delete_form",
                            &[("field_config", &id)],
                        )),
                    ),
                    // default_admin: Helper::convertLinkToActionLink(trash, danger).
                    (
                        "#attributes",
                        link_attrs(&[
                            "use-ajax",
                            "action-link",
                            "action-link--danger",
                            "action-link--icon-trash",
                        ]),
                    ),
                ])),
            );
        }
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if state
            .get_value("label")
            .map(php::to_str)
            .unwrap_or_default()
            .is_empty()
        {
            state.set_error_by_name("label", tr("Label field is required.", &[]))?;
        }
        self.validate_settings(state)?;
        if self.default_value_applies(state) {
            crate::default_value::validate(
                &self.type_id(),
                state,
                self.services.time.current_time(),
            )?;
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Ok(())
    }

    async fn call_method(
        &self,
        name: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match name {
            "save" => self.save(state, ctx).await,
            "submitForm" => self.submit_form(form, state, ctx).await,
            "validateForm" => self.validate_form(form, state, ctx).await,
            "fieldStorageSubmit" | "settingsAjaxSubmit" => {
                state.rebuild = true;
                Ok(())
            }
            "addMoreAllowedValues" => {
                self.allowed_values_submit(state, None);
                Ok(())
            }
            "deleteAllowedValue" => {
                let delta = state
                    .triggering_element
                    .as_ref()
                    .and_then(|t| t.get("#delta"))
                    .and_then(Value::as_int)
                    .and_then(|d| usize::try_from(d).ok())
                    .unwrap_or(0);
                self.allowed_values_submit(state, Some(delta));
                Ok(())
            }
            other => Err(rupal_form::FormError::UnknownCallback(other.to_owned())),
        }
    }
}

/// `FieldConfigAddController::fieldConfigAddConfigureForm()`.
#[plugin(Controller, id = "Drupal\\field_ui\\Controller\\FieldConfigAddController.fieldConfigAddConfigureForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\field_ui\\Controller\\FieldConfigAddController::fieldConfigAddConfigureForm"),
})]
#[derive(Debug)]
pub struct FieldAddController;

impl CreatePlugin<Controller> for FieldAddController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

fn json_str(v: &Json, k: &str) -> String {
    v.get(k)
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_owned()
}

impl HtmlController for FieldAddController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented("needs the request".into()))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let target = Target::of(ctx)?;
            let name = ctx
                .request
                .raw_parameter("field_name")
                .unwrap_or_default()
                .to_owned();
            let entity_type = ctx
                .request
                .raw_parameter("entity_type")
                .unwrap_or_default()
                .to_owned();
            let data = tempstore(&request.services, ctx.account.uid)
                .get(&format!("{entity_type}:{name}"))
                .await
                .map_err(setup)?
                // NotFoundHttpException without a tempstore entry.
                .ok_or(PageError::NotFound)?;
            let storage = data.get("field_storage").cloned().unwrap_or(Json::Null);
            let values = data
                .get("field_config_values")
                .cloned()
                .unwrap_or(Json::Null);
            let type_id = json_str(&storage, "type");
            // The preconfigured storage settings of the add form (the target
            // type of a reference).
            let mut preset = PhpArray::new();
            if let Some(Json::Object(settings)) = storage.get("settings") {
                for (k, v) in settings {
                    if let Some(v) = v.as_str() {
                        preset.insert(k.as_str(), Value::str(v));
                    }
                }
            }
            let storage_values =
                crud::new_field_storage(&target.entity_type, &name, &type_id, &preset, 1)
                    .map_err(setup)?;
            let mut field = crud::new_field(
                &target.entity_type,
                &target.bundle,
                &name,
                &type_id,
                &json_str(&values, "label"),
                &target.bundle_dependency(),
            )
            .map_err(setup)?;
            reference_handler(&mut field, &storage_values);
            let facts = settings_facts(ctx, request, &storage_values, false).await?;
            let default_widget = crate::default_value::load(
                ctx,
                &request.services.conn,
                &target,
                &field,
                &storage_values,
            )
            .await?;
            let form = FieldEditForm {
                bundle_label: target.bundle_label(&ctx.config),
                timezone: timezone_configurable(&ctx.config),
                target,
                storage: storage_values,
                field,
                is_new: true,
                services: request.services.clone(),
                langcode: langcode(ctx),
                uid: ctx.account.uid,
                formats: text_formats(ctx),
                facts,
                default_widget,
            };
            let _ = form.uid;
            let mut fctx = rupal_page::form::form_context(ctx, request);
            crate::default_value::register_callbacks(&mut fctx, ctx.config.hash_salt.clone());
            fctx.cache = Some(rupal_page::form::form_cache(&request.services));
            run_storage_ajax(&form, fctx).await
        })
    }
}

/// `entity_form.field_config.edit` (`entity.field_config.node_field_edit_form`).
#[plugin(Controller, id = "entity_form.field_config.edit", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.field_config.edit"),
})]
#[derive(Debug)]
pub struct FieldEditController;

impl CreatePlugin<Controller> for FieldEditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

fn field_of(ctx: &PageContext) -> Result<(PhpArray, PhpArray), PageError> {
    let id = ctx
        .request
        .raw_parameter("field_config")
        .unwrap_or_default();
    let field = ctx
        .config
        .get(&format!("field.field.{id}"))
        .cloned()
        .ok_or_else(|| setup("field config vanished"))?;
    let storage = ctx
        .config
        .get(&format!(
            "field.storage.{}.{}",
            php::str_of(&field, "entity_type"),
            php::str_of(&field, "field_name")
        ))
        .cloned()
        .ok_or_else(|| setup("field config vanished"))?;
    Ok((field, storage))
}

impl HtmlController for FieldEditController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented("needs the request".into()))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let target = Target::of(ctx)?;
            let (mut field, storage) = field_of(ctx)?;
            reference_handler(&mut field, &storage);
            let facts = settings_facts(ctx, request, &storage, true).await?;
            let default_widget =
                crate::default_value::load(ctx, &request.services.conn, &target, &field, &storage)
                    .await?;
            let form = FieldEditForm {
                bundle_label: target.bundle_label(&ctx.config),
                timezone: timezone_configurable(&ctx.config),
                target,
                storage,
                field,
                is_new: false,
                services: request.services.clone(),
                langcode: langcode(ctx),
                uid: ctx.account.uid,
                formats: text_formats(ctx),
                facts,
                default_widget,
            };
            let mut fctx = rupal_page::form::form_context(ctx, request);
            crate::default_value::register_callbacks(&mut fctx, ctx.config.hash_salt.clone());
            // "Add another item" of the allowed values keeps its rows in the
            // cached form state.
            fctx.cache = Some(rupal_page::form::form_cache(&request.services));
            let mut response = run_storage_ajax(&form, fctx).await?;
            // FieldConfigEditForm::getTitle(): the label.
            if let ControllerResponse::Page(c) = &mut response {
                c.title = Some(Value::str(&form.label()));
            }
            Ok(response)
        })
    }
}

/// `FieldConfigDeleteForm`.
#[derive(Clone)]
pub struct FieldDeleteForm {
    target: Target,
    bundle_label: String,
    timezone: bool,
    field: PhpArray,
    /// The displays that change: (kind label, label).
    updates: Vec<(String, String)>,
    services: RequestServices,
    langcode: String,
}

impl std::fmt::Debug for FieldDeleteForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FieldDeleteForm")
    }
}

#[async_trait]
impl FormInterface for FieldDeleteForm {
    fn form_id(&self) -> String {
        "field_config_delete_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let label = php::str_of(&self.field, "label");
        set(
            &mut form,
            "#title",
            tr(
                "Are you sure you want to delete the field %field?",
                &[("%field", Value::str(&label))],
            ),
        );
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("confirmation"),
        );
        set(
            &mut form,
            "description",
            Value::Array(arr(&[(
                "#markup",
                tr("This action cannot be undone.", &[]),
            )])),
        );
        if !self.updates.is_empty() {
            let mut entities = arr(&[
                ("#type", Value::str("details")),
                ("#title", tr("Configuration updates", &[])),
                (
                    "#description",
                    tr("The listed configuration will be updated.", &[]),
                ),
                ("#open", Value::Bool(true)),
                ("#access", Value::Bool(true)),
            ]);
            let mut kinds: Vec<(String, Vec<String>)> = Vec::new();
            for (kind, l) in &self.updates {
                match kinds.iter_mut().find(|(k, _)| k == kind) {
                    Some((_, items)) => items.push(l.clone()),
                    None => kinds.push((kind.clone(), vec![l.clone()])),
                }
            }
            for (kind, mut labels) in kinds {
                labels.sort();
                let mut items = PhpArray::new();
                for l in &labels {
                    items.push(Value::str(l));
                }
                entities.insert(
                    kind.to_lowercase().replace(' ', "_").as_str(),
                    Value::Array(arr(&[
                        ("#theme", Value::str("item_list")),
                        ("#title", Value::str(&kind)),
                        ("#items", Value::Array(items)),
                    ])),
                );
            }
            set(&mut form, "entity_updates", Value::Array(entities));
        }
        set(
            &mut form,
            "confirm",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                ("#value", Value::Int(1)),
            ])),
        );
        set(&mut form, "#theme", Value::str("confirm_form"));
        let cancel = self.target.url("entity.", ".field_ui_fields", &[]);
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", tr("Delete", &[])),
                ("#submit", list(&["::submitForm"])),
                ("#button_type", Value::str("primary")),
                ("#weight", Value::Int(5)),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["button--danger"]))])),
                ),
            ])),
        );
        actions.insert(
            "cancel",
            Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", tr("Cancel", &[])),
                (
                    "#attributes",
                    Value::Array(arr(&[(
                        "class",
                        list(&["button", "dialog-cancel", "button--secondary"]),
                    )])),
                ),
                ("#url", rupal_theme::values::url_value(&cancel)),
                ("#weight", Value::Int(10)),
            ])),
        );
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let conn = &self.services.conn;
        let et = self.target.entity_type.as_str();
        let bundle = self.target.bundle.as_str();
        let name = php::str_of(&self.field, "field_name");
        let fields = self.target.config_fields(conn).await.map_err(form_err)?;
        let mut displays = Vec::new();
        for context in [DisplayContext::Form, DisplayContext::View] {
            for display in crud::list_config(conn, &format!("{}{et}.{bundle}.", context.prefix()))
                .await
                .map_err(form_err)?
            {
                let mode = display.rsplit('.').next().unwrap_or("default").to_owned();
                let spec = self.target.display_spec(
                    context,
                    &mode,
                    fields.clone(),
                    &self.langcode,
                    self.timezone,
                );
                displays.push(EntityDisplay::load(conn, spec).await.map_err(form_err)?);
            }
        }
        crud::delete_field(conn, displays, et, bundle, &name)
            .await
            .map_err(form_err)?;
        ctx.messenger.add_message(
            tr(
                "The field %field has been deleted from the %type %source_label.",
                &[
                    ("%field", Value::str(&php::str_of(&self.field, "label"))),
                    ("%type", Value::str(&self.bundle_label)),
                    ("%source_label", tr(self.target.source_label(), &[])),
                ],
            ),
            "status",
        );
        state.set_redirect(
            &self.target.route("entity.", ".field_ui_fields"),
            self.target.param_array(&[]),
        );
        // "Fields are purged on cron. [...] a single call to purgeBatch()
        // will remove it": FieldPurger::purgeBatch(10).
        rupal_field::purge::purge_batch(conn, 10, None)
            .await
            .map_err(form_err)?;
        Ok(())
    }
}

/// `entity_form.field_config.delete` (`entity.field_config.<type>_field_delete_form`).
#[plugin(Controller, id = "entity_form.field_config.delete", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.field_config.delete"),
})]
#[derive(Debug)]
pub struct FieldDeleteController;

impl CreatePlugin<Controller> for FieldDeleteController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for FieldDeleteController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented("needs the request".into()))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let target = Target::of(ctx)?;
            let (field, _) = field_of(ctx)?;
            let label = target.bundle_label(&ctx.config);
            let et = target.entity_type.clone();
            let b = target.bundle.clone();
            // LayoutBuilderEntityViewDisplay::label(): "@bundle @label" (the
            // plural label of the entity type), whatever the mode.
            let layout_builder = ctx.modules.iter().any(|m| m == "layout_builder");
            let plural = match et.as_str() {
                "node" => "content items",
                "user" => "users",
                "block_content" => "content blocks",
                "media" => "media items",
                _ => "taxonomy terms",
            };
            let mut updates = Vec::new();
            for (kind, prefix) in [
                ("Entity form display", "core.entity_form_display."),
                ("Entity view display", "core.entity_view_display."),
            ] {
                for (n, _) in ctx.config.with_prefix(&format!("{prefix}{et}.{b}.")) {
                    let mode = n.rsplit('.').next().unwrap_or("default");
                    let l = if kind == "Entity view display" && layout_builder {
                        format!("{label} {plural}")
                    } else {
                        format!("{et}.{b}.{mode}")
                    };
                    updates.push((kind.to_owned(), l));
                }
            }
            let form = FieldDeleteForm {
                bundle_label: label,
                timezone: timezone_configurable(&ctx.config),
                target,
                field,
                updates,
                services: request.services.clone(),
                langcode: langcode(ctx),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            run(&form, fctx).await
        })
    }
}

/// `FieldStorageAddController::resetField()`: the tempstore entry of the
/// field goes, then the field type choice.
#[plugin(Controller, id = "Drupal\\field_ui\\Controller\\FieldStorageAddController.resetField", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\field_ui\\Controller\\FieldStorageAddController::resetField"),
})]
#[derive(Debug)]
pub struct ResetAddController;

impl CreatePlugin<Controller> for ResetAddController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ResetAddController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented("needs the request".into()))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let target = Target::of(ctx)?;
            let name = ctx.request.raw_parameter("field_name").unwrap_or_default();
            tempstore(&request.services, ctx.account.uid)
                .delete(&format!("{}:{name}", target.entity_type))
                .await
                .map_err(setup)?;
            crate::pages::add_links_page(ctx, request, &target)
        })
    }
}

/// One re-usable field storage (`getExistingFieldStorageOptions()`).
#[derive(Debug, Clone)]
struct ReuseOption {
    field_name: String,
    /// The field type label.
    field_type: String,
    /// `getStorageSettingsSummary()` + the cardinality + "Used in".
    summary: Vec<Value>,
}

/// `FieldStorageReuseForm`.
#[derive(Clone)]
pub struct ReuseForm {
    target: Target,
    options: Vec<ReuseOption>,
    timezone: bool,
    services: RequestServices,
    langcode: String,
}

impl std::fmt::Debug for ReuseForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReuseForm")
    }
}

impl ReuseForm {
    /// `reuseCallback()`.
    async fn reuse(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let conn = &self.services.conn;
        let et = self.target.entity_type.as_str();
        let field_name = state
            .triggering_element
            .as_ref()
            .map(|t| php::str_of(t, "#name"))
            .unwrap_or_default();
        if !self.options.iter().any(|o| o.field_name == field_name) {
            return Ok(());
        }
        let Some(storage) = crud::read_config(conn, &format!("field.storage.{et}.{field_name}"))
            .await
            .map_err(form_err)?
        else {
            return Ok(());
        };
        // getExistingFieldDefaults(): the first bundle (sorted) of the field.
        let mut fields: Vec<String> = crud::list_config(conn, &format!("field.field.{et}."))
            .await
            .map_err(form_err)?
            .into_iter()
            .filter(|n| n.ends_with(&format!(".{field_name}")))
            .collect();
        fields.sort();
        let existing = match fields.first() {
            Some(n) => crud::read_config(conn, n).await.map_err(form_err)?,
            None => None,
        };
        // The label of the first field the entity query finds (by ID).
        let label = existing
            .as_ref()
            .map_or_else(|| field_name.clone(), |f| php::str_of(f, "label"));
        let type_id = php::str_of(&storage, "type");
        let mut field = crud::new_field(
            et,
            &self.target.bundle,
            &field_name,
            &type_id,
            &label,
            &self.target.bundle_dependency(),
        )
        .map_err(form_err)?;
        let mut defaults: Vec<(DisplayContext, String, PhpArray)> = Vec::new();
        if let Some(existing) = &existing {
            for key in [
                "description",
                "settings",
                "required",
                "default_value",
                "default_value_callback",
            ] {
                if let Some(v) = existing.get(key) {
                    field.insert(key, v.clone());
                }
            }
            // The form and view display components of the existing bundle,
            // by mode.
            let existing_bundle = php::str_of(existing, "bundle");
            for context in [DisplayContext::Form, DisplayContext::View] {
                for name in crud::list_config(
                    conn,
                    &format!("{}{et}.{existing_bundle}.", context.prefix()),
                )
                .await
                .map_err(form_err)?
                {
                    let Some(d) = crud::read_config(conn, &name).await.map_err(form_err)? else {
                        continue;
                    };
                    if let Some(Value::Array(c)) = php::arr(&d, "content").get(field_name.as_str())
                    {
                        defaults.push((context, php::str_of(&d, "mode"), c.clone()));
                    }
                }
            }
        }
        crud::create_field(conn, field, &self.langcode)
            .await
            .map_err(form_err)?;
        self.target
            .rebuild_displays(conn, &self.langcode, self.timezone)
            .await
            .map_err(form_err)?;
        // configureEntityFormDisplay() / configureEntityViewDisplay().
        let fields = self.target.config_fields(conn).await.map_err(form_err)?;
        for context in [DisplayContext::Form, DisplayContext::View] {
            let mut modes: Vec<(String, PhpArray)> = defaults
                .iter()
                .filter(|(c, _, _)| *c == context)
                .map(|(_, m, o)| (m.clone(), o.clone()))
                .collect();
            let preconfigured = !modes.is_empty();
            if !preconfigured {
                modes.push(("default".to_owned(), PhpArray::new()));
            }
            for (mode, options) in modes {
                let spec = self.target.display_spec(
                    context,
                    &mode,
                    fields.clone(),
                    &self.langcode,
                    self.timezone,
                );
                let mut d = EntityDisplay::load(conn, spec).await.map_err(form_err)?;
                let enabled = !matches!(d.status(), Some(false));
                if preconfigured && !enabled {
                    continue;
                }
                d.set_component(&field_name, options);
                d.save(conn).await.map_err(form_err)?;
            }
        }
        let _ = ctx;
        let id = format!("{et}.{}.{field_name}", self.target.bundle);
        state.set_redirect(
            &self
                .target
                .route("entity.field_config.", "_field_edit_form"),
            self.target.param_array(&[("field_config", &id)]),
        );
        Ok(())
    }
}

#[async_trait]
impl FormInterface for ReuseForm {
    fn form_id(&self) -> String {
        "field_ui_field_storage_reuse_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        set(
            &mut form,
            "text",
            Value::Array(arr(&[(
                "#plain_text",
                tr(
                    "You can re-use a field from other sub-types of the same entity type. Re-using a field creates another usage of the same field storage.",
                    &[],
                ),
            )])),
        );
        set(
            &mut form,
            "search",
            Value::Array(arr(&[
                ("#type", Value::str("search")),
                ("#title", tr("Filter by field or field type", &[])),
                (
                    "#attributes",
                    Value::Array(arr(&[
                        ("class", list(&["js-table-filter-text"])),
                        ("data-table", Value::str(".js-reuse-table")),
                        ("autocomplete", Value::str("off")),
                    ])),
                ),
            ])),
        );
        let mut header = PhpArray::new();
        for h in ["Field", "Field Type", "Summary", "Operations"] {
            header.push(tr(h, &[]));
        }
        let mut table = arr(&[
            ("#type", Value::str("table")),
            ("#header", Value::Array(header)),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["js-reuse-table"]))])),
            ),
        ]);
        for (i, o) in self.options.iter().enumerate() {
            let mut items = PhpArray::new();
            for s in &o.summary {
                items.push(s.clone());
            }
            let row = arr(&[
                (
                    "#attributes",
                    Value::Array(arr(&[("data-field-id", Value::str(&o.field_name))])),
                ),
                (
                    "field",
                    Value::Array(arr(&[
                        ("#plain_text", Value::str(&o.field_name)),
                        ("#type", Value::str("item")),
                    ])),
                ),
                (
                    "field_type",
                    Value::Array(arr(&[
                        ("#plain_text", Value::str(&o.field_type)),
                        ("#type", Value::str("item")),
                    ])),
                ),
                (
                    "summary",
                    Value::Array(arr(&[
                        ("#theme", Value::str("item_list")),
                        ("#items", Value::Array(items)),
                        (
                            "#attributes",
                            Value::Array(arr(&[("class", list(&["field-settings-summary-cell"]))])),
                        ),
                    ])),
                ),
                (
                    "operations",
                    Value::Array(arr(&[
                        ("#type", Value::str("submit")),
                        ("#name", Value::str(&o.field_name)),
                        ("#value", tr("Re-use", &[])),
                        (
                            "#wrapper_attributes",
                            Value::Array(arr(&[("colspan", Value::Int(5))])),
                        ),
                        (
                            "#attributes",
                            Value::Array(arr(&[
                                ("class", list(&["button", "button--small", "use-ajax"])),
                                (
                                    "aria-label",
                                    tr(
                                        "Re-use @field_name",
                                        &[("@field_name", Value::str(&o.field_name))],
                                    ),
                                ),
                                ("data-dialog-type", Value::str("modal")),
                            ])),
                        ),
                        ("#submit", list(&["::reuseCallback"])),
                    ])),
                ),
            ]);
            table.insert(i as i64, Value::Array(row));
        }
        set(
            &mut form,
            "add",
            Value::Array(arr(&[
                ("#type", Value::str("container")),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["form--inline", "clearfix"]))])),
                ),
                ("table", Value::Array(table)),
            ])),
        );
        set(
            &mut form,
            "#attached",
            Value::Array(arr(&[("library", list(&["field_ui/drupal.field_ui"]))])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        // No-op: each button has its own handler (reuseCallback()).
        Ok(())
    }

    async fn call_method(
        &self,
        name: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match name {
            "reuseCallback" => self.reuse(state, ctx).await,
            "submitForm" => self.submit_form(form, state, ctx).await,
            "validateForm" => Ok(()),
            other => Err(rupal_form::FormError::UnknownCallback(other.to_owned())),
        }
    }
}

/// `\Drupal\field_ui\Form\FieldStorageReuseForm` (`field_ui.field_storage_config_reuse_<type>`).
#[plugin(Controller, id = "Drupal\\field_ui\\Form\\FieldStorageReuseForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\field_ui\\Form\\FieldStorageReuseForm"),
})]
#[derive(Debug)]
pub struct ReuseController;

impl CreatePlugin<Controller> for ReuseController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ReuseController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented("needs the request".into()))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let target = Target::of(ctx)?;
            let et = target.entity_type.clone();
            let prefix = format!("field.storage.{et}.");
            let mut options: Vec<ReuseOption> = Vec::new();
            for (name, storage) in ctx.config.with_prefix(&prefix) {
                let field_name = name.trim_start_matches(prefix.as_str()).to_owned();
                let type_id = php::str_of(storage, "type");
                let Some(info) = rupal_entity::field_type::field_type(&type_id) else {
                    continue;
                };
                let locked = matches!(storage.get("locked"), Some(Value::Bool(true)));
                // The bundles of the storage (`getBundles()`).
                let mut bundles: Vec<String> = ctx
                    .config
                    .with_prefix(&format!("field.field.{et}."))
                    .filter(|(_, f)| php::str_of(f, "field_name") == field_name)
                    .map(|(_, f)| php::str_of(f, "bundle"))
                    .collect();
                if locked || info.no_ui || bundles.contains(&target.bundle) {
                    continue;
                }
                bundles.sort();
                let mut summary: Vec<Value> = Vec::new();
                if type_id == "entity_reference" {
                    let target_type = php::str_of(&php::arr(storage, "settings"), "target_type");
                    summary.push(Value::str(&format!(
                        "Reference type: {}",
                        crate::pages::entity_type_label(&target_type)
                    )));
                }
                let cardinality = storage
                    .get("cardinality")
                    .and_then(Value::as_int)
                    .unwrap_or(1);
                summary.push(if cardinality == -1 {
                    tr("Unlimited", &[])
                } else {
                    // `new PluralTranslatableMarkup(1, ...)`: always the
                    // singular form, with `@cardinality`.
                    let form = rupal_string_translation::format_plural(
                        1.0,
                        "Single value",
                        "Multiple values: @cardinality",
                        "",
                        None,
                    );
                    Value::str(&php::format(
                        &form,
                        &[("@cardinality", Value::Int(cardinality))],
                    ))
                });
                let mut labels: Vec<String> = bundles
                    .iter()
                    .map(|b| {
                        Target::new(&et, b)
                            .map_or_else(|| b.clone(), |t| t.bundle_label(&ctx.config))
                    })
                    .collect();
                labels.sort();
                summary.push(tr(
                    "Used in: @list",
                    &[("@list", Value::str(&labels.join(", ")))],
                ));
                options.push(ReuseOption {
                    field_name,
                    field_type: info.label.to_string(),
                    summary,
                });
            }
            // asort(): by field type label, then field name.
            options.sort_by(|a, b| {
                a.field_type
                    .cmp(&b.field_type)
                    .then_with(|| a.field_name.cmp(&b.field_name))
            });
            let form = ReuseForm {
                timezone: timezone_configurable(&ctx.config),
                target,
                options,
                services: request.services.clone(),
                langcode: langcode(ctx),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            run(&form, fctx).await
        })
    }
}
