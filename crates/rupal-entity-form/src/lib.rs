//! Entity forms: the shared parts of PHP's
//! `EntityForm`, `ContentEntityForm` and `ContentEntityDeleteForm`.
//!
//! The node form, the user forms, the taxonomy term form
//! and the comment form use them. An entity form keeps its own struct (the
//! entity-specific elements, actions and save messages) and holds a
//! [`ContentEntityForm`] for the generic steps:
//!
//! 1. [`ContentEntityForm::form`] is `ContentEntityForm::form()`: the
//!    `advanced` vertical tabs, `EntityFormDisplay::buildForm()` (each
//!    widget with `#access` = `$items->access('edit')`, the security rule of
//!    finding S-03), `#entity_builders`, the revision fields and the footer.
//! 2. [`ContentEntityForm::copy_form_values`] is `copyFormValuesToEntity()`
//!    (widgets without edit access keep the stored items) and
//!    [`ContentEntityForm::set_new_revision`] the revision part of
//!    `ContentEntityForm::buildEntity()`.
//! 3. [`ContentEntityForm::violations`] and
//!    [`ContentEntityForm::flag_violations`] are `validateForm()` through
//!    rupal-entity and `flagWidgetsErrorsFromViolations()`.
//! 4. [`ContentEntityForm::save`], [`save_entity_path_alias`]
//!    (`PathItem::postSave()`), [`delete_entity`].
//! 5. [`add_cache_dependency`] (`EntityForm::buildForm()`'s
//!    `addCacheableDependency($form, $entity)`),
//!    [`delete_link`] and [`actions_element`] (`EntityForm::actions()` and
//!    `actionsElement()`), [`confirm_form`] (`ContentEntityConfirmFormBase`).

pub mod image_widget;
pub mod menu_link;
pub mod moderation;
pub mod options;
pub mod revision;
pub mod translation;

use rupal_database::Value as DbValue;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_field::definitions::FieldDefinition;
use rupal_field::widget::{FormDisplay, WidgetEnv, widget_form};
use rupal_form::FormState;
use rupal_form::php::{self, set, t as tr};
use rupal_page::{PageAccount, RequestServices};
use rupal_php_compat::{PhpArray, Value};

/// A PHP array from pairs.
#[must_use]
pub fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn list(items: &[&str]) -> Value {
    php::list(items)
}

fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

/// A database value as a PHP value (`$items->getValue()` item property).
#[must_use]
pub fn db_to_php(v: &DbValue) -> Value {
    match v {
        DbValue::Null => Value::Null,
        DbValue::Int(i) => Value::Int(*i),
        DbValue::Float(f) => Value::Float(*f),
        other => Value::str(&other.to_php_string().unwrap_or_default()),
    }
}

/// The field items of a field as PHP arrays (`$items->getValue()`).
#[must_use]
pub fn items(entity: &ContentEntity, field: &str) -> Vec<PhpArray> {
    entity
        .get(field)
        .iter()
        .map(|item| {
            let mut a = PhpArray::new();
            for (k, v) in item {
                a.insert(k.as_str(), db_to_php(v));
            }
            a
        })
        .collect()
}

/// A text property of the first item (`$entity->get($field)->$prop`).
#[must_use]
pub fn text(entity: &ContentEntity, field: &str, prop: &str) -> String {
    entity
        .get_value(field, prop)
        .and_then(DbValue::to_php_string)
        .unwrap_or_default()
}

/// The account of a page as the account of the access API.
#[must_use]
pub fn access_account(account: &PageAccount) -> rupal_access::Account {
    rupal_access::Account {
        session: rupal_session::UserSession {
            uid: account.uid,
            roles: account.roles.clone(),
            ..rupal_session::UserSession::anonymous()
        },
        permissions: rupal_access::CalculatedPermissions {
            item: Some(rupal_access::Permissions {
                is_admin: account.is_admin,
                names: account.permissions.clone(),
            }),
            ..Default::default()
        },
    }
}

/// `EntityFormDisplay::buildForm()` sets `#access` of each widget to
/// `$items->access('edit')`: the components of `display` that `account` may
/// not edit on `entity` (the entity type's `checkFieldAccess()` and the field
/// items' default access, rupal-entity). Security finding S-03: every entity
/// form computes this before it builds widgets.
///
/// On a bundle that a content moderation workflow moderates, the published
/// field is denied (`ContentModerationHooks::entityFieldAccess()`). The
/// forms of [`moderation::FORM_ENTITY_TYPES`] add the `moderation_state`
/// widget ([`moderation`]; the
/// forms of other moderated entity types still answer 501.
///
/// # Errors
///
/// `NotImplemented` for a moderated bundle of another entity type;
/// `Setup` when the entity type is unknown or an access check failed.
pub async fn edit_denied_fields(
    conn: &rupal_database::Connection,
    account: &PageAccount,
    entity: &ContentEntity,
    display: &FormDisplay,
) -> Result<Vec<String>, rupal_page::PageError> {
    let t = entity.entity_type();
    let workflow = rupal_entity::access::moderation_workflow(conn, t.id, &entity.bundle())
        .await
        .map_err(|e| rupal_page::PageError::Setup(e.to_string()))?;
    if let Some(w) = &workflow
        && !moderation::FORM_ENTITY_TYPES.contains(&t.id)
    {
        return Err(rupal_page::PageError::NotImplemented(format!(
            "content_moderation: the form of a {} {} moderated by the workflow {}",
            t.id,
            entity.bundle(),
            w.id
        )));
    }
    let account = access_account(account);
    let actx = rupal_entity::access::EntityAccessContext {
        conn,
        hooks: None,
        multilingual: false,
        content_moderation: false,
    };
    let mut denied = Vec::new();
    // ContentModerationHooks::entityFieldAccess(): the published field of a
    // moderated entity may not be edited.
    let published = t.key("published");
    for c in &display.components {
        if workflow.is_some() && Some(c.name.as_str()) == published {
            denied.push(c.name.clone());
            continue;
        }
        let access =
            rupal_entity::access::field_access(&actx, t, "edit", &c.name, &account, Some(entity))
                .await
                .map_err(|e| rupal_page::PageError::Setup(e.to_string()))?;
        if !access.is_allowed() {
            denied.push(c.name.clone());
        }
    }
    Ok(denied)
}

