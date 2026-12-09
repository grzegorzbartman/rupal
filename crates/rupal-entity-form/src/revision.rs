//! The revision confirm forms of content entities: `RevisionRevertForm` and `RevisionDeleteForm` (the
//! `revision-revert`/`revision-delete` entity forms of `taxonomy_term`) and
//! node's own `NodeRevisionRevertForm`, `NodeRevisionRevertTranslationForm`
//! and `NodeRevisionDeleteForm`, which differ only in form IDs, the cancel
//! and redirect routes and the log channel ([`Flavor`]).
//!
//! The revert saves `createRevision($revision)` with the log message "Copy
//! of the revision from %date.", the current user, the request time as
//! revision and changed time; the delete is
//! `ContentEntityStorageBase::deleteRevision()`
//! ([`rupal_entity::sql::SqlContentEntityStorage::delete_revision`]).

use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Value as DbValue;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_form::php::t as tr;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::RequestServices;
use rupal_page::config_entity::LogContext;
use rupal_php_compat::{PhpArray, Value};

use crate::arr;

/// Which PHP form class a revision form is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    /// `Drupal\Core\Entity\Form\RevisionRevertForm` /
    /// `RevisionDeleteForm` (the generic entity forms).
    Generic,
    /// `NodeRevisionRevertForm` / `NodeRevisionDeleteForm`.
    Node,
    /// `NodeRevisionRevertTranslationForm` (with the translation's
    /// langcode and language name).
    NodeTranslation,
}

/// Revert or delete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// The revert form.
    Revert,
    /// The delete form.
    Delete,
}

/// A revision confirm form.
#[derive(Clone)]
pub struct RevisionForm {
    /// The PHP class.
    pub flavor: Flavor,
    /// Revert or delete.
    pub operation: Operation,
    /// The revision of the `<type>_revision` route parameter.
    pub revision: ContentEntity,
    /// The label of the entity's bundle (node type, vocabulary).
    pub bundle_label: String,
    /// The revision creation time formatted with the `medium` date format
    /// (`DateFormatter::format()`).
    pub revision_date: String,
    /// `entity.<type>.version_history` is accessible to the current user.
    pub history_access: bool,
    /// `entity.<type>.canonical` is accessible to the current user.
    pub canonical_access: bool,
    /// The translation langcode and its language name
    /// ([`Flavor::NodeTranslation`]).
    pub translation: Option<(String, String)>,
    /// The services of the request.
    pub services: RequestServices,
    /// The current user.
    pub uid: u64,
    /// The site default language.
    pub default_langcode: String,
    /// The `watchdog` data of the request.
    pub log: LogContext,
}

impl std::fmt::Debug for RevisionForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RevisionForm")
            .field("flavor", &self.flavor)
            .field("operation", &self.operation)
            .finish_non_exhaustive()
    }
}

