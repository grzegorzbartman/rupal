//! The vocabulary pages: `VocabularyListBuilder`
//! (`entity.taxonomy_vocabulary.collection`), `VocabularyForm` (add and
//! edit), `VocabularyDeleteForm` and `VocabularyResetForm`.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::admin_elements::{operations_element, table_element};
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::config_entity::LogContext;
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::{arr, dialog_attributes, form_err, list, route_url, setup, url_value};

/// A vocabulary (`taxonomy.vocabulary.<vid>`).
#[derive(Debug, Clone)]
pub struct Vocabulary {
    /// The stored config (or the defaults of a new one).
    pub values: PhpArray,
}

impl Vocabulary {
    /// `id()`.
    #[must_use]
    pub fn id(&self) -> String {
        php::str_of(&self.values, "vid")
    }

    /// `label()`.
    #[must_use]
    pub fn label(&self) -> String {
        php::str_of(&self.values, "name")
    }

    /// `getDescription()`.
    #[must_use]
    pub fn description(&self) -> String {
        php::str_of(&self.values, "description")
    }

    /// `getWeight()`.
    #[must_use]
    pub fn weight(&self) -> i64 {
        self.values
            .get("weight")
            .map_or(0, rupal_typed_data::php::to_int)
    }

    /// `shouldCreateNewRevision()`.
    #[must_use]
    pub fn new_revision(&self) -> bool {
        self.values
            .get("new_revision")
            .is_some_and(|v| !rupal_render::markup::php_empty(v))
    }
}

/// All vocabularies sorted like `ConfigEntityBase::sort()` (weight, then
/// label without case).
#[must_use]
pub fn vocabularies(ctx: &PageContext) -> Vec<Vocabulary> {
    let mut v: Vec<Vocabulary> = ctx
        .config
        .objects
        .iter()
        .filter(|(k, _)| k.starts_with("taxonomy.vocabulary."))
        .map(|(_, a)| Vocabulary { values: a.clone() })
        .collect();
    v.sort_by(|a, b| {
        a.weight()
            .cmp(&b.weight())
            .then_with(|| a.label().to_lowercase().cmp(&b.label().to_lowercase()))
    });
    v
}

/// The vocabulary of the route (`{taxonomy_vocabulary}`).
///
/// # Errors
///
/// No parameter or no such vocabulary.
pub fn route_vocabulary(ctx: &PageContext) -> Result<Vocabulary, PageError> {
    let vid = ctx
        .request
        .raw_parameter("taxonomy_vocabulary")
        .ok_or_else(|| setup("no taxonomy_vocabulary parameter"))?;
    ctx.config
        .objects
        .get(&format!("taxonomy.vocabulary.{vid}"))
        .map(|a| Vocabulary { values: a.clone() })
        .ok_or_else(|| setup(format!("vocabulary {vid} vanished")))
}