/// [`ContentEntityForm::unported_widget`] on its parts: `(widget, field)`
/// of the first component of `display` whose field exists, may be edited,
/// is not in `own_widgets` and whose widget has no Rupal behavior.
fn first_unported_widget(
    display: &FormDisplay,
    has_field: impl Fn(&str) -> bool,
    may_edit: impl Fn(&str) -> bool,
    own_widgets: &[&str],
) -> Option<(String, String)> {
    display
        .components
        .iter()
        .filter(|c| has_field(&c.name) && may_edit(&c.name))
        .filter(|c| !own_widgets.contains(&c.name.as_str()))
        .find(|c| rupal_field::widget::widget_behavior(&c.widget).is_none())
        .map(|c| (c.widget.clone(), c.name.clone()))
}

/// `ContentEntityForm`: the entity, its form display and widgets.
#[derive(Clone)]
pub struct ContentEntityForm {
    /// The entity (a new one for an add form).
    pub entity: ContentEntity,
    /// The field definitions of the bundle.
    pub fields: Vec<FieldDefinition>,
    /// The form display.
    pub display: FormDisplay,
    /// Widget facts.
    pub env: WidgetEnv,
    /// The form display components whose field the user may not edit
    /// ([`edit_denied_fields`]).
    pub edit_denied: Vec<String>,
    /// The services of the request.
    pub services: RequestServices,
    /// The site default language.
    pub default_langcode: String,
}

impl std::fmt::Debug for ContentEntityForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContentEntityForm")
            .field("entity_type", &self.entity.entity_type().id)
            .field("display", &self.display.id)
            .finish_non_exhaustive()
    }
}

/// The revision UI of a content entity form (`showRevisionUi()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevisionUi {
    /// No revision UI (`showRevisionUi()` FALSE: no `advanced` tabs and no
    /// revision fields).
    Hidden,
    /// The revision UI; `new_revision_default` is `getNewRevisionDefault()`.
    Shown {
        /// `getNewRevisionDefault()`.
        new_revision_default: bool,
    },
}

impl ContentEntityForm {
    /// `$items->access('edit')` of a form display component.
    #[must_use]
    pub fn may_edit(&self, field: &str) -> bool {
        !self.edit_denied.iter().any(|f| f == field)
    }

    /// The definition of a field of the bundle.
    #[must_use]
    pub fn field(&self, name: &str) -> Option<&FieldDefinition> {
        self.fields.iter().find(|f| f.name == name)
    }

    /// The current user ID.
    #[must_use]
    pub fn current_uid(&self) -> i64 {
        i64::try_from(self.services.session.uid()).unwrap_or(0)
    }

