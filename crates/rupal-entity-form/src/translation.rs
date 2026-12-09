//! content_translation's parts of a content entity form other than the
//! node form:
//! `ContentTranslationHandler::entityFormAlter()` ([`form_alter`]),
//! `entityFormEntityBuild()` and `entityFormSubmit()` ([`entity_build`]),
//! `entityFormSharedElements()` ([`register_callbacks`], shared with the
//! node form) and the translation branch of `ContentEntityDeleteForm`
//! ([`delete_question`], [`delete_submit_label`]).
//!
//! The facts the alter reads are computed before the (synchronous) form
//! build ([`facts`]). The metadata fields follow
//! `ContentTranslationMetadataWrapper`: an entity with an owner keeps the
//! author in `uid`, a published entity the status in `status`, an entity
//! with a `created` field the time there; the others use the
//! `content_translation_*` fields.

use rupal_database::Value as DbValue;
use rupal_entity::save::ContentEntity;
use rupal_form::FormState;
use rupal_form::php::{self, t as tr};
use rupal_page::PageContext;
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::Url;

use crate::{arr, text};

/// `ContentTranslationController::add()` for a translation that exists:
/// the error message "A translation already exists for @language." and the
/// redirect to the edit form `edit_path` (`/admin/content/block/1`) in the
/// language `target`.
#[must_use]
pub fn existing_translation_redirect(
    ctx: &PageContext,
    req: &rupal_page::ControllerRequest,
    edit_path: &str,
    target: &str,
) -> rupal_page::ControllerResponse {
    let languages = language_names(ctx);
    let name = language_name(&languages, target);
    rupal_page::form::form_context(ctx, req)
        .messenger
        .add_message(
            tr(
                "A translation already exists for @language.",
                &[("@language", Value::str(&name))],
            ),
            "error",
        );
    let host = if ctx.request.http_host.is_empty() {
        &ctx.request.host
    } else {
        &ctx.request.http_host
    };
    rupal_page::ControllerResponse::Redirect {
        status: 302,
        location: format!(
            "http://{host}{}",
            ctx.request.language.path_in_language(edit_path, target)
        ),
    }
}

/// The configurable languages of the page (`getLanguages()`, weight then
/// name order): (langcode, name).
#[must_use]
pub fn language_names(ctx: &PageContext) -> Vec<(String, String)> {
    let mut out: Vec<(i64, String, String)> = ctx
        .config
        .objects
        .iter()
        .filter(|(name, _)| name.starts_with("language.entity."))
        .filter(|(_, d)| {
            !d.get("locked")
                .is_some_and(|v| matches!(v, Value::Bool(true) | Value::Int(1)))
        })
        .map(|(_, d)| {
            (
                d.get("weight").and_then(Value::as_int).unwrap_or(0),
                d.get("label").map(php::to_str).unwrap_or_default(),
                d.get("id").map(php::to_str).unwrap_or_default(),
            )
        })
        .collect();
    out.sort();
    out.into_iter().map(|(_, name, id)| (id, name)).collect()
}

/// The name of `langcode` among `languages` (the code itself if unknown).
#[must_use]
pub fn language_name(languages: &[(String, String)], langcode: &str) -> String {
    languages
        .iter()
        .find(|(id, _)| id == langcode)
        .map_or_else(|| langcode.to_owned(), |(_, n)| n.clone())
}

fn has_field(entity: &ContentEntity, name: &str) -> bool {
    entity.values().iter().any(|(n, _)| n == name)
}

/// `ContentTranslationFormHooks::formAlter()`'s condition: the bundle has
/// the translation metadata fields and the entity has more than one
/// translation (a new translation counts).
#[must_use]
pub fn translation_form(entity: &ContentEntity) -> bool {
    has_field(entity, "content_translation_outdated") && entity.translation_langcodes().len() > 1
}

/// The handler of an entity type (`translation` handler class).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Handler {
    /// `ContentTranslationHandler`.
    #[default]
    Generic,
    /// `TermTranslationHandler`: no status checkbox, the status is the
    /// term's; a new translation redirects to its edit form.
    Term,
}