/// `VocabularyListBuilder::getDefaultOperations()` with field_ui's and
/// user's `hook_entity_operation()`, sorted by weight.
fn operations(ctx: &PageContext, v: &Vocabulary) -> PhpArray {
    let id = v.id();
    let label = v.label();
    let vid = || [("taxonomy_vocabulary", Value::str(&id))];
    let destination = || {
        arr(&[(
            "query",
            Value::Array(arr(&[(
                "destination",
                Value::str("/admin/structure/taxonomy"),
            )])),
        )])
    };
    let account = &ctx.account;
    let admin = account.has_permission("administer taxonomy");
    let mut ops: Vec<(i64, &str, PhpArray)> = Vec::new();
    let op = |title: &str, url: Value| arr(&[("title", t(title, &[])), ("url", url)]);
    if admin {
        let mut o = destination();
        o.insert(
            "attributes",
            Value::Array(arr(&[(
                "aria-label",
                t("Edit @label", &[("@label", Value::str(&label))]),
            )])),
        );
        ops.push((
            10,
            "edit",
            op(
                "Edit vocabulary",
                url_value("entity.taxonomy_vocabulary.edit_form", &vid(), o),
            ),
        ));
    }
    let mut delete = None;
    if admin {
        let mut o = destination();
        o.insert(
            "attributes",
            Value::Array(arr(&[(
                "aria-label",
                t("Delete @label", &[("@label", Value::str(&label))]),
            )])),
        );
        let mut d = op(
            "Delete vocabulary",
            url_value("entity.taxonomy_vocabulary.delete_form", &vid(), o),
        );
        d.insert("attributes", Value::Array(dialog_attributes(&["use-ajax"])));
        delete = Some(d);
    }
    // VocabularyAccessControlHandler: `access taxonomy overview`.
    if admin || account.has_permission("access taxonomy overview") {
        ops.push((
            0,
            "list",
            op(
                "List terms",
                url_value(
                    "entity.taxonomy_vocabulary.overview_form",
                    &vid(),
                    PhpArray::new(),
                ),
            ),
        ));
    }
    if admin || account.has_permission(&format!("create terms in {id}")) {
        ops.push((
            10,
            "add",
            op(
                "Add terms",
                url_value("entity.taxonomy_term.add_form", &vid(), PhpArray::new()),
            ),
        ));
    }
    if ctx.module_exists("field_ui") {
        for (w, key, title, perm, route) in [
            (
                15,
                "manage-fields",
                "Manage fields",
                "administer taxonomy_term fields",
                "entity.taxonomy_term.field_ui_fields",
            ),
            (
                20,
                "manage-form-display",
                "Manage form display",
                "administer taxonomy_term form display",
                "entity.entity_form_display.taxonomy_term.default",
            ),
            (
                25,
                "manage-display",
                "Manage display",
                "administer taxonomy_term display",
                "entity.entity_view_display_overview.taxonomy_term",
            ),
        ] {
            if account.has_permission(perm) {
                ops.push((w, key, op(title, url_value(route, &vid(), PhpArray::new()))));
            }
        }
    }
    if account.has_permission("administer permissions") {
        ops.push((
            50,
            "manage-permissions",
            op(
                "Manage permissions",
                url_value(
                    "entity.taxonomy_vocabulary.entity_permissions_form",
                    &vid(),
                    PhpArray::new(),
                ),
            ),
        ));
    }
    if let Some(d) = delete {
        ops.push((100, "delete", d));
    }
    // uasort() by weight (stable): edit (10) was added before add (10).
    ops.sort_by_key(|(w, _, _)| *w);
    let mut links = PhpArray::new();
    for (_, k, mut v) in ops {
        // EntityListBuilder::getOperations(): the weights stay in the links.
        let _ = v.remove("weight");
        links.insert(k, Value::Array(v));
    }
    links
}

fn header(weight: bool) -> PhpArray {
    let mut header = PhpArray::new();
    header.insert("label", t("Vocabulary name", &[]));
    header.insert("description", t("Description", &[]));
    if weight {
        header.insert("weight", t("Weight", &[]));
    }
    header.insert("operations", t("Operations", &[]));
    header
}

fn empty_text(ctx: &PageContext) -> Value {
    if ctx.account.has_permission("administer taxonomy") {
        t(
            "No vocabularies available. <a href=\":link\">Add vocabulary</a>.",
            &[(":link", Value::str("/admin/structure/taxonomy/add"))],
        )
    } else {
        t("No vocabularies available.", &[])
    }
}

/// `EntityListBuilder::render()` (one vocabulary or none: no weights).
fn list_table(ctx: &PageContext, vocabularies: &[Vocabulary]) -> PhpArray {
    let mut rows = PhpArray::new();
    for v in vocabularies {
        let mut row = PhpArray::new();
        row.insert("label", Value::str(&v.label()));
        row.insert(
            "description",
            Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[("#markup", Value::str(&v.description()))])),
            )])),
        );
        row.insert(
            "operations",
            Value::Array(arr(&[(
                "data",
                Value::Array(operations_element(operations(ctx, v), &ctx.theme)),
            )])),
        );
        rows.insert(v.id().as_str(), Value::Array(row));
    }
    let mut table = table_element(
        header(false),
        rows,
        empty_text(ctx),
        PhpArray::new(),
        &ctx.theme,
    );
    table.insert(
        "#cache",
        Value::Array(arr(&[
            ("contexts", list(&["user.permissions"])),
            ("tags", list(&["config:taxonomy_vocabulary_list"])),
        ])),
    );
    arr(&[("table", Value::Array(table))])
}