    /// The save context of the request.
    #[must_use]
    pub fn save_context(&self) -> SaveContext<'_> {
        SaveContext {
            time: self.services.time.as_ref(),
            current_user: self.current_uid(),
            default_langcode: &self.default_langcode,
        }
    }

    /// The first form display component that PHP would print but Rupal
    /// cannot build: its widget has no Rupal behavior (or is unknown), the
    /// user may edit the field, and the concrete form does not build it
    /// itself (`own_widgets`: field names). PHP hides a widget only when the
    /// field is not in the form display (not a component) or
    /// `$items->access('edit')` is FALSE (`#access`). Security review R15:
    /// a form must not answer 200 without a field PHP shows.
    #[must_use]
    pub fn unported_widget(&self, own_widgets: &[&str]) -> Option<(String, String)> {
        first_unported_widget(
            &self.display,
            |name| self.field(name).is_some(),
            |name| self.may_edit(name),
            own_widgets,
        )
    }

    /// `ContentEntityForm::form()`: the `advanced` vertical tabs (with the
    /// revision UI), `EntityFormDisplay::buildForm()`, `#entity_builders`,
    /// `addRevisionableFormFields()` and the footer. `own_widgets` are the
    /// fields whose widget the concrete form builds itself (the media
    /// source field).
    ///
    /// # Errors
    ///
    /// `NotImplemented` (501, `widget <id> of <field>`) for a widget that
    /// PHP would print and Rupal cannot build ([`Self::unported_widget`]).
    pub fn form(
        &self,
        mut form: PhpArray,
        revision_ui: RevisionUi,
        own_widgets: &[&str],
    ) -> rupal_form::Result<PhpArray> {
        if let Some((widget, field)) = self.unported_widget(own_widgets) {
            return Err(rupal_form::FormError::NotImplemented(format!(
                "widget {widget} of {field}"
            )));
        }
        let show = matches!(revision_ui, RevisionUi::Shown { .. });
        // Advanced tab must be the first, because other fields rely on that.
        if show && !form.contains_key("advanced") {
            set(
                &mut form,
                "advanced",
                Value::Array(arr(&[
                    ("#type", Value::str("vertical_tabs")),
                    ("#weight", Value::Int(99)),
                ])),
            );
        }
        // EntityForm::form(): `#process` `::processForm` only sets the form
        // object's entity.
        // EntityFormDisplay::buildForm().
        if !form.contains_key("#parents") {
            set(&mut form, "#parents", Value::Array(PhpArray::new()));
        }
        let mut env = self.env.clone();
        env.has_advanced = show || form.contains_key("advanced");
        for c in &self.display.components {
            let Some(field) = self.field(&c.name) else {
                continue;
            };
            let mut values = items(&self.entity, &c.name);
            values.retain(|i| !i.is_empty());
            let Some(mut w) = widget_form(c, field, &values, &[], &env) else {
                continue;
            };
            w.insert("#access", Value::Bool(self.may_edit(&c.name)));
            w.insert("#weight", c.weight.clone());
            set(&mut form, &c.name, Value::Array(w));
        }
        // EntityFormDisplay::processForm() sets the weights set above.
        add_update_form_langcode(&mut form);
        if let RevisionUi::Shown {
            new_revision_default,
        } = revision_ui
        {
            self.add_revisionable_form_fields(&mut form, new_revision_default);
        }
        set(
            &mut form,
            "footer",
            Value::Array(arr(&[
                ("#type", Value::str("container")),
                ("#weight", Value::Int(99)),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["entity-content-form-footer"]))])),
                ),
                ("#optional", Value::Bool(true)),
            ])),
        );
        Ok(form)
    }

    /// `ContentEntityForm::addRevisionableFormFields()`.
    fn add_revisionable_form_fields(&self, form: &mut PhpArray, new_revision_default: bool) {
        set(
            form,
            "revision_information",
            Value::Array(arr(&[
                ("#type", Value::str("details")),
                ("#title", tr("Revision information", &[])),
                ("#open", Value::Bool(new_revision_default)),
                ("#group", Value::str("advanced")),
                ("#weight", Value::Int(20)),
                ("#optional", Value::Bool(true)),
                (
                    "#attributes",
                    Value::Array(arr(&[(
                        "class",
                        list(&["entity-content-form-revision-information"]),
                    )])),
                ),
                (
                    "#attached",
                    Value::Array(arr(&[(
                        "library",
                        list(&[rupal_template::library_map::core::DRUPAL_ENTITY_FORM]),
                    )])),
                ),
            ])),
        );
        set(
            form,
            "revision",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", tr("Create new revision", &[])),
                ("#default_value", Value::Bool(new_revision_default)),
                ("#access", Value::Bool(!self.entity.is_new())),
                ("#group", Value::str("revision_information")),
            ])),
        );
        let log_field = self
            .entity
            .entity_type()
            .revision_metadata_key("revision_log_message");
        if let Some(log_field) = log_field
            && let Some(Value::Array(log)) = form.get_mut(log_field)
        {
            if !log.contains_key("#group") {
                log.insert("#group", Value::str("revision_information"));
            }
            if !log.contains_key("#states") {
                let mut checked = PhpArray::new();
                checked.insert("checked", Value::Bool(true));
                let mut sel = PhpArray::new();
                sel.insert(":input[name=\"revision\"]", Value::Array(checked));
                let mut states = PhpArray::new();
                states.insert("visible", Value::Array(sel));
                log.insert("#states", Value::Array(states));
            }
        }
    }

    /// `ContentEntityForm::copyFormValuesToEntity()`: the entity with the
    /// values of the widgets (`massageFormValues()`). A widget without edit
    /// access keeps the stored items (PHP: the element has `#access` FALSE
    /// and takes no input). `path` has computed storage: its alias is saved
    /// by [`save_entity_path_alias`].
    #[must_use]
    pub fn copy_form_values(&self, state: &FormState) -> ContentEntity {
        let mut entity = self.entity.clone();
        for c in &self.display.components {
            if !self.may_edit(&c.name) {
                continue;
            }
            let Some(behavior) = rupal_field::widget::widget_behavior(&c.widget) else {
                continue;
            };
            let Some(value) = state.values.get(c.name.as_str()) else {
                continue;
            };
            if c.name == "path" {
                continue;
            }
            // WidgetBase::extractFormValues(): without the "add more"
            // button value, in the order of the `_weight`s (drag and drop).
            let multiple_values = rupal_field::widget::widget_definition(&c.widget)
                .is_some_and(|d| d.multiple_values);
            let value = match value {
                Value::Array(deltas) if !multiple_values => {
                    let mut sorted: Vec<(i64, Value)> = deltas
                        .iter()
                        .filter(|(k, _)| php::key_str(k) != "add_more")
                        .map(|(_, v)| {
                            let w = match v {
                                Value::Array(item) => item.get("_weight").map_or(0, |w| {
                                    php::to_str(w).trim().parse::<i64>().unwrap_or(0)
                                }),
                                _ => 0,
                            };
                            (w, v.clone())
                        })
                        .collect();
                    sorted.sort_by_key(|(w, _)| *w);
                    let mut list = PhpArray::new();
                    for (_, v) in sorted {
                        list.push(v);
                    }
                    Value::Array(list)
                }
                other => other.clone(),
            };
            let massaged = match self.field(&c.name) {
                Some(field) => behavior.massage_field_values(field, value, &self.env),
                None => behavior.massage_form_values(value, &self.env),
            };
            let mut list = Vec::new();
            if let Value::Array(deltas) = &massaged {
                for (_, item) in deltas.iter() {
                    if let Value::Array(item) = item {
                        let mut out = Vec::new();
                        for (k, v) in item.iter() {
                            let k = php::key_str(k);
                            // `_weight`, and autocreated `entity` objects
                            // (saved before the host entity).
                            if k.starts_with('_') || matches!(v, Value::Array(_)) {
                                continue;
                            }
                            out.push((k, rupal_entity::save::db_value(v)));
                        }
                        if !out.is_empty() {
                            list.push(out);
                        }
                    }
                }
            }
            entity.set(&c.name, list);
        }
        entity
    }

    /// `WidgetBase::getWidgetState()` of a field of the entity form (the form
    /// `#parents` are empty): `field_storage` `#parents` `#fields` `<name>`.
    #[must_use]
    pub fn widget_state(state: &FormState, field: &str) -> PhpArray {
        php::arr(
            &php::arr(
                &php::arr(&php::arr(&state.storage, "field_storage"), "#parents"),
                "#fields",
            ),
            field,
        )
    }

    /// `WidgetBase::setWidgetState()` of a field of the entity form.
    pub fn set_widget_state(state: &mut FormState, field: &str, widget_state: PhpArray) {
        let mut storage = php::arr(&state.storage, "field_storage");
        let mut parents = php::arr(&storage, "#parents");
        let mut fields = php::arr(&parents, "#fields");
        fields.insert(field, Value::Array(widget_state));
        parents.insert("#fields", Value::Array(fields));
        storage.insert("#parents", Value::Array(parents));
        state.storage.insert("field_storage", Value::Array(storage));
    }

    /// The form with the items of widgets that keep them in the field state
    /// ([`rupal_field::widget::WidgetBehavior::rebuild_items`], the media
    /// library): set by their buttons before a rebuild, or submitted with
    /// the form; and with the `items_count` of the unlimited widgets
    /// ([`widget_items_counts`]). `None` when nothing changed.
    #[must_use]
    pub fn rebuilt(&self, state: &FormState) -> Option<Self> {
        let input = state.input.clone().unwrap_or_default();
        let submitted = !input.is_empty()
            && php::str_of(&input, "form_id") == php::str_of(&state.build_info, "form_id");
        let mut changes = Vec::new();
        for c in &self.display.components {
            let Some(behavior) = rupal_field::widget::widget_behavior(&c.widget) else {
                continue;
            };
            let Some(field) = self.field(&c.name) else {
                continue;
            };
            let widget_state = Self::widget_state(state, &c.name);
            let widget_input = match input.get(c.name.as_str()) {
                Some(Value::Array(a)) if submitted => Some(a),
                _ => None,
            };
            if let Some(items) =
                behavior.rebuild_items(field, &widget_state, widget_input, &self.env)
            {
                let list: Vec<_> = items
                    .iter()
                    .map(|item| {
                        item.iter()
                            .map(|(k, v)| (php::key_str(k), rupal_entity::save::db_value(v)))
                            .collect::<Vec<_>>()
                    })
                    .collect();
                changes.push((c.name.clone(), list));
            }
        }
        let counts = widget_items_counts(&self.display, &self.fields, state);
        if changes.is_empty() && counts.is_empty() {
            return None;
        }
        let mut form = self.clone();
        for (name, list) in changes {
            form.entity.set(&name, list);
        }
        for (name, n) in counts {
            form.env.items_count.retain(|(f, _)| *f != name);
            form.env.items_count.push((name, n));
        }
        Some(form)
    }

    /// The second step of `ContentEntityForm::copyFormValuesToEntity()`:
    /// top-level form values whose key is a field of the entity and that no
    /// widget extracted are copied as the field's main property (`NULL`
    /// empties the field). The forms name the keys (`fields`): the node and
    /// term forms set those fields themselves.
    pub fn copy_top_level_values(
        &self,
        entity: &mut ContentEntity,
        state: &FormState,
        fields: &[&str],
    ) {
        let t = entity.entity_type();
        for name in fields {
            if self.display.component(name).is_some() {
                continue;
            }
            let Some(field) = t.base_field(name) else {
                continue;
            };
            let Some(value) = state.values.get(*name) else {
                continue;
            };
            let main = field.main_property().unwrap_or("value").to_owned();
            match value {
                Value::Null => entity.set(name, Vec::new()),
                // `FieldItemList::filterEmptyItems()` on save: an item whose
                // main property is '' is empty (string, email, uri items),
                // so the column stays NULL.
                Value::String(s) if s.is_empty() => entity.set(name, Vec::new()),
                Value::Array(_) => {}
                v => entity.set(name, vec![vec![(main, rupal_entity::save::db_value(v))]]),
            }
        }
    }

    /// `ContentEntityForm::buildEntity()`: a new revision when "Create new
    /// revision" is checked, with the current user and the request time as
    /// revision metadata (`RevisionLogInterface`). PHP has no `isNew()`
    /// check: on an add form the hidden checkbox keeps the bundle's default,
    /// so a new media item of a `new_revision` type gets its revision user
    /// too. Returns whether a new revision of an existing entity was set.
    pub fn set_new_revision(&self, entity: &mut ContentEntity, state: &FormState) -> bool {
        if state
            .values
            .get("revision")
            .is_none_or(rupal_render::markup::php_empty)
        {
            return false;
        }
        let existing = !self.entity.is_new();
        if existing {
            entity.set_new_revision(true);
        }
        let t = entity.entity_type();
        if let Some(user) = t.revision_metadata_key("revision_user") {
            entity.set(
                user,
                vec![vec![("target_id".into(), DbValue::Int(self.current_uid()))]],
            );
        }
        if let Some(created) = t.revision_metadata_key("revision_created") {
            entity.set(
                created,
                vec![vec![(
                    "value".into(),
                    DbValue::Int(self.services.time.request_time()),
                )]],
            );
        }
        existing
    }

    /// `ContentEntityForm::validateForm()`: the violations of the built
    /// entity (rupal-entity validation).
    ///
    /// # Errors
    ///
    /// A database error, or a constraint that is not ported.
    pub async fn violations(
        &self,
        entity: &ContentEntity,
    ) -> rupal_form::Result<Vec<rupal_typed_data::Violation>> {
        let storage = SqlContentEntityStorage::new(&self.services.conn, entity.entity_type())
            .await
            .map_err(form_err)?;
        let env = rupal_entity::validation::EntityValidationEnvironment::prepare(
            &storage,
            entity,
            self.current_uid(),
            &self.default_langcode,
        )
        .await
        .map_err(form_err)?;
        let report = rupal_entity::validation::validate_entity(&storage, entity, &env)
            .await
            .map_err(form_err)?
            .map_err(|e| rupal_form::FormError::Logic(e.0))?;
        Ok(report.violations)
    }

    /// `flagWidgetsErrorsFromViolations()`: a violation of a field of the
    /// form display becomes the error of the element of its item property
    /// (`title.0.value` => `title][0][value`); others are not shown. Like
    /// `WidgetBase::flagErrors()`, a field whose element path starts an
    /// error that Form API reported already gets none of its violations
    /// ("Title field is required." without "This value should not be
    /// null.").
    ///
    /// # Errors
    ///
    /// An error name that the form state rejects.
    pub fn flag_violations(
        &self,
        state: &mut FormState,
        violations: impl IntoIterator<Item = rupal_typed_data::Violation>,
    ) -> rupal_form::Result<()> {
        let mut decided: Vec<(String, bool)> = Vec::new();
        for v in violations {
            let field = v.property_path.split('.').next().unwrap_or_default();
            if self.display.component(field).is_none() {
                continue;
            }
            let skip = match decided.iter().find(|(f, _)| f == field) {
                Some((_, skip)) => *skip,
                None => {
                    let skip = state.errors.iter().any(|(path, _)| path.starts_with(field));
                    decided.push((field.to_owned(), skip));
                    skip
                }
            };
            if skip {
                continue;
            }
            let name = v.property_path.replace('.', "][");
            state.set_error_by_name(&name, Value::str(&v.message))?;
        }
        Ok(())
    }

    /// Saves the entity (`$entity->save()`) and returns its ID.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn save(&self, entity: &mut ContentEntity) -> rupal_form::Result<i64> {
        let storage = SqlContentEntityStorage::new(&self.services.conn, entity.entity_type())
            .await
            .map_err(form_err)?;
        storage
            .save(entity, &self.save_context())
            .await
            .map_err(form_err)
    }

    /// `ContentEntityForm::updateChangedTime()`: the `changed` field gets
    /// the request time.
    pub fn update_changed_time(&self, entity: &mut ContentEntity) {
        entity.set(
            "changed",
            vec![vec![(
                "value".into(),
                DbValue::Int(self.services.time.request_time()),
            )]],
        );
    }
}