/// What `entityFormAlter()` reads about the entity and the user.
#[derive(Debug, Clone, Default)]
pub struct TranslationFacts {
    /// The entity type ID.
    pub entity_type: String,
    /// `getFormLangcode()`.
    pub form_langcode: String,
    /// The language of the untranslated entity.
    pub original_langcode: String,
    /// `isNewTranslation()`.
    pub new_translation: bool,
    /// `getTranslationLanguages()` (with a new translation).
    pub translations: Vec<String>,
    /// `getTranslationAccess($entity, 'create'|'update'|'delete')`.
    pub create: bool,
    /// See [`Self::create`].
    pub update: bool,
    /// See [`Self::create`].
    pub delete: bool,
    /// `$entity->access('delete')` (the delete form link template exists).
    pub entity_delete: bool,
    /// `content_translation.translation_form` of the form state.
    pub translation_form: bool,
    /// The default of the author autocomplete ("name (uid)").
    pub author_label: String,
    /// `user.settings:anonymous`.
    pub anonymous: String,
    /// `getTranslationMetadata()->isOutdated()`.
    pub outdated: bool,
    /// `$new_translation || $metadata->isPublished()`.
    pub status: bool,
    /// More than one translation is published (the status checkbox is
    /// enabled).
    pub status_enabled: bool,
    /// The created time as `Y-m-d H:i:s O` ('' for a new translation).
    pub created: String,
    /// The site time zone (the created time's format and parse).
    pub timezone: String,
    /// `redirect.destination->get()`.
    pub destination: String,
    /// The bundle is moderated (`isPendingRevisionSupportEnabled()`).
    pub moderated: bool,
    /// `isDefaultTranslationAffectedOnly()`.
    pub affected_only: bool,
    /// `isDefaultTranslation()`.
    pub default_translation: bool,
    /// The edit URL of the original language.
    pub original_edit_url: String,
    /// The fields hidden on a translation of an [`Self::affected_only`]
    /// bundle.
    pub hidden_fields: Vec<String>,
    /// The handler class.
    pub handler: Handler,
}

/// The facts of an entity form with translations (`None` when
/// [`translation_form`] is false). `update` and `delete` are the entity's
/// own access; `permission` the type's translate permission
/// (`translate <bundle> <type>` or `translate <type>`).
///
/// # Errors
///
/// Database errors (the author's name).
pub async fn facts(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
    entity: &ContentEntity,
    access: (bool, bool),
    permission: &str,
    handler: Handler,
) -> Result<Option<TranslationFacts>, String> {
    if !translation_form(entity) {
        return Ok(None);
    }
    let (update_access, delete_access) = access;
    let account = &ctx.account;
    let translate =
        account.has_permission("translate any entity") || account.has_permission(permission);
    let op = |op: &str| {
        (translate && account.has_permission(&format!("{op} content translations")))
            || (account.has_permission("translate editable entities") && update_access)
    };
    let new_translation = entity.is_new_translation();
    let owner_field = if has_field(entity, "content_translation_uid") {
        "content_translation_uid"
    } else {
        "uid"
    };
    let uid = if new_translation {
        i64::try_from(account.uid).unwrap_or(0)
    } else {
        text(entity, owner_field, "target_id").parse().unwrap_or(0)
    };
    let anonymous = ctx
        .config
        .string("user.settings", &["anonymous"])
        .unwrap_or_else(|| "Anonymous".into());
    let author_label = if uid == 0 {
        format!("{anonymous} (0)")
    } else {
        let name = conn
            .fetch_field(
                "SELECT [name] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
                &rupal_database::args![":uid" => uid],
            )
            .await
            .map_err(|e| e.to_string())?
            .and_then(|v| v.to_php_string())
            .unwrap_or_default();
        format!("{name} ({uid})")
    };
    let published = |e: &ContentEntity| {
        let field = if has_field(e, "content_translation_status") {
            "content_translation_status"
        } else {
            "status"
        };
        text(e, field, "value") == "1"
    };
    let status = new_translation || published(entity);
    let mut count = 0;
    let mut copy = entity.clone();
    for lc in entity.translation_langcodes() {
        copy.switch_translation(&lc);
        count += usize::from(published(&copy));
    }
    let timezone = ctx
        .config
        .string("system.date", &["timezone", "default"])
        .unwrap_or_else(|| "UTC".into());
    let created_field = if has_field(entity, "content_translation_created") {
        "content_translation_created"
    } else {
        "created"
    };
    let created = if new_translation {
        String::new()
    } else {
        text(entity, created_field, "value")
            .parse::<i64>()
            .ok()
            .filter(|t| *t != 0)
            .and_then(|t| format_time(t, &timezone))
            .unwrap_or_default()
    };
    let entity_type = entity.entity_type().id.to_string();
    let bundle = entity.bundle();
    Ok(Some(TranslationFacts {
        form_langcode: entity.langcode(),
        original_langcode: entity.default_translation_langcode(),
        new_translation,
        translations: entity.translation_langcodes(),
        create: op("create"),
        update: op("update"),
        delete: op("delete"),
        entity_delete: delete_access,
        translation_form: new_translation && !update_access,
        author_label,
        anonymous,
        outdated: text(entity, "content_translation_outdated", "value") == "1",
        status,
        status_enabled: !status || count > 1,
        created,
        timezone,
        destination: ctx.request.destination.clone(),
        moderated: false,
        affected_only: ctx
            .config
            .value(
                &format!("language.content_settings.{entity_type}.{bundle}"),
                &[
                    "third_party_settings",
                    "content_translation",
                    "bundle_settings",
                    "untranslatable_fields_hide",
                ],
            )
            .is_some_and(|v| !rupal_render::markup::php_empty(v)),
        default_translation: entity.is_default_translation(),
        original_edit_url: String::new(),
        hidden_fields: Vec::new(),
        handler,
        entity_type,
    }))
}