/// `taxonomy_overview_vocabularies` (`DraggableListBuilder::buildForm()`
/// with `VocabularyListBuilder::buildForm()`), for two or more vocabularies.
#[derive(Clone)]
pub struct VocabularyListForm {
    vocabularies: Vec<Vocabulary>,
    rows: Vec<PhpArray>,
    services: RequestServices,
}

impl std::fmt::Debug for VocabularyListForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VocabularyListForm")
    }
}

#[async_trait]
impl FormInterface for VocabularyListForm {
    fn form_id(&self) -> String {
        "taxonomy_overview_vocabularies".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut table = arr(&[
            ("#type", Value::str("table")),
            ("#header", Value::Array(header(true))),
            (
                "#empty",
                t(
                    "There are no @label yet.",
                    &[("@label", Value::str("vocabularies"))],
                ),
            ),
        ]);
        let mut drag = PhpArray::new();
        drag.push(Value::Array(arr(&[
            ("action", Value::str("order")),
            ("relationship", Value::str("sibling")),
            ("group", Value::str("weight")),
        ])));
        table.insert("#tabledrag", Value::Array(drag));
        let delta = if self.vocabularies.len() > 20 {
            i64::try_from(self.vocabularies.len().div_ceil(2)).unwrap_or(10)
        } else {
            10
        };
        for (v, ops) in self.vocabularies.iter().zip(&self.rows) {
            let mut row = PhpArray::new();
            row.insert(
                "#attributes",
                Value::Array(arr(&[("class", list(&["draggable"]))])),
            );
            row.insert("#weight", Value::Int(v.weight()));
            row.insert(
                "label",
                Value::Array(arr(&[("#plain_text", Value::str(&v.label()))])),
            );
            row.insert(
                "description",
                Value::Array(arr(&[(
                    "data",
                    Value::Array(arr(&[("#markup", Value::str(&v.description()))])),
                )])),
            );
            row.insert(
                "weight",
                Value::Array(arr(&[
                    ("#type", Value::str("weight")),
                    (
                        "#title",
                        t("Weight for @title", &[("@title", Value::str(&v.label()))]),
                    ),
                    ("#title_display", Value::str("invisible")),
                    ("#default_value", Value::Int(v.weight())),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["weight"]))])),
                    ),
                    ("#delta", Value::Int(delta)),
                ])),
            );
            row.insert("operations", Value::Array(ops.clone()));
            table.insert(v.id().as_str(), Value::Array(row));
        }
        table.insert(
            "#attributes",
            Value::Array(arr(&[("id", Value::str("taxonomy"))])),
        );
        form.insert("vocabularies", Value::Array(table));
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

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        // DraggableListBuilder::submitForm(): save each entity whose weight
        // changed.
        let values = match state.get_value("vocabularies") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        for v in &self.vocabularies {
            let Some(Value::Array(row)) = values.get(v.id().as_str()) else {
                continue;
            };
            let Some(w) = row.get("weight") else { continue };
            let w = rupal_typed_data::php::to_int(w);
            if w != v.weight() {
                let mut values = v.values.clone();
                values.insert("weight", Value::Int(w));
                rupal_field::crud::save_config_entity(
                    &self.services.conn,
                    "taxonomy_vocabulary",
                    values,
                    &php::str_of(&v.values, "langcode"),
                    false,
                )
                .await
                .map_err(form_err)?;
            }
        }
        ctx.messenger.add_message(
            t("The configuration options have been saved.", &[]),
            "status",
        );
        Ok(())
    }
}

/// `entity_list.taxonomy_vocabulary`.
#[plugin(Controller, id = "entity_list.taxonomy_vocabulary", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_list.taxonomy_vocabulary"),
})]
#[derive(Debug)]
pub struct VocabularyListController;