/// `EntityForm::buildForm()`: `addCacheableDependency($form, $entity)` of an
/// existing entity: the entity's cache tag and max-age permanent, so
/// `FormBuilder` does not make the form token uncacheable.
pub fn add_cache_dependency(form: &mut PhpArray, tag: &str, set_max_age: bool) {
    let cache = php::arr_mut(form, "#cache");
    php::push(cache, "tags", Value::str(tag));
    if set_max_age {
        cache.insert("max-age", Value::Int(-1));
    }
}

/// `ContentEntityForm::form()`: `$form['#entity_builders']
/// ['update_form_langcode'] = '::updateFormLangcode'`.
pub fn add_update_form_langcode(form: &mut PhpArray) {
    let mut builders = php::arr(form, "#entity_builders");
    builders.insert("update_form_langcode", Value::str("::updateFormLangcode"));
    set(form, "#entity_builders", Value::Array(builders));
}

/// The `delete` link of `EntityForm::actions()`: the delete form of the
/// entity in a modal dialog.
#[must_use]
pub fn delete_link(route: &str, parameter: &str, id: i64, langcode: &str) -> Value {
    let url = rupal_routing::Url::from_route(
        route,
        arr(&[(parameter, Value::Int(id))]),
        arr(&[("language", Value::str(langcode))]),
    );
    Value::Array(arr(&[
        ("#type", Value::str("link")),
        ("#title", tr("Delete", &[])),
        ("#access", Value::Bool(true)),
        (
            "#attributes",
            Value::Array(arr(&[
                ("class", list(&["button", "button--danger", "use-ajax"])),
                ("data-dialog-type", Value::str("modal")),
                ("data-dialog-options", Value::str("{\"width\":880}")),
            ])),
        ),
        ("#url", rupal_theme::values::url_value(&url)),
        (
            "#attached",
            Value::Array(arr(&[(
                "library",
                list(&[rupal_template::library_map::core::DRUPAL_DIALOG_AJAX]),
            )])),
        ),
    ]))
}

