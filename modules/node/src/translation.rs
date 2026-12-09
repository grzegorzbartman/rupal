//! The node side of content translation:
//! `NodeTranslationHandler::entityFormEntityBuild()` /
//! `ContentTranslationHandler::entityFormEntityBuild()` (the outdated flag,
//! "Flag other translations as outdated") and the translation branch of
//! `ContentEntityDeleteForm` (remove the translation, save the node). The
//! form alter (`entityFormAlter()`) is a typed hook of
//! `rupal-module-content-translation`.

use rupal_database::Value as DbValue;
use rupal_entity::save::ContentEntity;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_entity_form::{self as entity_form, arr, text};
use rupal_form::php::{self, t as tr};
use rupal_form::{FormContext, FormState};
use rupal_page::PageContext;
use rupal_php_compat::{PhpArray, Value};

use crate::form::NodeDeleteForm;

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

/// `ContentTranslationFormHooks::formAlter()`'s condition: the bundle has
/// the translation metadata fields and the node has more than one
/// translation (a new translation counts).
#[must_use]
pub fn translation_form(node: &ContentEntity) -> bool {
    node.values()
        .iter()
        .any(|(n, _)| n == "content_translation_outdated")
        && node.translation_langcodes().len() > 1
}

fn set_outdated(node: &mut ContentEntity, outdated: bool) {
    node.set(
        "content_translation_outdated",
        vec![vec![(
            "value".to_owned(),
            DbValue::Int(i64::from(outdated)),
        )]],
    );
}

/// `entityFormEntityBuild()`: the outdated flag of the form's translation
/// (`content_translation[outdated]`), and `retranslate()` for "Flag other
/// translations as outdated". Node's status, author and created time are
/// its own fields (`NodeTranslationHandler`).
pub fn entity_form_entity_build(node: &mut ContentEntity, state: &FormState) {
    if !translation_form(node) {
        return;
    }
    let values = state.values.get("content_translation");
    let flag = |key: &str| {
        values
            .and_then(|v| v.get(key))
            .is_some_and(|v| !rupal_render::markup::php_empty(v))
    };
    set_outdated(node, flag("outdated"));
    if flag("retranslate") {
        let active = node.langcode();
        for lc in node.translation_langcodes() {
            node.switch_translation(&lc);
            set_outdated(node, lc != active);
        }
        node.switch_translation(&active);
    }
}

fn language_name(languages: &[(String, String)], langcode: &str) -> String {
    languages
        .iter()
        .find(|(id, _)| id == langcode)
        .map_or_else(|| langcode.to_owned(), |(_, n)| n.clone())
}

/// `ContentEntityDeleteForm::buildForm()` of a translation: the question
/// with the language, the submit button "Delete @language translation".
#[must_use]
pub fn delete_translation_form(form: &NodeDeleteForm, built: PhpArray) -> PhpArray {
    let nid = form.node.id().unwrap_or(0);
    let langcode = form.node.langcode();
    let language = language_name(&form.languages, &langcode);
    let url = rupal_routing::Url::from_route(
        "entity.node.canonical",
        arr(&[("node", Value::Int(nid))]),
        arr(&[("language", Value::str(&langcode))]),
    );
    let mut out = entity_form::confirm_form(
        built,
        &format!("node:{nid}"),
        tr(
            "Are you sure you want to delete the @language translation of the @entity-type %label?",
            &[
                ("@language", Value::str(&language)),
                ("@entity-type", Value::str("content item")),
                ("%label", Value::str(&text(&form.node, "title", "value"))),
            ],
        ),
        &url,
    );
    if let Some(Value::Array(actions)) = out.get_mut("actions")
        && let Some(Value::Array(submit)) = actions.get_mut("submit")
    {
        submit.insert(
            "#value",
            tr(
                "Delete @language translation",
                &[("@language", Value::str(&language))],
            ),
        );
    }
    out
}