impl CreatePlugin<Controller> for VocabularyListController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for VocabularyListController {
    fn main_content(&self, ctx: &PageContext) -> Result<MainContent, PageError> {
        let v = vocabularies(ctx);
        if v.len() > 1 {
            return Err(needs_request());
        }
        Ok(MainContent {
            element: rupal_render::Element::from_php(&list_table(ctx, &v))?,
            title: None,
            parameters: Vec::new(),
        })
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let v = vocabularies(ctx);
            if v.len() <= 1 {
                return Ok(ControllerResponse::Page(Box::new(self.main_content(ctx)?)));
            }
            let rows = v
                .iter()
                .map(|v| operations_element(operations(ctx, v), &ctx.theme))
                .collect();
            let form = VocabularyListForm {
                vocabularies: v,
                rows,
                services: request.services.clone(),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

fn needs_request() -> PageError {
    PageError::NotImplemented("the taxonomy admin pages need the request".into())
}

/// `VocabularyForm` (add and edit).
#[derive(Clone)]
pub struct VocabularyForm {
    vocabulary: Vocabulary,
    is_new: bool,
    services: RequestServices,
    langcode: String,
    log: LogContext,
}

impl std::fmt::Debug for VocabularyForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VocabularyForm")
    }
}

/// The `exists` callback of the machine name (`VocabularyForm::exists()`).
const EXISTS: &str = "Drupal\\taxonomy\\VocabularyForm::exists";

#[async_trait]
impl FormInterface for VocabularyForm {
    fn form_id(&self) -> String {
        "taxonomy_vocabulary_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let v = &self.vocabulary;
        set(
            &mut form,
            "#title",
            t(
                if self.is_new {
                    "Add vocabulary"
                } else {
                    "Edit vocabulary"
                },
                &[],
            ),
        );
        if !self.is_new {
            // EntityForm::buildForm(): addCacheableDependency($form, $entity).
            let cache = php::arr_mut(&mut form, "#cache");
            php::push(
                cache,
                "tags",
                Value::str(&format!("config:taxonomy.vocabulary.{}", v.id())),
            );
            cache.insert("max-age", Value::Int(-1));
        }
        set(
            &mut form,
            "name",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Name", &[])),
                ("#default_value", Value::str(&v.label())),
                ("#maxlength", Value::Int(255)),
                ("#required", Value::Bool(true)),
            ])),
        );
        set(
            &mut form,
            "vid",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                ("#default_value", Value::str(&v.id())),
                ("#maxlength", Value::Int(32)),
                (
                    "#machine_name",
                    Value::Array(arr(&[
                        (
                            "exists",
                            list(&["Drupal\\taxonomy\\VocabularyForm", "exists"]),
                        ),
                        ("source", list(&["name"])),
                    ])),
                ),
                // BundleEntityFormBase::protectBundleIdElement().
                ("#disabled", Value::Bool(!self.is_new)),
            ])),
        );
        set(
            &mut form,
            "description",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Description", &[])),
                ("#default_value", Value::str(&v.description())),
            ])),
        );
        set(
            &mut form,
            "revision",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Create new revision", &[])),
                ("#default_value", Value::Bool(v.new_revision())),
                (
                    "#description",
                    t("Create a new revision by default for this vocabulary.", &[]),
                ),
            ])),
        );
        set(
            &mut form,
            "langcode",
            Value::Array(arr(&[
                ("#type", Value::str("language_select")),
                ("#title", t("Vocabulary language", &[])),
                ("#languages", Value::Int(3)),
                ("#default_value", Value::str(&self.langcode)),
            ])),
        );
        set(
            &mut form,
            "hierarchy",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", Value::str("0")),
            ])),
        );
        // EntityForm::actions().
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save", &[])),
                ("#submit", list(&["::submitForm", "::save"])),
                ("#button_type", Value::str("primary")),
                ("#weight", Value::Int(5)),
            ])),
        );
        if !self.is_new {
            // default_admin's formAlter(): the delete link as an action link.
            let attrs = dialog_attributes(&[
                "use-ajax",
                "action-link",
                "action-link--danger",
                "action-link--icon-trash",
            ]);
            actions.insert(
                "delete",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", t("Delete", &[])),
                    ("#access", Value::Bool(true)),
                    ("#attributes", Value::Array(attrs)),
                    (
                        "#url",
                        url_value(
                            "entity.taxonomy_vocabulary.delete_form",
                            &[("taxonomy_vocabulary", Value::str(&v.id()))],
                            PhpArray::new(),
                        ),
                    ),
                    ("#weight", Value::Int(10)),
                    // EntityForm::actions(): the modal dialog library.
                    (
                        "#attached",
                        Value::Array(arr(&[(
                            "library",
                            list(&[rupal_template::library_map::core::DRUPAL_DIALOG_AJAX]),
                        )])),
                    ),
                ])),
            );
        }
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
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
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "submitForm" => Ok(()),
            "validateForm" => self.validate_form(form, state, ctx).await,
            "save" => self.save(state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

impl VocabularyForm {
    /// `VocabularyForm::buildEntity()` + `save()`.
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let value = |k: &str| state.get_value(k).map(php::to_str).unwrap_or_default();
        let mut values = self.vocabulary.values.clone();
        let vid = if self.is_new {
            value("vid").trim().to_owned()
        } else {
            self.vocabulary.id()
        };
        let name = value("name").trim().to_owned();
        let description = value("description");
        values.insert("name", Value::str(&name));
        values.insert("vid", Value::str(&vid));
        values.insert(
            "description",
            if description.trim().is_empty() {
                Value::Null
            } else {
                Value::str(&description)
            },
        );
        let revision = value("revision");
        values.insert(
            "new_revision",
            Value::Bool(!revision.is_empty() && revision != "0"),
        );
        if !values.contains_key("weight") {
            values.insert("weight", Value::Int(0));
        }
        if !values.contains_key("dependencies") {
            values.insert("dependencies", Value::Array(PhpArray::new()));
        }
        rupal_field::crud::save_config_entity(
            &self.services.conn,
            "taxonomy_vocabulary",
            values,
            &self.langcode,
            self.is_new,
        )
        .await
        .map_err(form_err)?;
        let args = [("%name", Value::str(&name))];
        let params = arr(&[("taxonomy_vocabulary", Value::str(&vid))]);
        crate::log::vocabulary_saved(self.is_new, &name, &vid)
            .write(&self.log, &self.services.conn)
            .await;
        if self.is_new {
            ctx.messenger
                .add_message(t("Created new vocabulary %name.", &args), "status");
            state.set_redirect("entity.taxonomy_vocabulary.overview_form", params);
        } else {
            ctx.messenger
                .add_message(t("Updated vocabulary %name.", &args), "status");
            state.set_redirect("entity.taxonomy_vocabulary.collection", PhpArray::new());
        }
        state.set_value("vid", Value::str(&vid));
        state.set("vid", Value::str(&vid));
        Ok(())
    }
}