/// The `submit` button of `EntityForm::actions()`.
#[must_use]
pub fn submit_button() -> Value {
    Value::Array(arr(&[
        ("#type", Value::str("submit")),
        ("#value", tr("Save", &[])),
        ("#submit", list(&["::submitForm", "::save"])),
    ]))
}

/// `EntityForm::actionsElement()`: the `delete` element last with the
/// `danger` button type, `submit` primary, the weights of elements without
/// one (5, 10, ...) and `#type` `actions`.
#[must_use]
pub fn actions_element(mut actions: PhpArray) -> PhpArray {
    if let Some(mut delete) = actions.remove("delete") {
        if let Value::Array(d) = &mut delete {
            d.insert("#button_type", Value::str("danger"));
        }
        actions.insert("delete", delete);
    }
    if let Some(Value::Array(s)) = actions.get_mut("submit") {
        s.insert("#button_type", Value::str("primary"));
    }
    let mut count = 0;
    for key in php::children(&actions, false) {
        count += 1;
        if let Some(Value::Array(a)) = actions.get_mut(key)
            && !a.contains_key("#weight")
        {
            a.insert("#weight", Value::Int(count * 5));
        }
    }
    actions.insert("#type", Value::str("actions"));
    actions
}

/// `ContentEntityDeleteForm::buildForm()` through `ConfirmFormBase`: the
/// cache dependency on the entity, `#title`, the `confirmation` class, the
/// description, the hidden `confirm`, `confirm_form` and the Delete/Cancel
/// actions. `cancel` is the cancel URL (the entity's canonical URL).
#[must_use]
pub fn confirm_form(
    mut form: PhpArray,
    cache_tag: &str,
    title: Value,
    cancel: &rupal_routing::Url,
) -> PhpArray {
    add_cache_dependency(&mut form, cache_tag, true);
    set(&mut form, "#title", title);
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
    set(
        &mut form,
        "confirm",
        Value::Array(arr(&[
            ("#type", Value::str("hidden")),
            ("#value", Value::Int(1)),
        ])),
    );
    if !php::isset(&form, "#theme") {
        set(&mut form, "#theme", Value::str("confirm_form"));
    }
    let mut actions = PhpArray::new();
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
                Value::Array(arr(&[("class", list(&["button", "dialog-cancel"]))])),
            ),
            ("#url", rupal_theme::values::url_value(cancel)),
            (
                "#cache",
                Value::Array(arr(&[("contexts", list(&["url.query_args:destination"]))])),
            ),
            ("#weight", Value::Int(10)),
        ])),
    );
    actions.insert("#type", Value::str("actions"));
    set(&mut form, "actions", Value::Array(actions));
    form
}