/// `DateFormatter::format($time, 'custom', 'Y-m-d H:i:s O')`.
fn format_time(time: i64, timezone: &str) -> Option<String> {
    let settings = rupal_component::datetime::Settings::default();
    rupal_component::datetime::DateTimePlus::create_from_timestamp(time, Some(timezone), &settings)
        .ok()?
        .format("Y-m-d H:i:s O")
}

/// `strtotime()` of the created time as the form shows it.
fn parse_time(value: &str, timezone: &str) -> Option<i64> {
    let settings = rupal_component::datetime::Settings::default();
    rupal_component::datetime::DateTimePlus::create_from_format(
        "Y-m-d H:i:s O",
        value.trim(),
        Some(timezone),
        &settings,
    )
    .ok()?
    .timestamp()
}

/// `ContentTranslationHandler::entityFormAlter()` on the built form of a
/// content entity: `title` is `entityFormTitle()`, `delete_route` the
/// entity's delete form route (`entity.<type>.delete_form`).
pub fn form_alter(
    form: &mut PhpArray,
    facts: &TranslationFacts,
    entity: &ContentEntity,
    languages: &[(String, String)],
    title: Value,
    label: &str,
) {
    let language_name = |lc: &str| {
        languages
            .iter()
            .find(|(id, _)| id == lc)
            .map(|(_, n)| n.clone())
    };
    let form_langcode = facts.form_langcode.as_str();
    let new_translation = facts.new_translation;
    let mut translations = facts.translations.clone();
    if new_translation {
        translations.retain(|l| l != form_langcode);
    }
    let is_translation = new_translation || entity.langcode() != facts.original_langcode;
    let has_translations = translations.len() > 1;
    let entity_type = facts.entity_type.as_str();
    let id = entity.id().map_or(Value::Null, Value::Int);

    if let Some(name) = language_name(form_langcode)
        && (has_translations || new_translation)
    {
        let mut title = title;
        if is_translation {
            let t_args = [
                ("%language", Value::str(&name)),
                ("%title", Value::str(label)),
                ("@title", title.clone()),
            ];
            title = if new_translation {
                tr("Create %language translation of %title", &t_args)
            } else {
                tr("@title [%language translation]", &t_args)
            };
        }
        form.insert("#title", title);
    }

    if has_translations && new_translation {
        let source = text(entity, "content_translation_source", "value");
        let mut options = PhpArray::new();
        for (lc, name) in languages {
            if translations.contains(lc) {
                options.insert(lc.as_str(), Value::str(name));
            }
        }
        form.insert(
            "source_langcode",
            Value::Array(arr(&[
                ("#type", Value::str("details")),
                (
                    "#title",
                    tr(
                        "Source language: @language",
                        &[(
                            "@language",
                            Value::str(&language_name(&source).unwrap_or_default()),
                        )],
                    ),
                ),
                ("#tree", Value::Bool(true)),
                ("#weight", Value::Int(-100)),
                ("#multilingual", Value::Bool(true)),
                (
                    "source",
                    Value::Array(arr(&[
                        ("#title", tr("Select source language", &[])),
                        ("#title_display", Value::str("invisible")),
                        ("#type", Value::str("select")),
                        ("#default_value", Value::str(&source)),
                        ("#options", Value::Array(options)),
                    ])),
                ),
                (
                    "submit",
                    Value::Array(arr(&[
                        ("#type", Value::str("submit")),
                        ("#value", tr("Change", &[])),
                        (
                            "#submit",
                            php::list(&[
                                "Drupal\\content_translation\\ContentTranslationHandler::entityFormSourceChange",
                            ]),
                        ),
                    ])),
                ),
            ])),
        );
    }

    if let Some(Value::Array(langcode)) = form.get_mut("langcode")
        && let Some(Value::Array(widget)) = langcode.get_mut("widget")
    {
        if !is_translation
            && has_translations
            && let Some(Value::Array(item)) = widget.get_mut(0)
            && let Some(Value::Array(select)) = item.get_mut("value")
            && select.get("#type").map(php::to_str).as_deref() == Some("language_select")
        {
            let mut options = PhpArray::new();
            for (lc, name) in languages {
                if !translations.contains(lc) || *lc == facts.original_langcode {
                    options.insert(lc.as_str(), Value::str(name));
                }
            }
            select.insert("#options", Value::Array(options));
        }
        if is_translation {
            widget.insert("#access", Value::Bool(false));
        }
    }

    if is_translation {
        let actions = php::arr_mut(form, "actions");
        if !new_translation {
            let query = Value::Array(arr(&[("destination", Value::str(&facts.destination))]));
            let url = if facts.entity_delete {
                Url::from_route(
                    &format!("entity.{entity_type}.delete_form"),
                    arr(&[(entity_type, id.clone())]),
                    arr(&[("language", Value::str(form_langcode)), ("query", query)]),
                )
            } else {
                Url::from_route(
                    &format!("entity.{entity_type}.content_translation_delete"),
                    arr(&[
                        (entity_type, id.clone()),
                        ("language", Value::str(form_langcode)),
                    ]),
                    arr(&[("query", query)]),
                )
            };
            actions.insert(
                "delete_translation",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", tr("Delete translation", &[])),
                    ("#access", Value::Bool(facts.delete || facts.entity_delete)),
                    ("#weight", Value::Int(100)),
                    ("#url", rupal_theme::values::url_value(&url)),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", php::list(&["button", "button--danger"]))])),
                    ),
                ])),
            );
        }
        actions.remove("delete");
    }

    let mut details = arr(&[
        ("#type", Value::str("details")),
        ("#title", tr("Translation", &[])),
        ("#tree", Value::Bool(true)),
        ("#weight", Value::Int(10)),
        (
            "#access",
            Value::Bool(if new_translation {
                facts.create
            } else {
                facts.update
            }),
        ),
        ("#multilingual", Value::Bool(true)),
    ]);
    if form.contains_key("advanced") {
        details.insert("#group", Value::str("advanced"));
        details.insert(
            "#attributes",
            Value::Array(arr(&[(
                "class",
                php::list(&["entity-translation-options"]),
            )])),
        );
    }
    let description = if facts.status_enabled {
        tr(
            "An unpublished translation will not be visible without translation permissions.",
            &[],
        )
    } else {
        tr(
            "Only this translation is published. You must publish at least one more translation to unpublish this one.",
            &[],
        )
    };
    let mut status = arr(&[
        ("#type", Value::str("checkbox")),
        ("#title", tr("This translation is published", &[])),
        ("#default_value", Value::Bool(facts.status)),
        ("#description", description),
        ("#disabled", Value::Bool(!facts.status_enabled)),
    ]);
    // TermTranslationHandler: `!isset($form['content_translation'])`.
    if facts.handler == Handler::Term {
        status.insert("#access", Value::Bool(false));
    }
    details.insert("status", Value::Array(status));
    let outdated = !new_translation && facts.outdated;
    if facts.moderated {
        details.insert(
            "outdated",
            Value::Array(arr(&[(
                "#markup",
                tr(
                    "Translations cannot be flagged as outdated when content is moderated.",
                    &[],
                ),
            )])),
        );
    } else if outdated {
        details.insert(
            "outdated",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", tr("This translation needs to be updated", &[])),
                ("#default_value", Value::Bool(true)),
                (
                    "#description",
                    tr(
                        "When this option is checked, this translation needs to be updated. Uncheck when the translation is up to date again.",
                        &[],
                    ),
                ),
                ("#access", Value::Bool(true)),
            ])),
        );
        details.insert("#open", Value::Bool(true));
    } else {
        details.insert(
            "retranslate",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", tr("Flag other translations as outdated", &[])),
                ("#default_value", Value::Bool(false)),
                (
                    "#description",
                    tr(
                        "If you made a significant change, which means the other translations should be updated, you can flag all translations of this content as outdated. This will not change any other property of them, like whether they are published or not.",
                        &[],
                    ),
                ),
                ("#access", Value::Bool(true)),
            ])),
        );
    }
    details.insert(
        "uid",
        Value::Array(arr(&[
            ("#type", Value::str("entity_autocomplete")),
            ("#title", tr("Authored by", &[])),
            ("#target_type", Value::str("user")),
            ("#default_value", Value::str(&facts.author_label)),
            ("#validate_reference", Value::Bool(false)),
            ("#maxlength", Value::Int(1024)),
            (
                "#description",
                tr(
                    "Leave blank for %anonymous.",
                    &[("%anonymous", Value::str(&facts.anonymous))],
                ),
            ),
        ])),
    );
    details.insert(
        "created",
        Value::Array(arr(&[
            ("#type", Value::str("textfield")),
            ("#title", tr("Authored on", &[])),
            ("#maxlength", Value::Int(25)),
            (
                "#description",
                tr("Leave blank to use the time of form submission.", &[]),
            ),
            ("#default_value", Value::str(&facts.created)),
        ])),
    );
    form.insert("content_translation", Value::Array(details));
    form.insert(
        TRANSLATION_FORM_PROPERTY,
        Value::Bool(facts.translation_form),
    );
    form.insert(CLUE_PROPERTY, Value::Bool(!facts.affected_only));
    if facts.affected_only && !facts.default_translation {
        let mut hide = PhpArray::new();
        for name in &facts.hidden_fields {
            hide.push(Value::str(name));
        }
        hide.push(Value::str(&facts.original_edit_url));
        form.insert(HIDE_PROPERTY, Value::Array(hide));
    }
    php::push(form, "#process", Value::str(SHARED_ELEMENTS));

    // ContentTranslationFormHooks::formAlter(): the widgets of translatable
    // fields are multilingual; " (this translation)" on the submit button
    // is node's (NodeTranslationHandler) only.
    if !entity.is_new() {
        let untranslatable = entity.untranslatable_fields();
        for (name, _) in entity.values() {
            if let Some(Value::Array(el)) = form.get_mut(name.as_str())
                && !el.contains_key("#multilingual")
            {
                el.insert(
                    "#multilingual",
                    Value::Bool(!untranslatable.iter().any(|u| u == name)),
                );
            }
        }
    }
    if let Some(Value::Array(footer)) = form.get_mut("footer") {
        footer.insert("#multilingual", Value::Bool(true));
    }
}

