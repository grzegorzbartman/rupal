//! The display mode forms: the entity type choice of
//! `EntityDisplayModeController::viewModeTypeSelection()`/
//! `formModeTypeSelection()`, `EntityDisplayModeAddForm`/`EditForm`
//! (`EntityDisplayModeFormBase`: label, description, machine name, the
//! bundles that get a display of the mode) and
//! `EntityDisplayModeDeleteForm`.
//!
//! A checked bundle gets a copy of its default display
//! (`createCopy($mode)`); an unchecked one loses its display of the mode.
//! Only node bundles have Rupal displays specs here: checking a bundle of
//! another entity type answers 501.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_field::crud::{self, DisplayContext, EntityDisplay};
use rupal_form::php::{key_str, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::{self, arr, list, text};
use rupal_page::config_entity::{self, LogContext};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

use crate::lists::FIELDABLE;

/// `view` or `form`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeKind {
    /// `entity_view_mode`.
    View,
    /// `entity_form_mode`.
    Form,
}

impl ModeKind {
    fn name(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::Form => "form",
        }
    }

    fn entity_type(self) -> &'static str {
        match self {
            Self::View => "entity_view_mode",
            Self::Form => "entity_form_mode",
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::View => "core.entity_view_mode.",
            Self::Form => "core.entity_form_mode.",
        }
    }

    fn singular(self) -> &'static str {
        match self {
            Self::View => "view mode",
            Self::Form => "form mode",
        }
    }

    fn plural(self) -> &'static str {
        match self {
            Self::View => "view modes",
            Self::Form => "form modes",
        }
    }

    fn collection(self) -> &'static str {
        match self {
            Self::View => "entity.entity_view_mode.collection",
            Self::Form => "entity.entity_form_mode.collection",
        }
    }

    fn context(self) -> DisplayContext {
        match self {
            Self::View => DisplayContext::View,
            Self::Form => DisplayContext::Form,
        }
    }
}

fn entity_label(id: &str) -> String {
    rupal_entity::entity_type::entity_type(id).map_or_else(|| id.to_owned(), |t| t.label.to_owned())
}

/// The fieldable entity types of the enabled modules, `node` first
/// (`viewModeTypeSelection()`).
fn target_types(ctx: &PageContext) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = FIELDABLE
        .iter()
        .map(|(t, _)| *t)
        .filter(|t| {
            rupal_entity::entity_type::entity_type(t).is_some_and(|d| ctx.module_exists(d.provider))
        })
        .collect();
    if let Some(i) = out.iter().position(|t| *t == "node") {
        let node = out.remove(i);
        out.insert(0, node);
    }
    out
}