/// `PathItem::postSave()`: a new `path_alias` entity for a new alias, an
/// update for a changed one, a delete for an emptied one. `source` is the
/// entity's internal path (`/node/1`, `/taxonomy/term/1`); the value of the
/// `path` widget is read from `state`.
///
/// # Errors
///
/// A database error.
pub async fn save_entity_path_alias(
    services: &RequestServices,
    state: &FormState,
    source: &str,
    langcode: &str,
) -> Result<(), String> {
    let path = state.values.get("path");
    let item = match path {
        Some(Value::Array(a)) => match a.get(0) {
            Some(Value::Array(i)) => i.clone(),
            _ => return Ok(()),
        },
        _ => return Ok(()),
    };
    let alias = item.get("alias").map(php::to_str).unwrap_or_default();
    let alias = alias.trim().trim_end_matches('/').to_owned();
    let pid = item
        .get("pid")
        .map(php::to_str)
        .and_then(|p| p.parse::<i64>().ok());
    let conn = &services.conn;
    let t = rupal_entity::entity_type::entity_type("path_alias")
        .ok_or_else(|| "no path_alias entity type".to_owned())?;
    let storage = SqlContentEntityStorage::new(conn, t)
        .await
        .map_err(|e| e.to_string())?;
    let ctx = SaveContext {
        time: services.time.as_ref(),
        current_user: i64::try_from(services.session.uid()).unwrap_or(0),
        default_langcode: langcode,
    };
    match (pid, alias.is_empty()) {
        (None, true) => return Ok(()),
        (None, false) => {
            let mut e = storage
                .create(
                    &[
                        ("path".into(), Value::str(source)),
                        ("alias".into(), Value::str(&alias)),
                        ("langcode".into(), Value::str(langcode)),
                    ],
                    &ctx,
                )
                .await
                .map_err(|e| e.to_string())?;
            storage
                .save(&mut e, &ctx)
                .await
                .map_err(|e| e.to_string())?;
        }
        (Some(pid), true) => delete_entity(conn, "path_alias", pid).await?,
        (Some(pid), false) => {
            let Some(mut e) = storage.load_entity(pid).await.map_err(|e| e.to_string())? else {
                return Ok(());
            };
            storage.set_php(&mut e, "alias", &Value::str(&alias));
            storage
                .save(&mut e, &ctx)
                .await
                .map_err(|e| e.to_string())?;
        }
    }
    // PathAlias::postSave()/postDelete(): `AliasManager::cacheClear()`, so
    // the form's redirect (`$entity->toUrl()`) is the new alias.
    services.path_aliases_changed().await;
    Ok(())
}

/// Deletes the path aliases of an entity's internal path (`/node/1`):
/// `path_entity_delete()` through `PathItem::delete()`.
///
/// # Errors
///
/// A database error.
pub async fn delete_path_aliases(
    conn: &rupal_database::Connection,
    source: &str,
) -> Result<(), String> {
    let aliases = conn
        .fetch_all(
            "SELECT [id] FROM {path_alias} WHERE [path] = :p",
            &rupal_database::args![":p" => source.to_owned()],
        )
        .await
        .map_err(|e| e.to_string())?;
    for row in aliases {
        if let Some(id) = row.get("id").and_then(DbValue::as_i64) {
            delete_entity(conn, "path_alias", id).await?;
        }
    }
    Ok(())
}