impl RevisionForm {
    fn entity_type(&self) -> &'static str {
        self.revision.entity_type().id
    }

    fn id(&self) -> i64 {
        self.revision.id().unwrap_or(0)
    }

    /// `label()` of the revision.
    #[must_use]
    pub fn label(&self) -> String {
        let t = self.revision.entity_type();
        t.key("label")
            .and_then(|k| self.revision.get_value(k, "value"))
            .and_then(DbValue::to_php_string)
            .unwrap_or_default()
    }

    fn entity_params(&self) -> PhpArray {
        arr(&[(self.entity_type(), Value::Int(self.id()))])
    }

    /// `getCancelUrl()`: node's forms return to the version history; the
    /// generic forms to the version history when the user may see it, else
    /// to the entity.
    fn cancel_url(&self) -> rupal_routing::Url {
        let t = self.entity_type();
        let route = if self.flavor != Flavor::Generic || self.history_access {
            format!("entity.{t}.version_history")
        } else {
            format!("entity.{t}.canonical")
        };
        rupal_routing::Url::from_route(&route, self.entity_params(), PhpArray::new())
    }

    fn question(&self) -> Value {
        let date = Value::str(&self.revision_date);
        match (self.operation, &self.translation) {
            (Operation::Revert, Some((_, language))) => tr(
                "Are you sure you want to revert @language translation to the revision from %revision-date?",
                &[
                    ("@language", Value::str(language)),
                    ("%revision-date", date),
                ],
            ),
            (Operation::Revert, None) => tr(
                "Are you sure you want to revert to the revision from %revision-date?",
                &[("%revision-date", date)],
            ),
            (Operation::Delete, _) => tr(
                "Are you sure you want to delete the revision from %revision-date?",
                &[("%revision-date", date)],
            ),
        }
    }

    fn log_channel(&self) -> &'static str {
        match self.flavor {
            Flavor::Generic => self.revision.entity_type().provider,
            Flavor::Node | Flavor::NodeTranslation => "content",
        }
    }

    async fn log_info(&self, message: &str, revision: i64) {
        self.log
            .log(
                &self.services.conn,
                rupal_logger::RfcLogLevel::Info,
                self.log_channel(),
                message,
                &[
                    ("@type", self.revision.bundle()),
                    ("%title", self.label()),
                    ("%revision", revision.to_string()),
                ],
                "",
            )
            .await;
    }

    async fn revert(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let err = |e: String| rupal_form::FormError::Database(e);
        let t = self.revision.entity_type();
        let storage = SqlContentEntityStorage::new(&self.services.conn, t)
            .await
            .map_err(|e| err(e.to_string()))?;
        let old_revision = self.revision.revision_id().unwrap_or(0);
        let mut revision = self.revision.clone();
        // NodeRevisionRevertTranslationForm::prepareRevertedRevision(): the
        // translation; the untranslated fields are the revision's own for an
        // entity with one language (the merge is not ported).
        if let Some((langcode, _)) = &self.translation {
            revision.switch_translation(langcode);
        }
        let mut revision = storage
            .create_revision(&revision)
            .await
            .map_err(|e| match e {
                rupal_entity::sql::SqlStorageError::NotImplemented(what) => {
                    rupal_form::FormError::NotImplemented(what)
                }
                e => err(e.to_string()),
            })?;
        let now = self.services.time.request_time();
        let one = |p: &str, v: DbValue| vec![vec![(p.to_owned(), v)]];
        let log_message = rupal_form::php::to_str(&tr(
            "Copy of the revision from %date.",
            &[("%date", Value::str(&self.revision_date))],
        ));
        if let Some(k) = t.revision_metadata_key("revision_log_message") {
            revision.set(k, one("value", DbValue::Str(log_message)));
        }
        if let Some(k) = t.revision_metadata_key("revision_user") {
            revision.set(
                k,
                one(
                    "target_id",
                    DbValue::Int(i64::try_from(self.uid).unwrap_or(0)),
                ),
            );
        }
        if let Some(k) = t.revision_metadata_key("revision_created") {
            revision.set(k, one("value", DbValue::Int(now)));
        }
        if t.base_field("changed").is_some() {
            revision.set("changed", one("value", DbValue::Int(now)));
        }
        let save_ctx = SaveContext {
            time: self.services.time.as_ref(),
            current_user: i64::try_from(self.uid).unwrap_or(0),
            default_langcode: &self.default_langcode,
        };
        if self.flavor == Flavor::Generic {
            // RevisionRevertForm::submitForm(): the message and the log
            // entry (with the reverted revision's ID), then `::save`.
            ctx.messenger.add_message(
                tr(
                    "@type %title has been reverted to the revision from %revision-date.",
                    &[
                        ("@type", Value::str(&self.bundle_label)),
                        ("%title", Value::str(&self.label())),
                        ("%revision-date", Value::str(&self.revision_date)),
                    ],
                ),
                "status",
            );
            self.log_info("@type: reverted %title revision %revision.", old_revision)
                .await;
            storage
                .save(&mut revision, &save_ctx)
                .await
                .map_err(|e| err(e.to_string()))?;
        } else {
            storage
                .save(&mut revision, &save_ctx)
                .await
                .map_err(|e| err(e.to_string()))?;
            self.log_info(
                "@type: reverted %title revision %revision.",
                revision.revision_id().unwrap_or(0),
            )
            .await;
            ctx.messenger.add_message(
                tr(
                    "@type %title has been reverted to the revision from %revision-date.",
                    &[
                        ("@type", Value::str(&self.bundle_label)),
                        ("%title", Value::str(&self.label())),
                        ("%revision-date", Value::str(&self.revision_date)),
                    ],
                ),
                "status",
            );
        }
        self.invalidate().await;
        let t = self.entity_type();
        if self.flavor != Flavor::Generic || self.history_access {
            state.set_redirect(&format!("entity.{t}.version_history"), self.entity_params());
        } else if self.canonical_access {
            state.set_redirect(&format!("entity.{t}.canonical"), self.entity_params());
        }
        Ok(())
    }

    async fn delete(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let err = |e: String| rupal_form::FormError::Database(e);
        let t = self.revision.entity_type();
        let storage = SqlContentEntityStorage::new(&self.services.conn, t)
            .await
            .map_err(|e| err(e.to_string()))?;
        let vid = self.revision.revision_id().unwrap_or(0);
        storage.delete_revision(vid).await.map_err(|e| match e {
            rupal_entity::sql::SqlStorageError::NotImplemented(what) => {
                rupal_form::FormError::NotImplemented(what)
            }
            e => err(e.to_string()),
        })?;
        let message = tr(
            "Revision from %revision-date of @type %title has been deleted.",
            &[
                ("%revision-date", Value::str(&self.revision_date)),
                ("@type", Value::str(&self.bundle_label)),
                ("%title", Value::str(&self.label())),
            ],
        );
        if self.flavor == Flavor::Generic {
            ctx.messenger.add_message(message, "status");
            self.log_info("@type: deleted %title revision %revision.", vid)
                .await;
        } else {
            self.log_info("@type: deleted %title revision %revision.", vid)
                .await;
            ctx.messenger.add_message(message, "status");
        }
        let (_, remaining) = storage
            .revision_ids(self.id(), None, 0, 0)
            .await
            .map_err(|e| err(e.to_string()))?;
        let t = self.entity_type();
        let history = format!("entity.{t}.version_history");
        let canonical = format!("entity.{t}.canonical");
        match self.flavor {
            Flavor::Generic => {
                if remaining > 0 && self.history_access {
                    state.set_redirect(&history, self.entity_params());
                } else if self.canonical_access {
                    state.set_redirect(&canonical, self.entity_params());
                }
            }
            Flavor::Node | Flavor::NodeTranslation => {
                let route = if !self.history_access || remaining == 1 {
                    canonical
                } else {
                    history
                };
                state.set_redirect(&route, self.entity_params());
            }
        }
        Ok(())
    }

    /// The cache tags of the entity's save (`<type>:<id>`, `<type>_list`).
    async fn invalidate(&self) {
        let t = self.entity_type();
        crate::invalidate_tags(
            &self.services,
            &[format!("{t}:{}", self.id()), format!("{t}_list")],
        )
        .await;
    }
}