/// The bundles of an entity type: (ID, label) in ID order.
async fn bundles(
    conn: &Arc<rupal_database::Connection>,
    entity_type: &str,
) -> Result<Vec<(String, String)>, PageError> {
    let Some((_, info)) = FIELDABLE.iter().find(|(t, _)| *t == entity_type) else {
        return Ok(Vec::new());
    };
    let Some((prefix, _, label_key)) = info else {
        return Ok(vec![(entity_type.to_owned(), entity_label(entity_type))]);
    };
    let mut out: Vec<(String, String)> = admin_list::config_entities(conn, prefix)
        .await?
        .into_iter()
        .map(|(id, v)| {
            let label = text(v.get(*label_key));
            (id, label)
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// The path of a bundle's display overview of a mode (`getOverviewUrl()`).
fn overview_path(kind: ModeKind, entity_type: &str, bundle: &str, mode: &str) -> String {
    let base = match entity_type {
        "node" => format!("/admin/structure/types/manage/{bundle}"),
        "block_content" => format!("/admin/structure/block-content/manage/{bundle}"),
        "comment" => format!("/admin/structure/comment/manage/{bundle}"),
        "taxonomy_term" => format!("/admin/structure/taxonomy/manage/{bundle}/overview"),
        "media" => format!("/admin/structure/media/manage/{bundle}"),
        _ => "/admin/config/people/accounts".to_owned(),
    };
    match kind {
        ModeKind::View => format!("{base}/display/{mode}"),
        ModeKind::Form => format!("{base}/form-display/{mode}"),
    }
}

/// `viewModeTypeSelection()`/`formModeTypeSelection()`.
async fn type_selection(
    ctx: &PageContext,
    kind: ModeKind,
) -> Result<ControllerResponse, PageError> {
    let mut content = PhpArray::new();
    for t in target_types(ctx) {
        let url = format!("/admin/structure/display-modes/{}/add/{t}", kind.name());
        content.insert(
            t,
            Value::Array(arr(&[
                ("title", Value::str(&entity_label(t))),
                (
                    "url",
                    rupal_theme::values::url_value(&rupal_routing::Url {
                        target: rupal_routing::UrlTarget::Unrouted {
                            uri: format!("base:{}", url.trim_start_matches('/')),
                            external: false,
                        },
                        options: PhpArray::new(),
                    }),
                ),
            ])),
        );
    }
    admin_list::page(&arr(&[(
        "content",
        Value::Array(arr(&[
            ("#theme", Value::str("admin_block_content")),
            ("#content", Value::Array(content)),
        ])),
    )]))
}

rupal_page::request_controller!(
    /// `EntityDisplayModeController::viewModeTypeSelection` (`field_ui.entity_view_mode_add`).
    ViewModeTypeSelection,
    "Drupal\\field_ui\\Controller\\EntityDisplayModeController.viewModeTypeSelection",
    |ctx, _request| { type_selection(ctx, ModeKind::View).await }
);

rupal_page::request_controller!(
    /// `EntityDisplayModeController::formModeTypeSelection` (`field_ui.entity_form_mode_add`).
    FormModeTypeSelection,
    "Drupal\\field_ui\\Controller\\EntityDisplayModeController.formModeTypeSelection",
    |ctx, _request| { type_selection(ctx, ModeKind::Form).await }
);

/// `EntityDisplayModeAddForm`/`EntityDisplayModeEditForm`.
#[derive(Debug, Clone)]
pub struct DisplayModeForm {
    /// View or form mode.
    pub kind: ModeKind,
    /// The mode's values (empty for a new one).
    pub values: PhpArray,
    /// Whether the mode is new.
    pub is_new: bool,
    /// The target entity type.
    pub target: String,
    /// The target type's bundles (ID, label).
    pub bundles: Vec<(String, String)>,
    /// The bundles that have a display of the mode.
    pub enabled: Vec<String>,
    /// Layout Builder is enabled (`LayoutBuilderEntityViewDisplay`).
    pub layout_builder: bool,
    /// The site's default language.
    pub langcode: String,
    /// `timezone.user.configurable` (user's `timezone` extra field).
    pub timezone: bool,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
}

impl DisplayModeForm {
    fn exists_callback(&self) -> String {
        format!("{}::exists", self.kind.entity_type())
    }
}

#[async_trait]
impl FormInterface for DisplayModeForm {
    fn form_id(&self) -> String {
        format!(
            "{}_{}_form",
            self.kind.entity_type(),
            if self.is_new { "add" } else { "edit" }
        )
    }

    fn base_form_id(&self) -> Option<String> {
        Some(format!("{}_form", self.kind.entity_type()))
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let v = &self.values;
        let target_label = entity_label(&self.target);
        if self.is_new {
            form.insert(
                "#title",
                t(
                    "Add new @entity-type %label",
                    &[
                        ("@entity-type", Value::str(&target_label)),
                        ("%label", Value::str(self.kind.singular())),
                    ],
                ),
            );
        }
        form.insert(
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Name", &[])),
                ("#maxlength", Value::Int(100)),
                ("#default_value", Value::str(&text(v.get("label")))),
                ("#required", Value::Bool(true)),
            ])),
        );
        form.insert(
            "description",
            Value::Array(arr(&[
                ("#title", t("Description", &[])),
                ("#type", Value::str("textarea")),
                ("#default_value", Value::str(&text(v.get("description")))),
                (
                    "#description",
                    t(
                        "This text will be displayed on the @mode_label list page.",
                        &[("@mode_label", Value::str(self.kind.plural()))],
                    ),
                ),
            ])),
        );
        form.insert(
            "id",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                (
                    "#description",
                    t(
                        "A unique machine-readable name. Can only contain lowercase letters, numbers, and underscores.",
                        &[],
                    ),
                ),
                ("#disabled", Value::Bool(!self.is_new)),
                ("#default_value", Value::str(&text(v.get("id")))),
                (
                    "#field_prefix",
                    Value::str(&if self.is_new {
                        format!("{}.", self.target)
                    } else {
                        String::new()
                    }),
                ),
                (
                    "#machine_name",
                    Value::Array(arr(&[
                        ("exists", Value::str(&self.exists_callback())),
                        (
                            "replace_pattern",
                            Value::str(if self.is_new {
                                "[^a-z0-9_]+"
                            } else {
                                "[^a-z0-9_.]+"
                            }),
                        ),
                    ])),
                ),
            ])),
        );
        let mut options = PhpArray::new();
        for (id, label) in &self.bundles {
            options.insert(id.as_str(), Value::str(label));
        }
        let mut defaults = PhpArray::new();
        for b in &self.enabled {
            defaults.insert(b.as_str(), Value::str(b));
        }
        form.insert(
            "bundles_by_entity",
            Value::Array(arr(&[
                ("#type", Value::str("checkboxes")),
                (
                    "#title",
                    t(
                        "Enable this @display-mode for the following @bundle-label types:",
                        &[
                            ("@display-mode", Value::str(self.kind.singular())),
                            ("@bundle-label", Value::str(&target_label)),
                        ],
                    ),
                ),
                (
                    "#description",
                    t(
                        "This @display-mode will still be available for the rest of the @bundle-label types if not checked here, but it will not be enabled by default.",
                        &[
                            ("@bundle-label", Value::str(&target_label)),
                            ("@display-mode", Value::str(self.kind.singular())),
                        ],
                    ),
                ),
                ("#options", Value::Array(options)),
                ("#default_value", Value::Array(defaults)),
            ])),
        );
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        // EntityDisplayModeAddForm::validateForm(): the full ID.
        if self.is_new && !state.any_errors {
            let id = text(state.get_value("id"));
            state.set_value("id", Value::str(&format!("{}.{id}", self.target)));
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let db = |e: String| rupal_form::FormError::Database(e);
        let conn = &self.conn;
        let mut values = self.values.clone();
        let id = if self.is_new {
            text(state.get_value("id"))
        } else {
            text(values.get("id"))
        };
        let label = text(state.get_value("label"));
        values.insert("id", Value::str(&id));
        values.insert("label", Value::str(&label));
        // `EntityDisplayModeBase::$description` is NULL when empty.
        let description = text(state.get_value("description"));
        values.insert(
            "description",
            if description.is_empty() {
                Value::Null
            } else {
                Value::str(&description)
            },
        );
        if self.is_new {
            values.insert("targetEntityType", Value::str(&self.target));
            values.insert("cache", Value::Bool(true));
        }
        // calculateDependencies(): the provider of the target type.
        if let Some(provider) =
            rupal_entity::entity_type::entity_type(&self.target).map(|d| d.provider)
            && provider != "core"
        {
            values.insert(
                "dependencies",
                Value::Array(arr(&[("module", list(&[provider]))])),
            );
        }
        let langcode = if self.is_new {
            self.langcode.clone()
        } else {
            text(values.get("langcode"))
        };
        // EntityDisplayModeFormBase::save(): the message first.
        ctx.messenger.add_message(
            t(
                "Saved the %label @entity-type.",
                &[
                    ("%label", Value::str(&label)),
                    ("@entity-type", Value::str(self.kind.singular())),
                ],
            ),
            "status",
        );
        config_entity::save(
            conn,
            self.kind.entity_type(),
            values,
            &langcode,
            self.is_new,
        )
        .await
        .map_err(db)?;
        state.set_redirect(self.kind.collection(), PhpArray::new());
        let mode = id
            .split_once('.')
            .map_or(id.as_str(), |(_, m)| m)
            .to_owned();
        let selected = state
            .get_value("bundles_by_entity")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let context = self.kind.context();
        for (bundle, value) in selected.iter() {
            let bundle = key_str(bundle);
            let name = format!("{}{}.{bundle}.{mode}", context.prefix(), self.target);
            let exists = crud::read_config(conn, &name)
                .await
                .map_err(|e| db(e.to_string()))?
                .is_some();
            if admin_list::truthy(Some(value)) {
                if !exists {
                    let Some(target) = crate::Target::new(&self.target, &bundle) else {
                        return Err(rupal_form::FormError::NotImplemented(format!(
                            "a {} display of a {} bundle (only the display specs of node, user, block_content and taxonomy_term are ported)",
                            self.kind.name(),
                            self.target
                        )));
                    };
                    let fields = target
                        .config_fields(conn)
                        .await
                        .map_err(|e| db(e.to_string()))?;
                    let spec = |m: &str| {
                        target.display_spec(
                            context,
                            m,
                            fields.clone(),
                            &self.langcode,
                            self.timezone,
                        )
                    };
                    let default = EntityDisplay::load(conn, spec("default"))
                        .await
                        .map_err(|e| db(e.to_string()))?;
                    let mut copy = default.create_copy(spec(&mode));
                    // LayoutBuilderEntityViewDisplay::createCopy(): no
                    // sections, Layout Builder disabled.
                    if self.layout_builder && context == DisplayContext::View {
                        reset_layout_builder(&mut copy);
                    }
                    copy.save(conn).await.map_err(|e| db(e.to_string()))?;
                }
                let bundle_label = self
                    .bundles
                    .iter()
                    .find(|(b, _)| *b == bundle)
                    .map_or(bundle.clone(), |(_, l)| l.clone());
                ctx.messenger.add_message(
                    t(
                        "<a href=\":url\">Configure the %display_mode_label %mode mode for %bundle_label</a>.",
                        &[
                            ("%mode", Value::str(self.kind.name())),
                            ("%display_mode_label", Value::str(&label)),
                            ("%bundle_label", Value::str(&bundle_label)),
                            (
                                ":url",
                                Value::str(&overview_path(self.kind, &self.target, &bundle, &mode)),
                            ),
                        ],
                    ),
                    "status",
                );
            } else if exists {
                crud::delete_config(conn, &name)
                    .await
                    .map_err(|e| db(e.to_string()))?;
                crud::invalidate(
                    conn,
                    &[&format!("config:{}_display_list", context_name(context))],
                )
                .await
                .map_err(|e| db(e.to_string()))?;
            }
        }
        Ok(())
    }
}