/// `ContentEntityDeleteForm::submitForm()` of a translation:
/// `removeTranslation()` on the untranslated node and `save()`, the
/// translation's path aliases (`path_entity_translation_delete()`), the
/// message, the redirect to the node in its original language.
///
/// # Errors
///
/// Database errors.
pub async fn delete_translation(
    form: &NodeDeleteForm,
    state: &mut FormState,
    ctx: &FormContext,
) -> rupal_form::Result<()> {
    let err = |e: String| rupal_form::FormError::Logic(e);
    let services = &form.services;
    let nid = form.node.id().unwrap_or(0);
    let langcode = form.node.langcode();
    let label = text(&form.node, "title", "value");
    let mut node = form.node.clone();
    node.remove_translation(&langcode);
    let t = rupal_entity::entity_type::entity_type("node")
        .ok_or_else(|| err("no node entity type".into()))?;
    let storage = SqlContentEntityStorage::new(&services.conn, t)
        .await
        .map_err(|e| err(e.to_string()))?;
    let save_ctx = rupal_entity::save::SaveContext {
        time: services.time.as_ref(),
        current_user: form.uid,
        default_langcode: &form.default_langcode,
    };
    storage
        .save(&mut node, &save_ctx)
        .await
        .map_err(|e| err(e.to_string()))?;
    // PathHooks::entityTranslationDelete(): the aliases of the translation.
    let conn = &services.conn;
    let ids = conn
        .fetch_all(
            "SELECT [id] FROM {path_alias} WHERE [path] = :p AND [langcode] = :l",
            &rupal_database::args![":p" => format!("/node/{nid}"), ":l" => langcode.clone()],
        )
        .await
        .map_err(|e| err(e.to_string()))?;
    for row in ids {
        if let Some(id) = row.get("id").and_then(DbValue::as_i64) {
            entity_form::delete_entity(conn, "path_alias", id)
                .await
                .map_err(err)?;
        }
    }
    crate::form::invalidate_node_tags(services, nid).await;
    let language = language_name(&form.languages, &langcode);
    // NodeDeleteForm::getDeletionMessage() and logDeletionMessage().
    ctx.messenger.add_message(
        tr(
            "@language translation of the @type %label has been deleted.",
            &[
                ("@language", Value::str(&language)),
                ("@type", Value::str(&form.type_label)),
                ("%label", Value::str(&label)),
            ],
        ),
        "status",
    );
    log(
        services,
        ctx,
        &form.log_host,
        "content",
        "@type: deleted %title.",
        &[("@type", form.node.bundle()), ("%title", label.clone())],
        "",
    )
    .await;
    let original = node.default_translation_langcode();
    state.redirect = Some(rupal_routing::Url::from_route(
        "entity.node.canonical",
        arr(&[("node", Value::Int(nid))]),
        arr(&[("language", Value::str(&original))]),
    ));
    Ok(())
}

/// `AliasManager::getAliasByPath()` of `/node/{nid}` in `langcode` (the
/// language's alias, else a language-neutral one, the newest first).
pub async fn aliased_path(
    services: &rupal_page::RequestServices,
    nid: i64,
    langcode: &str,
) -> String {
    let path = format!("/node/{nid}");
    let alias = services
        .conn
        .fetch_field(
            "SELECT [alias] FROM {path_alias} WHERE [path] = :p AND [langcode] IN (:l, 'und') AND [status] = 1 ORDER BY CASE WHEN [langcode] = 'und' THEN 1 ELSE 0 END, [id] DESC",
            &rupal_database::args![":p" => path.clone(), ":l" => langcode.to_owned()],
        )
        .await
        .ok()
        .flatten()
        .and_then(|v| v.to_php_string());
    alias.filter(|a| !a.is_empty()).unwrap_or(path)
}

/// `LoggerChannel::log()` of an `info` entry in dblog's `watchdog`: the
/// current user, the absolute request URI (`location`), the client IP.
/// The referer header is not in the form request (empty).
#[allow(clippy::too_many_arguments)]
pub async fn log(
    services: &rupal_page::RequestServices,
    ctx: &FormContext,
    host: &str,
    channel: &str,
    message: &str,
    placeholders: &[(&str, String)],
    link: &str,
) {
    let db = rupal_logger::DbLog::new(std::sync::Arc::clone(&services.conn));
    let vars: Vec<(String, rupal_logger::LogValue)> = placeholders
        .iter()
        .map(|(k, v)| ((*k).to_owned(), rupal_logger::LogValue::Str(v.clone())))
        .collect();
    let meta = rupal_logger::LogMeta {
        channel: channel.to_owned(),
        link: link.to_owned(),
        uid: i64::try_from(ctx.uid).unwrap_or(0),
        request_uri: format!("{host}{}", ctx.request.request_uri),
        referer: String::new(),
        ip: ctx.request.client_ip.clone(),
        timestamp: services.time.request_time(),
    };
    let _ = db
        .log(rupal_logger::RfcLogLevel::Info, message, &vars, &meta)
        .await;
}

/// `NodeAccessControlHandler` for `update`/`delete` without node grants:
/// bypass, `<op> any <bundle> content`, or the owner's `<op> own`.
#[must_use]
pub fn node_op_access(account: &rupal_page::PageAccount, node: &ContentEntity, op: &str) -> bool {
    let bundle = node.bundle();
    let verb = if op == "update" { "edit" } else { "delete" };
    account.has_permission("bypass node access")
        || account.has_permission(&format!("{verb} any {bundle} content"))
        || (account.has_permission(&format!("{verb} own {bundle} content"))
            && text(node, "uid", "target_id") == account.uid.to_string())
}