/// A delete or reset confirm form of a vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConfirmKind {
    Delete,
    Reset,
}

/// `VocabularyDeleteForm` and `VocabularyResetForm`.
#[derive(Clone)]
pub struct VocabularyConfirmForm {
    kind: ConfirmKind,
    vocabulary: Vocabulary,
    /// `addDependencyListsToForm()`: (entity type label, item labels) of the
    /// config that is updated.
    updates: Vec<DependencyGroup>,
    /// The same for the config that is deleted.
    deletes: Vec<DependencyGroup>,
    services: RequestServices,
    log: LogContext,
}

impl std::fmt::Debug for VocabularyConfirmForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VocabularyConfirmForm")
    }
}

/// One item list of `addDependencyListsToForm()`: the config entity type ID
/// (the element key), its label and the labels of the entities.
type DependencyGroup = (String, String, Vec<String>);

fn dependency_details(title: &str, description: &str, groups: &[DependencyGroup]) -> Value {
    let mut details = arr(&[
        ("#type", Value::str("details")),
        ("#title", t(title, &[])),
        ("#description", t(description, &[])),
        ("#open", Value::Bool(true)),
        ("#access", Value::Bool(true)),
    ]);
    for (key, label, items) in groups {
        let mut l = PhpArray::new();
        for i in items {
            l.push(Value::str(i));
        }
        details.insert(
            key.as_str(),
            Value::Array(arr(&[
                ("#theme", Value::str("item_list")),
                ("#title", Value::str(label)),
                ("#items", Value::Array(l)),
            ])),
        );
    }
    Value::Array(details)
}