#[async_trait]
impl FormInterface for RevisionForm {
    fn form_id(&self) -> String {
        let t = self.entity_type();
        match (self.flavor, self.operation) {
            (Flavor::Generic, Operation::Revert) => format!("{t}_revision_revert"),
            (Flavor::Generic, Operation::Delete) => format!("{t}_revision_delete"),
            (Flavor::Node, Operation::Revert) => "node_revision_revert_confirm".into(),
            (Flavor::NodeTranslation, _) => "node_revision_revert_translation_confirm".into(),
            (Flavor::Node, Operation::Delete) => "node_revision_delete_confirm".into(),
        }
    }

    fn base_form_id(&self) -> Option<String> {
        (self.flavor == Flavor::Generic).then(|| self.form_id())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let button = match self.operation {
            Operation::Revert => tr("Revert", &[]),
            Operation::Delete => tr("Delete", &[]),
        };
        let mut form = rupal_page::config_entity::confirm_form(
            form,
            self.question(),
            button,
            &self.cancel_url(),
        );
        // getDescription(): ''.
        form.insert(
            "description",
            Value::Array(arr(&[("#markup", Value::str(""))])),
        );
        if self.flavor == Flavor::NodeTranslation {
            // isDefaultTranslationAffectedOnly(): the checkbox is hidden for
            // a bundle whose untranslatable fields affect the default
            // translation only.
            let affected_only = false;
            form.insert(
                "revert_untranslated_fields",
                Value::Array(arr(&[
                    ("#type", Value::str("checkbox")),
                    (
                        "#title",
                        tr("Revert content shared among translations", &[]),
                    ),
                    ("#default_value", Value::Bool(affected_only)),
                    ("#access", Value::Bool(!affected_only)),
                ])),
            );
        }
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match self.operation {
            Operation::Revert => self.revert(state, ctx).await,
            Operation::Delete => self.delete(state, ctx).await,
        }
    }
}