fn set_one(entity: &mut ContentEntity, field: &str, prop: &str, value: DbValue) {
    entity.set(field, vec![vec![(prop.to_owned(), value)]]);
}

/// The user ID of an `entity_autocomplete` value ("name (uid)" or an ID).
fn autocomplete_id(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Int(i)) => *i,
        Some(v) => {
            let s = php::to_str(v);
            let s = s.trim();
            if let Ok(i) = s.parse() {
                return i;
            }
            s.rsplit_once('(')
                .and_then(|(_, r)| r.strip_suffix(')'))
                .and_then(|n| n.trim().parse().ok())
                .unwrap_or(0)
        }
        None => 0,
    }
}

/// `entityFormEntityBuild()` (with `TermTranslationHandler`'s published
/// status) and `entityFormSubmit()` (`content_translation_changed`).
pub fn entity_build(
    entity: &mut ContentEntity,
    state: &FormState,
    facts: &TranslationFacts,
    now: i64,
) {
    let values = state.values.get("content_translation");
    let get = |key: &str| values.and_then(|v| v.get(key));
    let flag = |key: &str| get(key).is_some_and(|v| !rupal_render::markup::php_empty(v));
    let uid = autocomplete_id(get("uid"));
    if has_field(entity, "content_translation_uid") {
        set_one(
            entity,
            "content_translation_uid",
            "target_id",
            DbValue::Int(uid),
        );
    } else if has_field(entity, "uid") {
        set_one(entity, "uid", "target_id", DbValue::Int(uid));
    }
    if facts.handler != Handler::Term {
        let field = if has_field(entity, "content_translation_status") {
            "content_translation_status"
        } else {
            "status"
        };
        set_one(
            entity,
            field,
            "value",
            DbValue::Int(i64::from(flag("status"))),
        );
    }
    let created = get("created")
        .map(php::to_str)
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| parse_time(&s, &facts.timezone))
        .unwrap_or(now);
    let created_field = if has_field(entity, "content_translation_created") {
        "content_translation_created"
    } else {
        "created"
    };
    set_one(entity, created_field, "value", DbValue::Int(created));
    let outdated = |e: &mut ContentEntity, v: bool| {
        set_one(
            e,
            "content_translation_outdated",
            "value",
            DbValue::Int(i64::from(v)),
        );
    };
    outdated(entity, flag("outdated"));
    if flag("retranslate") {
        let active = entity.langcode();
        for lc in entity.translation_langcodes() {
            entity.switch_translation(&lc);
            outdated(entity, lc != active);
        }
        entity.switch_translation(&active);
    }
    if has_field(entity, "content_translation_changed") {
        set_one(
            entity,
            "content_translation_changed",
            "value",
            DbValue::Int(now),
        );
    }
}