#[async_trait]
impl FormInterface for VocabularyConfirmForm {
    fn form_id(&self) -> String {
        match self.kind {
            ConfirmKind::Delete => "taxonomy_vocabulary_confirm_delete".into(),
            ConfirmKind::Reset => "taxonomy_vocabulary_confirm_reset_alphabetical".into(),
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("taxonomy_vocabulary_confirm_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let v = &self.vocabulary;
        let cache = php::arr_mut(&mut form, "#cache");
        php::push(
            cache,
            "tags",
            Value::str(&format!("config:taxonomy.vocabulary.{}", v.id())),
        );
        cache.insert("max-age", Value::Int(-1));
        let (question, description, confirm) = match self.kind {
            ConfirmKind::Delete => (
                "Are you sure you want to delete the vocabulary %title?",
                "Deleting a vocabulary will delete all the terms in it. This action cannot be undone.",
                "Delete",
            ),
            ConfirmKind::Reset => (
                "Are you sure you want to reset the vocabulary %title to alphabetical order?",
                "Resetting a vocabulary will discard all custom ordering and sort items alphabetically.",
                "Reset to alphabetical",
            ),
        };
        set(
            &mut form,
            "#title",
            t(question, &[("%title", Value::str(&v.label()))]),
        );
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("confirmation"),
        );
        set(
            &mut form,
            "description",
            Value::Array(arr(&[("#markup", t(description, &[]))])),
        );
        set(
            &mut form,
            "confirm",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                ("#value", Value::Int(1)),
            ])),
        );
        if self.kind == ConfirmKind::Delete {
            // EntityDeleteFormTrait::buildForm(): addDependencyListsToForm().
            if !self.updates.is_empty() {
                set(
                    &mut form,
                    "entity_updates",
                    dependency_details(
                        "Configuration updates",
                        "The listed configuration will be updated.",
                        &self.updates,
                    ),
                );
            }
            if !self.deletes.is_empty() {
                set(
                    &mut form,
                    "entity_deletes",
                    dependency_details(
                        "Configuration deletions",
                        "The listed configuration will be deleted.",
                        &self.deletes,
                    ),
                );
            }
        }
        set(&mut form, "#theme", Value::str("confirm_form"));
        let cancel = match self.kind {
            ConfirmKind::Delete => route_url(
                "entity.taxonomy_vocabulary.collection",
                &[],
                PhpArray::new(),
            ),
            ConfirmKind::Reset => route_url(
                "entity.taxonomy_vocabulary.overview_form",
                &[("taxonomy_vocabulary", Value::str(&v.id()))],
                PhpArray::new(),
            ),
        };
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t(confirm, &[])),
                ("#submit", list(&["::submitForm"])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        actions.insert(
            "cancel",
            Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", t("Cancel", &[])),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["button", "dialog-cancel"]))])),
                ),
                ("#url", rupal_theme::values::url_value(&cancel)),
                (
                    "#cache",
                    Value::Array(arr(&[("contexts", list(&["url.query_args:destination"]))])),
                ),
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
        let v = &self.vocabulary;
        let conn = &self.services.conn;
        let args = [("%name", Value::str(&v.label()))];
        match self.kind {
            ConfirmKind::Reset => {
                // TermStorage::resetWeights().
                conn.query(
                    "UPDATE {taxonomy_term_field_data} SET [weight] = 0 WHERE [vid] = :vid",
                    &rupal_database::args![":vid" => v.id()],
                )
                .await
                .map_err(form_err)?;
                // The terms' entity cache items (PHP's `resetWeights()`
                // leaves its own items stale).
                rupal_entity::memory_cache::reset_cache_all(conn, "taxonomy_term").await;
                crate::invalidate(conn, &["taxonomy_term_list".to_owned()]).await;
                ctx.messenger.add_message(
                    t("Reset vocabulary %name to alphabetical order.", &args),
                    "status",
                );
                crate::log::vocabulary_reset(&v.label())
                    .write(&self.log, conn)
                    .await;
                state.set_redirect(
                    "entity.taxonomy_vocabulary.overview_form",
                    arr(&[("taxonomy_vocabulary", Value::str(&v.id()))]),
                );
            }
            ConfirmKind::Delete => {
                delete_vocabulary(&self.services, v)
                    .await
                    .map_err(form_err)?;
                ctx.messenger
                    .add_message(t("Deleted vocabulary %name.", &args), "status");
                crate::log::vocabulary_deleted(&v.label())
                    .write(&self.log, conn)
                    .await;
                state.set_redirect("entity.taxonomy_vocabulary.collection", PhpArray::new());
            }
        }
        Ok(())
    }
}