fn context_name(context: DisplayContext) -> &'static str {
    match context {
        DisplayContext::Form => "entity_form",
        DisplayContext::View => "entity_view",
    }
}

async fn load_mode(
    ctx: &PageContext,
    request: &ControllerRequest,
    kind: ModeKind,
) -> Result<(String, PhpArray), PageError> {
    let id = ctx
        .request
        .raw_parameter(kind.entity_type())
        .ok_or(PageError::NotFound)?
        .to_owned();
    let values =
        admin_list::config_object(&request.services.conn, &format!("{}{id}", kind.prefix()))
            .await?
            .ok_or(PageError::NotFound)?;
    Ok((id, values))
}

async fn form_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    kind: ModeKind,
    is_new: bool,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let (values, target) = if is_new {
        let target = ctx
            .request
            .raw_parameter("entity_type_id")
            .ok_or(PageError::NotFound)?
            .to_owned();
        // EntityDisplayModeAddForm::prepareEntity(): a fieldable type.
        if !target_types(ctx).contains(&target.as_str()) {
            return Err(PageError::NotFound);
        }
        (PhpArray::new(), target)
    } else {
        let (_, values) = load_mode(ctx, request, kind).await?;
        let target = text(values.get("targetEntityType"));
        (values, target)
    };
    let bundles = bundles(conn, &target).await?;
    let mut enabled = Vec::new();
    if !is_new {
        let id = text(values.get("id"));
        let mode = id.split_once('.').map_or(id.as_str(), |(_, m)| m);
        for (b, _) in &bundles {
            let name = format!("{}{target}.{b}.{mode}", kind.context().prefix());
            if admin_list::config_object(conn, &name).await?.is_some() {
                enabled.push(b.clone());
            }
        }
    }
    let form = DisplayModeForm {
        kind,
        values,
        is_new,
        target: target.clone(),
        bundles,
        enabled,
        layout_builder: ctx.module_exists("layout_builder"),
        langcode: crate::langcode(ctx),
        timezone: crate::bundles::timezone_configurable(&ctx.config),
        conn: Arc::clone(conn),
    };
    // EntityDisplayModeFormBase::exists(): `default` and used IDs.
    let existing: Vec<String> = admin_list::config_entities(conn, kind.prefix())
        .await?
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let mut fctx = rupal_page::form::form_context(ctx, request);
    let mut callbacks = (*fctx.callbacks).clone();
    callbacks.exists(&form.exists_callback(), move |v| {
        v == "default" || existing.iter().any(|e| *e == format!("{target}.{v}"))
    });
    fctx.callbacks = Arc::new(callbacks);
    rupal_page::form::run_form(&form, fctx).await
}