/// `ContentEntityDeleteForm::getQuestion()` of a translation.
#[must_use]
pub fn delete_question(language: &str, singular_label: &str, label: &str) -> Value {
    tr(
        "Are you sure you want to delete the @language translation of the @entity-type %label?",
        &[
            ("@language", Value::str(language)),
            ("@entity-type", Value::str(singular_label)),
            ("%label", Value::str(label)),
        ],
    )
}

/// The submit label of `ContentEntityDeleteForm::buildForm()` on a
/// translation.
#[must_use]
pub fn delete_submit_label(language: &str) -> Value {
    tr(
        "Delete @language translation",
        &[("@language", Value::str(language))],
    )
}

/// The `#process` callback name of the translatability clues.
pub const SHARED_ELEMENTS: &str =
    "Drupal\\content_translation\\ContentTranslationHandler::entityFormSharedElements";

/// The form property that carries [`TranslationFacts::translation_form`]
/// to [`SHARED_ELEMENTS`].
pub const TRANSLATION_FORM_PROPERTY: &str = "#rupal_content_translation_form";

/// The form property with `$display_translatability_clue`.
pub const CLUE_PROPERTY: &str = "#rupal_content_translation_clue";

/// The form property with the field names that [`SHARED_ELEMENTS`] hides,
/// with the edit URL of the original language last.
pub const HIDE_PROPERTY: &str = "#rupal_content_translation_hide";