/// The facts of a revision form page that do not depend on the form: the
/// revision, its bundle label, its date and the access of the redirect
/// routes.
///
/// # Errors
///
/// A database error, or no such revision ([`rupal_page::PageError::NotFound`]).
pub async fn load_revision(
    conn: &rupal_database::Connection,
    entity_type: &str,
    revision_id: i64,
) -> Result<ContentEntity, rupal_page::PageError> {
    let setup = |e: String| rupal_page::PageError::Setup(e);
    let t = rupal_entity::entity_type::entity_type(entity_type)
        .ok_or_else(|| setup(format!("no {entity_type} entity type")))?;
    let storage = SqlContentEntityStorage::new(conn, t)
        .await
        .map_err(|e| setup(e.to_string()))?;
    storage
        .load_revision_entity(revision_id)
        .await
        .map_err(|e| setup(e.to_string()))?
        .ok_or(rupal_page::PageError::NotFound)
}

/// `$entity->access($operation)` for the current user of a page.
///
/// # Errors
///
/// A database error.
pub async fn entity_access(
    ctx: &rupal_page::PageContext,
    conn: &rupal_database::Connection,
    entity: &ContentEntity,
    operation: &str,
) -> Result<bool, rupal_page::PageError> {
    let account = crate::access_account(&ctx.account);
    let snapshot = rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot));
    let actx = rupal_entity::access::EntityAccessContext {
        conn,
        hooks: snapshot.as_ref().map(|s| s.hooks()),
        multilingual: ctx.request.language.multilingual,
        content_moderation: ctx.module_exists("content_moderation"),
    };
    rupal_entity::access::access(&actx, entity, operation, &account)
        .await
        .map(|r| r.is_allowed())
        .map_err(|e| rupal_page::PageError::Setup(e.to_string()))
}

/// The default revision of an entity (`load($id)`).
///
/// # Errors
///
/// A database error, or no such entity.
pub async fn load_default(
    conn: &rupal_database::Connection,
    entity: &ContentEntity,
) -> Result<ContentEntity, rupal_page::PageError> {
    let setup = |e: String| rupal_page::PageError::Setup(e);
    let storage = SqlContentEntityStorage::new(conn, entity.entity_type())
        .await
        .map_err(|e| setup(e.to_string()))?;
    storage
        .load_entity(entity.id().unwrap_or(0))
        .await
        .map_err(|e| setup(e.to_string()))?
        .ok_or(rupal_page::PageError::NotFound)
}

/// The revision author of a revision row (`getRevisionUser()`).
#[derive(Debug, Clone)]
pub struct RevisionUser {
    /// `id()` (0: a deleted user, the anonymous user).
    pub uid: i64,
    /// `getAccountName()`.
    pub name: String,
}