/// What `ContentTranslationHandler::entityFormAlter()` reads about the
/// entity and the user, computed before the (synchronous) form alter.
#[derive(Debug, Clone, Default)]
pub struct TranslationFacts {
    /// `getFormLangcode()`: the language of the translation in the form.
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
    /// `$entity->access('delete')`.
    pub entity_delete: bool,
    /// `content_translation.translation_form` of the form state
    /// (`!$entity->access('update')` on the add page).
    pub translation_form: bool,
    /// The author of the translation as an autocomplete label.
    pub author_label: String,
    /// `user.settings:anonymous`.
    pub anonymous: String,
    /// `getTranslationMetadata()->isOutdated()`.
    pub outdated: bool,
    /// `redirect.destination->get()`.
    pub destination: String,
    /// `ContentTranslationManager::isPendingRevisionSupportEnabled()`: the
    /// bundle is moderated (set by the node form).
    pub moderated: bool,
    /// `isDefaultTranslationAffectedOnly()`: the bundle's
    /// `untranslatable_fields_hide` setting, or a moderated bundle
    /// (`ContentTranslationHooks::entityBundleInfoAlter()`).
    pub affected_only: bool,
    /// `isDefaultTranslation()`.
    pub default_translation: bool,
    /// `$entity->getUntranslated()->toUrl('edit-form')->toString()`.
    pub original_edit_url: String,
    /// The fields hidden on a translation when
    /// [`Self::affected_only`] (set by the node form; see
    /// [`SKIPPED_FIELDS`]).
    pub hidden_fields: Vec<String>,
}

/// The fields `entityFormSharedElements()` hides on a translation of a
/// bundle with [`TranslationFacts::affected_only`]: the entity's fields
/// without `getFieldsToSkipFromTranslationChangesCheck()` (the revision
/// keys and metadata, computed fields).
pub const SKIPPED_FIELDS: [&str; 7] = [
    "vid",
    "revision_translation_affected",
    "revision_uid",
    "revision_timestamp",
    "revision_log",
    "path",
    "moderation_state",
];

/// The facts of a node form with translations (`None` when
/// [`translation_form`] is false).
#[must_use]
pub fn facts(
    ctx: &PageContext,
    node: &ContentEntity,
    users: &[(i64, String)],
) -> Option<TranslationFacts> {
    if !translation_form(node) {
        return None;
    }
    let account = &ctx.account;
    let bundle = node.bundle();
    let translate = account.has_permission("translate any entity")
        || account.has_permission(&format!("translate {bundle} node"));
    let update_access = node_op_access(account, node, "update");
    let access = |op: &str| {
        (translate && account.has_permission(&format!("{op} content translations")))
            || (account.has_permission("translate editable entities") && update_access)
    };
    let uid = node
        .get_value("uid", "target_id")
        .and_then(DbValue::as_i64)
        .unwrap_or(0);
    let anonymous = ctx
        .config
        .string("user.settings", &["anonymous"])
        .unwrap_or_else(|| "Anonymous".into());
    let author_label = users
        .iter()
        .find(|(id, _)| *id == uid)
        .map(|(id, name)| {
            let name = if *id == 0 {
                anonymous.clone()
            } else {
                name.clone()
            };
            format!("{name} ({id})")
        })
        .unwrap_or_default();
    Some(TranslationFacts {
        form_langcode: node.langcode(),
        original_langcode: node.default_translation_langcode(),
        new_translation: node.is_new_translation(),
        translations: node.translation_langcodes(),
        create: access("create"),
        update: access("update"),
        delete: access("delete"),
        entity_delete: node_op_access(account, node, "delete"),
        translation_form: node.is_new_translation() && !update_access,
        author_label,
        anonymous,
        outdated: text(node, "content_translation_outdated", "value") == "1",
        destination: ctx.request.destination.clone(),
        moderated: false,
        affected_only: ctx
            .config
            .value(
                &format!("language.content_settings.node.{bundle}"),
                &[
                    "third_party_settings",
                    "content_translation",
                    "bundle_settings",
                    "untranslatable_fields_hide",
                ],
            )
            .is_some_and(|v| !rupal_render::markup::php_empty(v)),
        default_translation: node.is_default_translation(),
        hidden_fields: Vec::new(),
        original_edit_url: node.id().map_or_else(String::new, |nid| {
            ctx.request.language.path_in_language(
                &format!("/node/{nid}/edit"),
                &node.default_translation_langcode(),
            )
        }),
    })
}

// `entityFormSharedElements()` and its form properties are shared with
// the other entity forms (rupal-entity-form).
pub use rupal_entity_form::translation::{
    CLUE_PROPERTY, HIDE_PROPERTY, SHARED_ELEMENTS, TRANSLATION_FORM_PROPERTY, register_callbacks,
};