/// Deletes a content entity's rows from its tables (`SqlContentEntityStorage::
/// doDeleteFieldItems()` + `delete()` of the base rows) by ID.
///
/// # Errors
///
/// A database error.
pub async fn delete_entity(
    conn: &rupal_database::Connection,
    entity_type: &str,
    id: i64,
) -> Result<(), String> {
    let t = rupal_entity::entity_type::entity_type(entity_type)
        .ok_or_else(|| format!("no entity type {entity_type}"))?;
    let storage = SqlContentEntityStorage::new(conn, t)
        .await
        .map_err(|e| e.to_string())?;
    let mapping = storage.table_mapping();
    // menu_link_content `hook_entity_predelete()`: the links to the
    // entity's routes.
    menu_link::delete_entity_menu_links(conn, entity_type, id).await?;
    // content_moderation `EntityOperations::entityDelete()`: the
    // `content_moderation_state` entity of a moderated entity.
    if t.revisionable
        && entity_type != "content_moderation_state"
        && conn
            .table_exists("content_moderation_state")
            .await
            .map_err(|e| e.to_string())?
    {
        rupal_entity::moderation::delete_state(conn, entity_type, id)
            .await
            .map_err(|e| e.to_string())?;
    }
    // comment `hook_entity_predelete()`: the host's comments and its
    // `comment_entity_statistics` rows.
    if mapping.storages().iter().any(|s| s.field_type == "comment") {
        let mut args = rupal_database::Args::new();
        args.add(":id", id);
        args.add(":t", entity_type);
        let cids: Vec<i64> = conn
            .fetch_all(
                "SELECT [cid] FROM {comment_field_data} WHERE [entity_id] = :id AND [entity_type] = :t AND [default_langcode] = 1 ORDER BY [cid]",
                &args,
            )
            .await
            .map_err(|e| e.to_string())?
            .iter()
            .filter_map(|r| r.get("cid").and_then(DbValue::as_i64))
            .collect();
        for cid in cids {
            Box::pin(delete_entity(conn, "comment", cid)).await?;
        }
        conn.query(
            "DELETE FROM {comment_entity_statistics} WHERE [entity_id] = :id AND [entity_type] = :t",
            &args,
        )
        .await
        .map_err(|e| e.to_string())?;
    }
    rupal_entity::sql::delete_entity_rows(conn, &storage, id).await
}

/// Entity autocomplete elements need their selection settings key
/// (`Crypt::hmacBase64(serialize($settings) . $target_type . $handler,
/// hash salt)`): a `#process` callback put before the element type's own
/// (the callback name is the one the node form used first).
pub fn register_selection_settings_key(fctx: &mut rupal_form::FormContext, salt: String) {
    const CALLBACK: &str = "Drupal\\node\\Form\\NodeForm::selectionSettingsKey";
    let mut callbacks = (*fctx.callbacks).clone();
    callbacks.process(CALLBACK, move |mut el, _, build| {
        let settings = php::get(&el, "#selection_settings")
            .cloned()
            .unwrap_or(Value::Array(PhpArray::new()));
        let target = php::get(&el, "#target_type")
            .map(php::to_str)
            .unwrap_or_default();
        let handler = php::get(&el, "#selection_handler")
            .map(php::to_str)
            .unwrap_or_default();
        let key = rupal_form::entity_elements::selection_settings_key(
            &settings, &target, &handler, &salt,
        );
        // `$key_value_storage->has($key) || ->set($key, $selection_settings)`
        // (PHP format, written by the builder after the element walk).
        build.key_value_writes.push(rupal_form::KeyValueWrite {
            collection: rupal_form::entity_elements::SELECTION_SETTINGS_COLLECTION.to_owned(),
            name: key.clone(),
            value: settings,
        });
        set(&mut el, "#selection_settings_key", Value::str(&key));
        Ok(el)
    });
    fctx.callbacks = std::sync::Arc::new(callbacks);
    let mut info = (*fctx.element_info).clone();
    info.alter(|types| {
        if let Some(t) = types.get_mut("entity_autocomplete") {
            let mut list = PhpArray::new();
            list.push(Value::str(CALLBACK));
            if let Some(Value::Array(old)) = t.get("#process") {
                for (_, v) in old.iter() {
                    list.push(v.clone());
                }
            }
            t.insert("#process", Value::Array(list));
        }
    });
    fctx.element_info = std::sync::Arc::new(info);
}

/// `PathWidget::validateFormElement()`: the trimmed alias; the path_alias
/// entity's own constraints (`ValidPath`, `UniquePathAlias`) are checked in
/// the form's validation through rupal-entity. Entity forms with a `path`
/// widget register it (node, taxonomy term).
pub fn register_path_widget_validate(callbacks: &mut rupal_form::FormCallbacks) {
    callbacks.element_validate(
        "Drupal\\path\\Plugin\\Field\\FieldWidget\\PathWidget::validateFormElement",
        |el, state, _| {
            let Some(Value::Array(alias_el)) = el.get("alias").cloned() else {
                return Ok(());
            };
            let value = php::get(&alias_el, "#value")
                .map(php::to_str)
                .unwrap_or_default();
            let alias = value.trim().trim_end_matches([' ', '\\', '/']).to_owned();
            if !alias.is_empty() {
                state.set_value_for_element(&alias_el, Value::str(&alias));
                if !alias.starts_with('/') {
                    state.set_error(
                        &alias_el,
                        tr("The alias path has to start with a slash.", &[]),
                    )?;
                }
            }
            Ok(())
        },
    );
}