macro_rules! mode_controllers {
    ($kind:expr, $add:ident, $add_id:literal, $edit:ident, $edit_id:literal, $delete:ident, $delete_id:literal) => {
        rupal_page::request_controller!(
            /// The add form of a display mode.
            $add,
            $add_id,
            |ctx, request| { form_page(ctx, request, $kind, true).await }
        );
        rupal_page::request_controller!(
            /// The edit form of a display mode.
            $edit,
            $edit_id,
            |ctx, request| { form_page(ctx, request, $kind, false).await }
        );
        rupal_page::request_controller!(
            /// `EntityDisplayModeDeleteForm`.
            $delete,
            $delete_id,
            |ctx, request| {
                let (id, values) = load_mode(ctx, request, $kind).await?;
                let form = DisplayModeDeleteForm {
                    kind: $kind,
                    id,
                    label: text(values.get("label")),
                    target: text(values.get("targetEntityType")),
                    conn: Arc::clone(&request.services.conn),
                    log: LogContext::of(ctx, request),
                };
                admin_list::form(&form, ctx, request).await
            }
        );
    };
}

mode_controllers!(
    ModeKind::View,
    ViewModeAddController,
    "entity_form.entity_view_mode.add",
    ViewModeEditController,
    "entity_form.entity_view_mode.edit",
    ViewModeDeleteController,
    "entity_form.entity_view_mode.delete"
);