/// Registers [`SHARED_ELEMENTS`] (`entityFormSharedElements()`: the
/// "(all languages)" clue on the widgets of untranslatable fields, or no
/// access to them on a translation-only form).
pub fn register_callbacks(callbacks: &mut rupal_form::FormCallbacks) {
    callbacks.process(SHARED_ELEMENTS, |mut el, _, _| {
        const IGNORED: [&str; 7] = [
            "actions",
            "value",
            "hidden",
            "vertical_tabs",
            "token",
            "details",
            "link",
        ];
        let translation_form = php::truthy(&el, TRANSLATION_FORM_PROPERTY);
        let clue = el
            .get(CLUE_PROPERTY)
            .is_none_or(|v| !matches!(v, Value::Bool(false)));
        let mut hide: Vec<String> = match el.get(HIDE_PROPERTY) {
            Some(Value::Array(h)) => h.iter().map(|(_, v)| php::to_str(v)).collect(),
            _ => Vec::new(),
        };
        let original_url = hide.pop().unwrap_or_default();
        let mut display_warning = false;
        for key in php::children(&el, false) {
            let name = php::key_str(&key);
            let Some(Value::Array(child)) = el.get_mut(key) else {
                continue;
            };
            // Elements without a #type: PHP recurses on a copy (no effect).
            let Some(kind) = child.get("#type").map(php::to_str) else {
                continue;
            };
            if IGNORED.contains(&kind.as_str()) || php::truthy(child, "#multilingual") {
                continue;
            }
            if translation_form {
                child.insert("#access", Value::Bool(false));
            } else {
                if clue {
                    add_translatability_clue(child);
                }
                if hide.contains(&name) {
                    child.insert("#access", Value::Bool(false));
                    display_warning = true;
                }
            }
        }
        if display_warning {
            let mut warning = PhpArray::new();
            warning.push(rupal_render::markup::markup_value(&php::to_str(&tr(
                "Fields that apply to all languages are hidden to avoid conflicting changes. <a href=\":url\">Edit them on the original language form</a>.",
                &[(":url", Value::str(&original_url))],
            ))));
            let mut list = PhpArray::new();
            list.insert("warning", Value::Array(warning));
            let mut headings = PhpArray::new();
            headings.insert("warning", tr("Warning message", &[]));
            let mut message = PhpArray::new();
            message.insert("#theme", Value::str("status_messages"));
            message.insert("#message_list", Value::Array(list));
            message.insert("#weight", Value::Int(-100));
            message.insert("#status_headings", Value::Array(headings));
            el.insert("hidden_fields_warning_message", Value::Array(message));
        }
        Ok(el)
    });
}