/// `Vocabulary::delete()`: the terms of the vocabulary
/// (`Vocabulary::postDelete()`), the config that depends on it
/// (`ConfigManager::uninstall()`-like: entity reference fields drop the
/// target bundle, `onDependencyRemoval()`; other dependents are deleted),
/// then the vocabulary.
async fn delete_vocabulary(services: &RequestServices, v: &Vocabulary) -> Result<(), String> {
    let conn = &services.conn;
    let vid = v.id();
    let rows = conn
        .fetch_all(
            "SELECT [tid] FROM {taxonomy_term_data} WHERE [vid] = :vid",
            &rupal_database::args![":vid" => vid.clone()],
        )
        .await
        .map_err(|e| e.to_string())?;
    for row in rows {
        if let Some(tid) = row.get("tid").and_then(rupal_database::Value::as_i64) {
            crate::term::delete_term_rows(services, tid).await?;
        }
    }
    let dependency = format!("taxonomy.vocabulary.{vid}");
    let (updates, deletes) = dependents(conn, &dependency).await?;
    for (name, mut data) in updates {
        drop_target_bundle(&mut data, &vid);
        rupal_field::crud::save_config_entity(
            conn,
            "field_config",
            data,
            &php::str_of(&v.values, "langcode"),
            false,
        )
        .await
        .map_err(|e| e.to_string())?;
        let _ = name;
    }
    for name in deletes {
        rupal_field::crud::delete_config(conn, &name)
            .await
            .map_err(|e| e.to_string())?;
    }
    rupal_field::crud::delete_config(conn, &dependency)
        .await
        .map_err(|e| e.to_string())?;
    crate::invalidate(
        conn,
        &[
            "config:taxonomy_vocabulary_list".to_owned(),
            "taxonomy_term_list".to_owned(),
            "entity_field_info".to_owned(),
            "entity_bundles".to_owned(),
        ],
    )
    .await;
    Ok(())
}

/// `EntityReferenceItem::onDependencyRemoval()`: the vocabulary leaves the
/// `target_bundles` of the field's handler settings.
fn drop_target_bundle(field: &mut PhpArray, vid: &str) {
    let settings = php::arr_mut(field, "settings");
    let handler = php::arr_mut(settings, "handler_settings");
    let bundles = php::arr_mut(handler, "target_bundles");
    let _ = bundles.remove(vid);
    if let Some(Value::Array(deps)) = field.get_mut("dependencies")
        && let Some(Value::Array(config)) = deps.get_mut("config")
    {
        let kept: Vec<Value> = config
            .iter()
            .map(|(_, v)| v.clone())
            .filter(|v| php::to_str(v) != format!("taxonomy.vocabulary.{vid}"))
            .collect();
        let mut l = PhpArray::new();
        for v in kept {
            l.push(v);
        }
        *config = l;
    }
}

/// The config that depends on `dependency` (`dependencies.config`): entity
/// reference fields whose handler targets the vocabulary are updated, the
/// rest is deleted.
async fn dependents(
    conn: &rupal_database::Connection,
    dependency: &str,
) -> Result<(Vec<(String, PhpArray)>, Vec<String>), String> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let names = storage.list_all("", "").await.map_err(|e| e.to_string())?;
    let mut updates = Vec::new();
    let mut deletes = Vec::new();
    for name in names {
        let Some(Value::Array(data)) = storage.read("", &name).await.map_err(|e| e.to_string())?
        else {
            continue;
        };
        let deps = php::arr(&php::arr(&data, "dependencies"), "config");
        if !deps.iter().any(|(_, v)| php::to_str(v) == dependency) {
            continue;
        }
        if name.starts_with("field.field.") {
            updates.push((name, data));
        } else {
            deletes.push(name);
        }
    }
    Ok((updates, deletes))
}