mode_controllers!(
    ModeKind::Form,
    FormModeAddController,
    "entity_form.entity_form_mode.add",
    FormModeEditController,
    "entity_form.entity_form_mode.edit",
    FormModeDeleteController,
    "entity_form.entity_form_mode.delete"
);

/// `EntityDisplayModeDeleteForm`: the mode and the displays of the mode
/// (they depend on it; `EntityDisplayBase::onDependencyRemoval()` deletes
/// them).
#[derive(Debug, Clone)]
pub struct DisplayModeDeleteForm {
    /// View or form mode.
    pub kind: ModeKind,
    /// The mode ID (`node.teaser`).
    pub id: String,
    /// The label.
    pub label: String,
    /// The target entity type.
    pub target: String,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
    /// The log context.
    pub log: LogContext,
}

#[async_trait]
impl FormInterface for DisplayModeDeleteForm {
    fn form_id(&self) -> String {
        format!("{}_delete_form", self.kind.entity_type())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let cancel = rupal_routing::Url::from_route(
            self.kind.collection(),
            PhpArray::new(),
            PhpArray::new(),
        );
        let mut form = config_entity::confirm_form(
            form,
            t(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str(self.kind.singular())),
                    ("%label", Value::str(&self.label)),
                ],
            ),
            t("Delete", &[]),
            &cancel,
        );
        form.insert(
            "description",
            Value::Array(arr(&[(
                "#markup",
                t(
                    "Deleting a @entity-type will cause any output still requesting to use that @entity-type to use the default display settings.",
                    &[("@entity-type", Value::str(self.kind.singular()))],
                ),
            )])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let db = |e: String| rupal_form::FormError::Database(e);
        let mode = self
            .id
            .split_once('.')
            .map_or(self.id.as_str(), |(_, m)| m)
            .to_owned();
        let context = self.kind.context();
        for name in crud::list_config(&self.conn, &format!("{}{}.", context.prefix(), self.target))
            .await
            .map_err(|e| db(e.to_string()))?
        {
            if name.ends_with(&format!(".{mode}")) {
                crud::delete_config(&self.conn, &name)
                    .await
                    .map_err(|e| db(e.to_string()))?;
            }
        }
        config_entity::delete(&self.conn, self.kind.entity_type(), &self.id)
            .await
            .map_err(db)?;
        crud::invalidate(
            &self.conn,
            &[&format!("config:{}_display_list", context_name(context))],
        )
        .await
        .map_err(|e| db(e.to_string()))?;
        ctx.messenger.add_message(
            t(
                "The @entity-type %label has been deleted.",
                &[
                    ("@entity-type", Value::str(self.kind.singular())),
                    ("%label", Value::str(&self.label)),
                ],
            ),
            "status",
        );
        self.log
            .log(
                &self.conn,
                rupal_logger::RfcLogLevel::Info,
                "core",
                "@entity-type %label has been deleted.",
                &[
                    ("@entity-type", self.kind.singular().to_owned()),
                    ("%label", self.label.clone()),
                ],
                "",
            )
            .await;
        state.set_redirect(self.kind.collection(), PhpArray::new());
        Ok(())
    }
}

/// `LayoutBuilderEntityViewDisplay::createCopy()`: the copy has no sections
/// and Layout Builder disabled (`enabled`, `allow_custom` in schema order).
pub fn reset_layout_builder(copy: &mut EntityDisplay) {
    copy.unset_third_party_setting("layout_builder", "sections");
    copy.set_third_party_setting("layout_builder", "allow_custom", Value::Bool(false));
    copy.set_third_party_setting("layout_builder", "enabled", Value::Bool(false));
    let mut lb = copy
        .third_party_settings()
        .get("layout_builder")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut sorted = PhpArray::new();
    for k in ["enabled", "allow_custom"] {
        if let Some(v) = lb.remove(k) {
            sorted.insert(k, v);
        }
    }
    for (k, v) in lb.iter() {
        sorted.insert(k.clone(), v.clone());
    }
    copy.unset_third_party_setting("layout_builder", "enabled");
    copy.unset_third_party_setting("layout_builder", "allow_custom");
    for (k, v) in sorted.iter() {
        copy.set_third_party_setting("layout_builder", &key_str(k), v.clone());
    }
}