/// `addTranslatabilityClue()`.
fn add_translatability_clue(element: &mut PhpArray) {
    const TITLED: [&str; 16] = [
        "checkbox",
        "checkboxes",
        "date",
        "details",
        "fieldset",
        "file",
        "item",
        "password",
        "password_confirm",
        "radio",
        "radios",
        "select",
        "text_format",
        "textarea",
        "textfield",
        "weight",
    ];
    let suffix = format!(
        " <span class=\"translation-entity-all-languages\">({})</span>",
        php::to_str(&tr("all languages", &[]))
    );
    let kind = element.get("#type").map(php::to_str);
    let has_title = element.contains_key("#title");
    let append = |element: &mut PhpArray| {
        let title = element.get("#title").map(php::to_str).unwrap_or_default();
        // PHP appends to a string; the label renders it as `#markup`.
        element.insert(
            "#title",
            rupal_render::markup::markup_value(&format!("{title}{suffix}")),
        );
    };
    if kind.as_deref().is_some_and(|k| TITLED.contains(&k)) && has_title {
        append(element);
        return;
    }
    let children = php::children(element, false);
    if !children.is_empty() {
        for key in children {
            if let Some(Value::Array(child)) = element.get_mut(key) {
                add_translatability_clue(child);
            }
        }
    } else if has_title {
        append(element);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autocomplete_ids() {
        assert_eq!(autocomplete_id(Some(&Value::str("admin (1)"))), 1);
        assert_eq!(autocomplete_id(Some(&Value::str("7"))), 7);
        assert_eq!(autocomplete_id(Some(&Value::Int(3))), 3);
        assert_eq!(autocomplete_id(Some(&Value::str(""))), 0);
        assert_eq!(autocomplete_id(None), 0);
    }

    #[test]
    fn created_time_round_trip() {
        let s = format_time(1_700_000_000, "Europe/Warsaw").unwrap();
        assert_eq!(s, "2023-11-14 23:13:20 +0100");
        assert_eq!(parse_time(&s, "Europe/Warsaw"), Some(1_700_000_000));
    }
}