/// The labels of [`dependents`] for the delete form.
async fn dependency_lists(
    conn: &rupal_database::Connection,
    dependency: &str,
) -> Result<(Vec<DependencyGroup>, Vec<DependencyGroup>), PageError> {
    let (updates, deletes) = dependents(conn, dependency).await.map_err(setup)?;
    let mut u: Vec<DependencyGroup> = Vec::new();
    if !updates.is_empty() {
        // The golden lists the field name (`field_tags`).
        u.push((
            "field_config".to_owned(),
            "Field".to_owned(),
            updates
                .iter()
                .map(|(_, d)| php::str_of(d, "field_name"))
                .collect(),
        ));
    }
    let mut d: Vec<DependencyGroup> = Vec::new();
    for name in deletes {
        let (key, label) = if name.starts_with("core.entity_form_display.") {
            ("entity_form_display", "Entity form display")
        } else if name.starts_with("core.entity_view_display.") {
            ("entity_view_display", "Entity view display")
        } else {
            ("config", "Configuration")
        };
        match d.iter_mut().find(|(k, _, _)| k == key) {
            Some((_, _, items)) => items.push(name),
            None => d.push((key.to_owned(), label.to_owned(), vec![name])),
        }
    }
    Ok((u, d))
}

fn langcode(ctx: &PageContext) -> String {
    crate::default_langcode(ctx)
}

async fn vocabulary_form_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    is_new: bool,
) -> Result<ControllerResponse, PageError> {
    let vocabulary = if is_new {
        Vocabulary {
            values: arr(&[
                ("langcode", Value::str(&langcode(ctx))),
                ("status", Value::Bool(true)),
                ("dependencies", Value::Array(PhpArray::new())),
                ("name", Value::str("")),
                ("vid", Value::str("")),
                ("description", Value::Null),
                ("weight", Value::Int(0)),
                ("new_revision", Value::Bool(false)),
            ]),
        }
    } else {
        route_vocabulary(ctx)?
    };
    let form = VocabularyForm {
        langcode: php::str_of(&vocabulary.values, "langcode"),
        vocabulary,
        is_new,
        services: request.services.clone(),
        log: LogContext::of(ctx, request),
    };
    let mut fctx = rupal_page::form::form_context(ctx, request);
    let existing: Vec<String> = vocabularies(ctx).iter().map(Vocabulary::id).collect();
    let mut callbacks = (*fctx.callbacks).clone();
    callbacks.exists(EXISTS, move |v| existing.iter().any(|e| e == v));
    fctx.callbacks = Arc::new(callbacks);
    rupal_page::form::run_form(&form, fctx).await
}

async fn confirm_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    kind: ConfirmKind,
) -> Result<ControllerResponse, PageError> {
    let vocabulary = route_vocabulary(ctx)?;
    let (updates, deletes) = if kind == ConfirmKind::Delete {
        dependency_lists(
            &request.services.conn,
            &format!("taxonomy.vocabulary.{}", vocabulary.id()),
        )
        .await?
    } else {
        (Vec::new(), Vec::new())
    };
    let form = VocabularyConfirmForm {
        kind,
        vocabulary,
        updates,
        deletes,
        services: request.services.clone(),
        log: LogContext::of(ctx, request),
    };
    let fctx = rupal_page::form::form_context(ctx, request);
    rupal_page::form::run_form(&form, fctx).await
}

/// `entity_form.taxonomy_vocabulary.default` (add and edit).
#[plugin(Controller, id = "entity_form.taxonomy_vocabulary.default", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.taxonomy_vocabulary.default"),
})]
#[derive(Debug)]
pub struct VocabularyFormController;

impl CreatePlugin<Controller> for VocabularyFormController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for VocabularyFormController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let is_new = ctx.request.raw_parameter("taxonomy_vocabulary").is_none();
            vocabulary_form_page(ctx, request, is_new).await
        })
    }
}

/// `entity_form.taxonomy_vocabulary.delete`.
#[plugin(Controller, id = "entity_form.taxonomy_vocabulary.delete", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.taxonomy_vocabulary.delete"),
})]
#[derive(Debug)]
pub struct VocabularyDeleteController;

impl CreatePlugin<Controller> for VocabularyDeleteController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for VocabularyDeleteController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { confirm_page(ctx, request, ConfirmKind::Delete).await })
    }
}

/// `entity_form.taxonomy_vocabulary.reset`.
#[plugin(Controller, id = "entity_form.taxonomy_vocabulary.reset", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.taxonomy_vocabulary.reset"),
})]
#[derive(Debug)]
pub struct VocabularyResetController;

impl CreatePlugin<Controller> for VocabularyResetController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for VocabularyResetController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { confirm_page(ctx, request, ConfirmKind::Reset).await })
    }
}