impl RevisionUser {
    /// The `#account` object of the `username` theme hook.
    #[must_use]
    pub fn object(&self, profile_access: bool) -> Value {
        let mut methods = PhpArray::new();
        methods.insert("id", Value::str(&self.uid.to_string()));
        methods.insert("label", Value::str(&self.name));
        methods.insert("getDisplayName", Value::str(&self.name));
        methods.insert("getAccountName", Value::str(&self.name));
        methods.insert("isAnonymous", Value::Bool(self.uid == 0));
        methods.insert("isAuthenticated", Value::Bool(self.uid > 0));
        methods.insert("getEntityTypeId", Value::str("user"));
        let mut props = PhpArray::new();
        props.insert(rupal_theme::values::TWIG_METHODS, Value::Array(methods));
        props.insert("uid", Value::Int(self.uid));
        props.insert("name", Value::str(&self.name));
        props.insert("profile_access", Value::Bool(profile_access));
        Value::Object(rupal_php_compat::PhpObject {
            class: rupal_php_compat::ClassName::new("Drupal\\user\\Entity\\User"),
            props,
        })
    }
}

/// Loads the author `uid` of a revision; a missing user is the anonymous
/// user (`user.settings:anonymous`).
///
/// # Errors
///
/// A database error.
pub async fn revision_user(
    ctx: &rupal_page::PageContext,
    conn: &rupal_database::Connection,
    uid: i64,
) -> Result<RevisionUser, rupal_page::PageError> {
    let row = conn
        .fetch_all(
            "SELECT [name] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
            &rupal_database::args![":uid" => uid],
        )
        .await
        .map_err(|e| rupal_page::PageError::Setup(e.to_string()))?;
    Ok(match row.first() {
        Some(r) if uid > 0 => RevisionUser {
            uid,
            name: r
                .get("name")
                .and_then(DbValue::to_php_string)
                .unwrap_or_default(),
        },
        _ => RevisionUser {
            uid: 0,
            name: ctx
                .config
                .string("user.settings", &["anonymous"])
                .unwrap_or_else(|| "Anonymous".into()),
        },
    })
}

/// The template of `NodeController::revisionOverview()`'s first column.
pub const NODE_TEMPLATE: &str = "{% trans %}{{ date }} by {{ username }}{% endtrans %}{% if message %}<p class=\"revision-log\">{{ message }}</p>{% endif %}";

/// The template of `VersionHistoryController::getRevisionDescription()`
/// for an entity with a revision log.
pub const HISTORY_TEMPLATE: &str = "{% trans %} {{ revision }} by {{ username }}{% endtrans %}{% if message %}<p class=\"revision-log\">{{ message }}</p>{% endif %}";

/// The first column of a revision row: the inline template of PHP's
/// controllers with the revision link (`date`/`revision`), the author and
/// the revision log (markup filtered with `Xss::getHtmlTagList()`).
#[must_use]
pub fn revision_description(
    template: &str,
    link: Value,
    user: &RevisionUser,
    profile_access: bool,
    message: &str,
) -> Value {
    let mut context = arr(&[
        ("revision", link.clone()),
        ("date", link),
        (
            "username",
            Value::Array(arr(&[
                ("#theme", Value::str("username")),
                ("#account", user.object(profile_access)),
            ])),
        ),
    ]);
    let mut tags = PhpArray::new();
    for tag in rupal_component::xss::HTML_TAGS {
        tags.push(Value::str(tag));
    }
    context.insert(
        "message",
        if message.is_empty() {
            Value::str("")
        } else {
            Value::Array(arr(&[
                ("#markup", Value::str(message)),
                ("#allowed_tags", Value::Array(tags)),
            ]))
        },
    );
    Value::Array(arr(&[
        ("#type", Value::str("inline_template")),
        ("#template", Value::str(template)),
        ("#context", Value::Array(context)),
        ("#cache", Value::Array(arr(&[("max-age", Value::Int(0))]))),
    ]))
}

/// A `#type link` element.
#[must_use]
pub fn link(title: &str, url: &rupal_routing::Url) -> Value {
    Value::Array(arr(&[
        ("#type", Value::str("link")),
        ("#title", Value::str(title)),
        ("#url", rupal_theme::values::url_value(url)),
    ]))
}