/// The text formats the user may use, by weight
/// (`FilterFormatRepository::getFormatsForAccount()`): ID and label.
/// `TextFormat::processFormat()` drops the fallback format when there are
/// others.
#[must_use]
pub fn text_formats(ctx: &rupal_page::PageContext) -> Vec<(String, String)> {
    let fallback = ctx
        .config
        .string("filter.settings", &["fallback_format"])
        .unwrap_or_else(|| "plain_text".into());
    let mut formats: Vec<(i64, String, String)> = ctx
        .config
        .objects
        .iter()
        .filter_map(|(n, data)| {
            let id = n.strip_prefix("filter.format.")?;
            let enabled = data
                .get("status")
                .is_some_and(|v| !rupal_render::markup::php_empty(v));
            let allowed =
                id == fallback || ctx.account.has_permission(&format!("use text format {id}"));
            (enabled && allowed).then(|| {
                (
                    data.get("weight").map_or(0, rupal_typed_data::php::to_int),
                    id.to_owned(),
                    data.get("name").map(php::to_str).unwrap_or_default(),
                )
            })
        })
        .collect();
    formats.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
    let mut out: Vec<(String, String)> = formats.into_iter().map(|(_, id, l)| (id, l)).collect();
    if out.len() > 1 {
        out.retain(|(id, _)| *id != fallback);
    }
    out
}

/// `$field_state['items_count']` of the widgets of an entity form whose
/// field has unlimited cardinality and whose widget builds one element per
/// delta (`WidgetBase::formMultipleElements()`), by field name.
///
/// PHP keeps the widget state in the cached form state: after "Add another
/// item" (`addMoreSubmit()`) or "Remove" (`deleteSubmit()`) the rebuilt
/// form is cached, and the next submission (Save, another button) restores
/// `items_count` (`FormBuilder::getCache()`), so the widget has an element
/// for each delta the browser posts. Rupal does not cache entity forms:
/// the count is
///
/// 1. the widget state of this request, when a button set it before the
///    rebuild (`core::addMoreSubmit`, `core::deleteSubmit`);
/// 2. else, when the form was submitted, the number of deltas posted for
///    the field minus one: the rendered form had elements `0..=items_count`
///    and every element posts its value (`_weight` at least);
/// 3. else nothing: `count($items)` of the entity.
///
/// Without 2, delta 1 and up of a form saved after "Add another item" had
/// no element and were dropped.
#[must_use]
pub fn widget_items_counts(
    display: &FormDisplay,
    fields: &[FieldDefinition],
    state: &FormState,
) -> Vec<(String, usize)> {
    let input = state.input.as_ref();
    let submitted = input.is_some_and(|i| {
        !i.is_empty() && php::str_of(i, "form_id") == php::str_of(&state.build_info, "form_id")
    });
    display
        .components
        .iter()
        .filter_map(|c| {
            if let Some(n) = rupal_form::ajax::widget_items_count(state, &[], &c.name) {
                return Some((c.name.clone(), n));
            }
            if !submitted {
                return None;
            }
            let field = fields.iter().find(|f| f.name == c.name)?;
            let multiple_elements = rupal_field::widget::widget_definition(&c.widget)
                .is_some_and(|d| !d.multiple_values);
            if field.storage.cardinality >= 0 || !multiple_elements {
                return None;
            }
            let Some(Value::Array(deltas)) = input.and_then(|i| i.get(c.name.as_str())) else {
                return None;
            };
            let posted = deltas
                .iter()
                .filter(|(k, _)| matches!(k, rupal_php_compat::ArrayKey::Int(d) if *d >= 0))
                .count();
            posted.checked_sub(1).map(|n| (c.name.clone(), n))
        })
        .collect()
}

/// `Cache::invalidateTags()`: `DatabaseCacheTagsChecksum::doInvalidateTags()`
/// (one upsert per tag: a tag without a row gets one with 1, so items
/// cached with checksum 0 become invalid; rows are never deleted or reset). An `UPDATE` alone missed tags without a row: a
/// comment on a node whose tag had never been invalidated left the cached
/// page stale.
pub async fn invalidate_tags(services: &RequestServices, tags: &[String]) {
    let _ = rupal_cache::invalidate_tags_now(&services.conn, tags).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use rupal_field::widget::FormDisplayComponent;

    fn component(name: &str, widget: &str) -> FormDisplayComponent {
        FormDisplayComponent {
            name: name.into(),
            widget: widget.into(),
            settings: PhpArray::new(),
            third_party_settings: PhpArray::new(),
            weight: Value::Int(0),
        }
    }

    fn display() -> FormDisplay {
        FormDisplay {
            id: "node.article.default".into(),
            stored: true,
            components: vec![
                component("title", "string_textfield"),
                component("field_media", "media_library_widget"),
                component("field_image", "image_image"),
            ],
        }
    }

    /// Security review R15: the node form of the media scratch site left
    /// `field_media` out and answered 200. Now the form answers 501 unless
    /// PHP hides the field too.
    #[test]
    fn a_widget_without_rupal_behavior_is_reported_unless_php_hides_it() {
        let d = display();
        let all = |_: &str| true;
        assert_eq!(
            first_unported_widget(&d, all, all, &[]),
            Some(("media_library_widget".into(), "field_media".into()))
        );
        // No edit access: PHP builds the widget with `#access` FALSE.
        let not_media = |n: &str| n != "field_media";
        assert_eq!(
            first_unported_widget(&d, all, not_media, &[]),
            Some(("image_image".into(), "field_image".into()))
        );
        // Built by the concrete form (the media source field).
        assert_eq!(
            first_unported_widget(&d, all, not_media, &["field_image"]),
            None
        );
        // No field definition: not a widget of this bundle.
        assert_eq!(
            first_unported_widget(&d, not_media, all, &["field_image"]),
            None
        );
        // Hidden in the form display: not a component.
        let mut hidden = display();
        hidden.components.retain(|c| c.name == "title");
        assert_eq!(first_unported_widget(&hidden, all, all, &[]), None);
    }
}
