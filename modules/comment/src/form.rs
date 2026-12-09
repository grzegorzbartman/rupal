//! `CommentForm` (a `ContentEntityForm`, rupal-entity-form), the comment
//! delete form (`DeleteForm`), `CommentController::getReplyForm()`
//! (`comment.reply`) and `CommentController::commentApprove()`
//! (`comment.approve`).
//!
//! Save follows `CommentForm::buildEntity()`, `Comment::preSave()` (thread,
//! name/mail of registered authors), `Comment::postSave()` (host cache tags,
//! `CommentStatistics::update()`) and `CommentForm::save()` (message,
//! redirect to the host with `#comment-<cid>`).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Value as DbValue;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_entity_form::{self as entity_form, ContentEntityForm, RevisionUi, text};
use rupal_field::definitions::{FieldConfigSet, FieldDefinition, field_definitions};
use rupal_field::entity_view::FieldDisplayDefault;
use rupal_field::widget::{WidgetEnv, collect_form_display};
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::item::CommentingStatus;
use crate::statistics::{self, Host};
use crate::{arr, form_err, list, setup};

/// `AnonymousContact::Forbidden` (0): anonymous users may not leave
/// contact information.
const ANONYMOUS_FORBIDDEN: i64 = 0;
/// `AnonymousContact::Required` (2).
const ANONYMOUS_REQUIRED: i64 = 2;

/// The `form` display options of the comment base fields
/// (`Comment::baseFieldDefinitions()`: `subject`; `ContentEntityBase`:
/// `langcode`).
#[must_use]
pub fn comment_base_field_form_options() -> Vec<FieldDisplayDefault> {
    let opt = |name: &str, pairs: &[(&str, Value)]| FieldDisplayDefault {
        name: name.to_owned(),
        configurable: true,
        options: arr(pairs),
    };
    vec![
        opt(
            "langcode",
            &[
                ("type", Value::str("language_select")),
                ("weight", Value::Int(2)),
            ],
        ),
        opt(
            "subject",
            &[
                ("type", Value::str("string_textfield")),
                ("weight", Value::Int(10)),
            ],
        ),
    ]
}

/// The host entity of the form's comment and its comment field.
#[derive(Debug, Clone)]
pub struct HostInfo {
    /// Type, ID and field name.
    pub host: Host,
    /// The host's bundle.
    pub bundle: String,
    /// The host's label (`replyFormTitle()`).
    pub label: String,
    /// The host's owner (`uid`).
    pub owner: i64,
    /// The host's `changed` time.
    pub changed: i64,
    /// The commenting status of the host's field.
    pub status: CommentingStatus,
    /// The comment field's settings (`anonymous`, `preview`, `per_page`, ...).
    pub settings: PhpArray,
}

impl HostInfo {
    fn setting(&self, name: &str) -> i64 {
        self.settings.get(name).map_or(0, rupal_typed_data_int)
    }
}

fn rupal_typed_data_int(v: &Value) -> i64 {
    match v {
        Value::Int(i) => *i,
        Value::Bool(b) => i64::from(*b),
        other => php::to_str(other).trim().parse().unwrap_or(0),
    }
}

/// `CommentForm`.
#[derive(Clone)]
pub struct CommentForm {
    /// The shared content entity form parts.
    pub base: ContentEntityForm,
    /// The commented entity.
    pub host: HostInfo,
    /// The parent comment's thread (a reply).
    pub parent_thread: Option<String>,
    /// `administer comments`.
    pub administer: bool,
    /// `post comments`.
    pub post_comments: bool,
    /// `skip comment approval`.
    pub skip_approval: bool,
    /// The current user is anonymous.
    pub anonymous_user: bool,
    /// `user.settings:anonymous` ("Anonymous").
    pub anonymous_label: String,
    /// The owner's display name (the `uid` autocomplete of moderators).
    pub owner_label: String,
    /// The page and request that `::preview` renders the comment and the
    /// host with (`None`: the preview answers 501).
    pub preview_env: Option<Arc<PreviewEnv>>,
}

/// The page and request of the form's request (`CommentForm::preview()`
/// renders through the view builders, which read them).
#[derive(Clone)]
pub struct PreviewEnv {
    /// The page context.
    pub ctx: PageContext,
    /// The request.
    pub request: Arc<ControllerRequest>,
}

impl std::fmt::Debug for PreviewEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PreviewEnv")
    }
}

impl std::fmt::Debug for CommentForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CommentForm")
    }
}

impl CommentForm {
    fn comment(&self) -> &ContentEntity {
        &self.base.entity
    }

    /// `$comment->id() && hasPermission('administer comments')`.
    fn is_admin(&self) -> bool {
        self.comment().id().is_some() && self.administer
    }

    fn owner_id(&self) -> i64 {
        self.comment()
            .get_value("uid", "target_id")
            .and_then(DbValue::as_i64)
            .unwrap_or(0)
    }

    /// `CommentForm::form()` + `ContentEntityForm::form()`.
    fn form(&self, mut form: PhpArray, state: &FormState) -> rupal_form::Result<PhpArray> {
        let comment = self.comment();
        let is_admin = self.is_admin();
        let anonymous_contact = self.host.setting("anonymous");
        let cache = php::arr_mut(&mut form, "#cache");
        php::push(cache, "contexts", Value::str("user.permissions"));
        php::push(cache, "contexts", Value::str("user.roles:authenticated"));
        php::push(cache, "tags", Value::str("config:user.settings"));
        php::push(
            cache,
            "tags",
            Value::str(&format!(
                "config:field.field.{}.{}.{}",
                self.host.host.entity_type, self.host.bundle, self.host.host.field_name
            )),
        );
        // `Html::getUniqueId('comment_form')`: the rebuild after "Preview"
        // is the second build of the request.
        set(
            &mut form,
            "#id",
            Value::str(if state.get("comment_preview").is_some() {
                "comment-form--2"
            } else {
                "comment-form"
            }),
        );
        set(
            &mut form,
            "#theme",
            list(&[
                &format!(
                    "comment_form__{}__{}__{}",
                    self.host.host.entity_type, self.host.bundle, self.host.host.field_name
                ),
                "comment_form",
            ]),
        );
        if comment.id().is_none() && self.parent_thread.is_none() {
            set(
                &mut form,
                "#action",
                Value::str(&format!(
                    "/comment/reply/{}/{}/{}",
                    self.host.host.entity_type, self.host.host.entity_id, self.host.host.field_name
                )),
            );
        }
        // `$form += $comment_preview` (the preview, the output below it and
        // the title "Preview comment").
        let preview = match state.get("comment_preview") {
            Some(Value::Array(p)) => Some(p.clone()),
            _ => None,
        };
        if let Some(p) = &preview {
            for (k, v) in p.iter() {
                if form.get(k.clone()).is_none() {
                    form.insert(k.clone(), v.clone());
                }
            }
        }
        let mut author = PhpArray::new();
        if is_admin {
            author.insert("#type", Value::str("details"));
            author.insert("#title", t("Administration", &[]));
        }
        let owner_anonymous = self.owner_id() == 0;
        let author_name = if is_admin && owner_anonymous {
            text(comment, "name", "value")
        } else {
            String::new()
        };
        let published = comment
            .get_value("status", "value")
            .and_then(DbValue::as_i64)
            == Some(1);
        let status = if is_admin {
            i64::from(published)
        } else {
            i64::from(self.skip_approval)
        };
        if is_admin && preview.is_none() {
            set(
                &mut form,
                "#title",
                t(
                    "Edit comment %title",
                    &[("%title", Value::str(&text(comment, "subject", "value")))],
                ),
            );
        }
        let required = self.anonymous_user && anonymous_contact == ANONYMOUS_REQUIRED;
        let mut uid = arr(&[
            ("#type", Value::str("entity_autocomplete")),
            ("#target_type", Value::str("user")),
            (
                "#default_value",
                if owner_anonymous {
                    Value::Null
                } else {
                    Value::str(&format!("{} ({})", self.owner_label, self.owner_id()))
                },
            ),
            (
                "#selection_settings",
                Value::Array(arr(&[("include_anonymous", Value::Bool(false))])),
            ),
            ("#title", t("Authored by", &[])),
            (
                "#description",
                t(
                    "Leave blank for %anonymous.",
                    &[("%anonymous", Value::str(&self.anonymous_label))],
                ),
            ),
            ("#access", Value::Bool(is_admin)),
        ]);
        uid.insert("#rupal_candidates", Value::Array(PhpArray::new()));
        author.insert("uid", Value::Array(uid));
        let mut name = arr(&[
            ("#type", Value::str("textfield")),
            (
                "#title",
                if is_admin {
                    t(
                        "Name for @anonymous",
                        &[("@anonymous", Value::str(&self.anonymous_label))],
                    )
                } else {
                    t("Your name", &[])
                },
            ),
            ("#default_value", Value::str(&author_name)),
            ("#required", Value::Bool(required)),
            ("#maxlength", Value::Int(60)),
            ("#access", Value::Bool(self.anonymous_user || is_admin)),
            ("#size", Value::Int(30)),
        ]);
        if is_admin {
            let mut empty = PhpArray::new();
            empty.insert("empty", Value::Bool(true));
            let mut sel = PhpArray::new();
            sel.insert(":input[name=\"uid\"]", Value::Array(empty));
            let mut states = PhpArray::new();
            states.insert("visible", Value::Array(sel));
            name.insert("#states", Value::Array(states));
        }
        author.insert("name", Value::Array(name));
        author.insert(
            "mail",
            Value::Array(arr(&[
                ("#type", Value::str("email")),
                ("#title", t("Email", &[])),
                (
                    "#default_value",
                    Value::str(&text(comment, "mail", "value")),
                ),
                ("#required", Value::Bool(required)),
                ("#maxlength", Value::Int(64)),
                ("#size", Value::Int(30)),
                (
                    "#description",
                    t(
                        "The content of this field is kept private and will not be shown publicly.",
                        &[],
                    ),
                ),
                (
                    "#access",
                    Value::Bool(
                        (owner_anonymous && is_admin)
                            || (self.anonymous_user && anonymous_contact != ANONYMOUS_FORBIDDEN),
                    ),
                ),
            ])),
        );
        author.insert(
            "homepage",
            Value::Array(arr(&[
                ("#type", Value::str("url")),
                ("#title", t("Homepage", &[])),
                (
                    "#default_value",
                    Value::str(&text(comment, "homepage", "value")),
                ),
                ("#maxlength", Value::Int(255)),
                ("#size", Value::Int(30)),
                (
                    "#access",
                    Value::Bool(
                        is_admin
                            || (self.anonymous_user && anonymous_contact != ANONYMOUS_FORBIDDEN),
                    ),
                ),
            ])),
        );
        let created = comment
            .get_value("created", "value")
            .and_then(DbValue::as_i64);
        let mut date = arr(&[
            ("#type", Value::str("datetime")),
            ("#title", t("Authored on", &[])),
            ("#size", Value::Int(20)),
            ("#access", Value::Bool(is_admin)),
        ]);
        date.insert(
            "#default_value",
            match (comment.id(), created) {
                (Some(_), Some(ts)) => Value::Array(arr(&[("__drupal_datetime", Value::Int(ts))])),
                _ => Value::str(""),
            },
        );
        author.insert("date", Value::Array(date));
        let mut options = PhpArray::new();
        options.insert(1, t("Published", &[]));
        options.insert(0, t("Not published", &[]));
        author.insert(
            "status",
            Value::Array(arr(&[
                ("#type", Value::str("radios")),
                ("#title", t("Status", &[])),
                ("#default_value", Value::Int(status)),
                ("#options", Value::Array(options)),
                ("#access", Value::Bool(is_admin)),
            ])),
        );
        set(&mut form, "author", Value::Array(author));
        let mut form = self.base.form(form, RevisionUi::Hidden, &[])?;
        // EntityFormDisplay::processForm(): the `author` extra field's weight
        // (`comment_entity_extra_field_info()`, the stored display: -2).
        if let Some(Value::Array(a)) = form.get_mut("author") {
            a.insert("#weight", Value::Int(-2));
        }
        Ok(form)
    }

    /// `CommentForm::actions()` through `EntityForm::actionsElement()`.
    fn actions(&self, state: &FormState) -> PhpArray {
        let preview = self.host.setting("preview");
        let mut actions = PhpArray::new();
        let mut submit = match entity_form::submit_button() {
            Value::Array(a) => a,
            _ => PhpArray::new(),
        };
        submit.insert("#button_type", Value::str("primary"));
        submit.insert(
            "#access",
            Value::Bool(self.is_admin() || preview != 2 || state.get("comment_preview").is_some()),
        );
        actions.insert("submit", Value::Array(submit));
        actions.insert(
            "preview",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Preview", &[])),
                ("#access", Value::Bool(preview != 0)),
                ("#submit", list(&["::submitForm", "::preview"])),
            ])),
        );
        entity_form::actions_element(actions)
    }

    /// `CommentForm::buildEntity()` with `ContentEntityForm::buildEntity()`.
    fn build_entity(&self, state: &FormState) -> ContentEntity {
        let mut comment = self.base.copy_form_values(state);
        self.base.copy_top_level_values(
            &mut comment,
            state,
            &["name", "mail", "homepage", "status"],
        );
        let now = self.base.services.time.request_time();
        let created = match (self.comment().id(), state.values.get("date")) {
            (Some(_), _) => self
                .comment()
                .get_value("created", "value")
                .and_then(DbValue::as_i64)
                .unwrap_or(now),
            _ => now,
        };
        comment.set(
            "created",
            vec![vec![("value".into(), DbValue::Int(created))]],
        );
        let mut author_id = state.values.get("uid").and_then(|v| match v {
            Value::Null => None,
            v => Some(rupal_typed_data_int(v)),
        });
        if self.is_admin() {
            author_id = Some(author_id.unwrap_or(0));
        }
        let name_access = self.anonymous_user || self.is_admin();
        let author_id = match author_id {
            Some(id) => {
                if id == 0 && name_access {
                    let name = state
                        .values
                        .get("name")
                        .map(php::to_str)
                        .unwrap_or_default();
                    comment.set("name", vec![vec![("value".into(), DbValue::Str(name))]]);
                } else {
                    comment.set("name", Vec::new());
                }
                id
            }
            None => self.base.current_uid(),
        };
        comment.set(
            "uid",
            vec![vec![("target_id".into(), DbValue::Int(author_id))]],
        );
        // The subject from the body when it is empty.
        if text(&comment, "subject", "value").trim().is_empty() {
            let body = text(&comment, "comment_body", "value");
            if !body.trim().is_empty() {
                let plain = rupal_component::html::decode_entities(&strip_tags(&body));
                let subject = rupal_component::unicode::truncate(plain.trim(), 29, true, true, 1);
                comment.set(
                    "subject",
                    vec![vec![("value".into(), DbValue::Str(subject))]],
                );
            }
            if text(&comment, "subject", "value").trim().is_empty() {
                comment.set(
                    "subject",
                    vec![vec![("value".into(), DbValue::Str("(No subject)".into()))]],
                );
            }
        }
        comment
    }

    /// `CommentNameConstraintValidator::validate()`: an anonymous author may
    /// not use a registered user's name (case-insensitive like
    /// `loadByProperties()`), a named owner must match the name, and the
    /// name is required when the comment field requires the anonymous
    /// contact details.
    async fn comment_name_violations(
        &self,
        comment: &ContentEntity,
    ) -> rupal_form::Result<Vec<rupal_typed_data::Violation>> {
        let conn = &self.base.services.conn;
        let name = comment
            .get_value("name", "value")
            .and_then(DbValue::to_php_string);
        let owner = comment
            .get_value("uid", "target_id")
            .and_then(DbValue::as_i64)
            .unwrap_or(0);
        let violation = |message: Value| rupal_typed_data::Violation {
            property_path: "name".into(),
            message: php::to_str(&message),
            constraint: "CommentName".into(),
        };
        let mut out = Vec::new();
        match name.as_deref() {
            Some(n) if !n.is_empty() && owner == 0 => {
                let taken = conn
                    .fetch_field(
                        "SELECT 1 FROM {users_field_data} WHERE LOWER([name]) = LOWER(:n)",
                        &rupal_database::args![":n" => n.to_owned()],
                    )
                    .await
                    .map_err(form_err)?
                    .is_some();
                if taken {
                    out.push(violation(t(
                        "The name you used (%name) belongs to a registered user.",
                        &[("%name", Value::str(n))],
                    )));
                }
            }
            Some(n) if !n.is_empty() => {
                let account = conn
                    .fetch_field(
                        "SELECT [name] FROM {users_field_data} WHERE [uid] = :u AND [default_langcode] = 1",
                        &rupal_database::args![":u" => owner],
                    )
                    .await
                    .map_err(form_err)?
                    .and_then(|v| v.to_php_string())
                    .unwrap_or_default();
                if account != n {
                    out.push(violation(t(
                        "The specified author name does not match the comment author.",
                        &[],
                    )));
                }
            }
            _ => {}
        }
        if owner == 0
            && name.as_deref().is_none_or(|n| n.is_empty() || n == "0")
            && self.host.setting("anonymous") == ANONYMOUS_REQUIRED
        {
            out.push(violation(t("You have to specify a valid author.", &[])));
        }
        Ok(out)
    }

    /// `CommentForm::save()`.
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let mut comment = self.build_entity(state);
        let is_new = comment.is_new();
        let host = &self.host.host;
        let host_url = rupal_routing::Url::from_route(
            "entity.node.canonical",
            arr(&[("node", Value::Int(host.entity_id))]),
            PhpArray::new(),
        );
        if !(self.post_comments && (self.administer || self.host.status == CommentingStatus::Open))
        {
            ctx.messenger.add_message(
                t(
                    "Comment: unauthorized comment submitted or comment submitted to a closed post %subject.",
                    &[("%subject", Value::str(&text(&comment, "subject", "value")))],
                ),
                "error",
            );
            state.redirect = Some(host_url);
            return Ok(());
        }
        // Comment::preSave().
        if is_new {
            let thread = statistics::new_thread(
                &self.base.services.conn,
                host,
                self.parent_thread.as_deref(),
            )
            .await
            .map_err(form_err)?;
            comment.set("thread", vec![vec![("value".into(), DbValue::Str(thread))]]);
        }
        let owner = comment
            .get_value("uid", "target_id")
            .and_then(DbValue::as_i64)
            .unwrap_or(0);
        if owner != 0 {
            comment.set("name", Vec::new());
            comment.set("mail", Vec::new());
        }
        self.base.update_changed_time(&mut comment);
        let cid = self.base.save(&mut comment).await?;
        // Comment::postSave(): the host's cache tags, the statistics.
        entity_form::invalidate_tags(
            &self.base.services,
            &[format!("{}:{}", host.entity_type, host.entity_id)],
        )
        .await;
        statistics::update(
            &self.base.services.conn,
            host,
            self.host.owner,
            self.host.changed,
        )
        .await
        .map_err(form_err)?;
        state.set_value("cid", Value::Int(cid));
        let published = comment
            .get_value("status", "value")
            .and_then(DbValue::as_i64)
            == Some(1);
        let message = if !published && !self.administer {
            "Your comment has been queued for review by site administrators and will be published after approval."
        } else if is_new {
            "Your comment has been posted."
        } else {
            "Your comment has been updated."
        };
        ctx.messenger.add_message(t(message, &[]), "status");
        // Redirect to the comment on the host (one page: `per_page` is not
        // applied, `getDisplayOrdinal()` is not ported).
        state.redirect = Some(rupal_routing::Url::from_route(
            "entity.node.canonical",
            arr(&[("node", Value::Int(host.entity_id))]),
            arr(&[("fragment", Value::str(&format!("comment-{cid}")))]),
        ));
        Ok(())
    }
}

impl CommentForm {
    /// `CommentForm::preview()`: the comment as the view builder renders it
    /// in preview (`in_preview`), above the form; below the form the parent
    /// comment of a reply (when published) or the host with its comment
    /// field hidden; the title "Preview comment"; then a rebuild.
    async fn preview(&self, state: &mut FormState) -> rupal_form::Result<()> {
        let Some(env) = &self.preview_env else {
            return Err(rupal_form::FormError::NotImplemented(
                "the comment preview of a form without its request".into(),
            ));
        };
        let (ctx, request) = (&env.ctx, &env.request);
        let page_err = |e: PageError| rupal_form::FormError::Logic(e.to_string());
        let mut preview = PhpArray::new();
        let comment = self.build_entity(state);
        if state.errors.is_empty() {
            let mut build = crate::view::preview_element(ctx, request, &comment)
                .await
                .map_err(page_err)?;
            build.insert("#weight", Value::Int(-100));
            preview.insert("comment_preview", Value::Array(build));
        }
        let pid = comment
            .get_value("pid", "target_id")
            .and_then(DbValue::as_i64)
            .filter(|p| *p > 0);
        let mut below = match pid {
            Some(pid) => {
                // The parent comment when it is published.
                let published = self
                    .base
                    .services
                    .conn
                    .fetch_field(
                        "SELECT [status] FROM {comment_field_data} WHERE [cid] = :cid AND [default_langcode] = 1",
                        &rupal_database::args![":cid" => pid],
                    )
                    .await
                    .map_err(form_err)?
                    .and_then(|v| v.as_i64())
                    == Some(1);
                let mut list = if published {
                    crate::view::view_multiple(ctx, request, &[pid], "full")
                        .await
                        .map_err(page_err)?
                } else {
                    PhpArray::new()
                };
                match list.remove(pid) {
                    Some(Value::Array(parent)) => parent,
                    _ => PhpArray::new(),
                }
            }
            None => host_view_hidden(ctx, request, &self.host)
                .await
                .map_err(page_err)?
                .unwrap_or_default(),
        };
        below.insert("#weight", Value::Int(200));
        preview.insert("comment_output_below", Value::Array(below));
        preview.insert("#title", t("Preview comment", &[]));
        state.set("comment_preview", Value::Array(preview));
        state.rebuild = true;
        Ok(())
    }
}

/// The host's full view with its comment field hidden
/// (`CommentingStatus::Hidden` on a clone: no comments, no second form);
/// `None` for a host that is not a node.
async fn host_view_hidden(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    host: &HostInfo,
) -> Result<Option<PhpArray>, PageError> {
    if host.host.entity_type != "node" {
        return Ok(None);
    }
    let conn = &request.services.conn;
    let Some(mut page) =
        rupal_module_node::view::load(conn, &ctx.config, host.host.entity_id).await?
    else {
        return Ok(None);
    };
    page.node.set(
        &host.host.field_name,
        vec![vec![("status".into(), DbValue::Int(0))]],
    );
    let mut build = rupal_module_node::view::view(ctx, &page, "full")?;
    build.remove("#cache");
    Ok(Some(build))
}

/// `strip_tags()` for the subject of a comment without one.
fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

#[async_trait]
impl FormInterface for CommentForm {
    fn form_id(&self) -> String {
        format!("comment_{}_form", self.comment().bundle())
    }

    fn base_form_id(&self) -> Option<String> {
        Some("comment_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        if let Some(cid) = self.comment().id() {
            entity_form::add_cache_dependency(&mut form, &format!("comment:{cid}"), false);
        }
        // The widget state of unlimited fields ("Add another item", the
        // deltas posted back: `ContentEntityForm::rebuilt()`).
        let rebuilt = self.base.rebuilt(state).map(|base| Self {
            base,
            ..self.clone()
        });
        let this = rebuilt.as_ref().unwrap_or(self);
        let mut form = this.form(form, state)?;
        set(&mut form, "actions", Value::Array(self.actions(state)));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let comment = self.build_entity(state);
        // The entity-level `CommentName` constraint is validated before the
        // fields (`RecursiveContextualValidator::validateNode()`).
        let mut violations = self.comment_name_violations(&comment).await?;
        violations.extend(self.base.violations(&comment).await?);
        // CommentForm::flagViolations(): the fields outside the form
        // display, then the widgets.
        for (field, element) in [("created", "date"), ("name", "name")] {
            for v in violations
                .iter()
                .filter(|v| v.property_path.split('.').next() == Some(field))
            {
                // The violation's message is HTML (`%name` placeholders).
                state.set_error_by_name(element, rupal_render::markup::markup_value(&v.message))?;
            }
        }
        self.base.flag_violations(state, violations)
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
            "validateForm" => self.validate_form(form, state, ctx).await,
            "submitForm" => Ok(()),
            "save" => self.save(state, ctx).await,
            "preview" => self.preview(state).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

/// The comment delete form (`Drupal\comment\Form\DeleteForm`).
#[derive(Clone)]
pub struct CommentDeleteForm {
    comment: ContentEntity,
    host: HostInfo,
    services: RequestServices,
}

impl std::fmt::Debug for CommentDeleteForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CommentDeleteForm")
    }
}

#[async_trait]
impl FormInterface for CommentDeleteForm {
    fn form_id(&self) -> String {
        format!("comment_{}_delete_form", self.comment.bundle())
    }

    fn base_form_id(&self) -> Option<String> {
        Some("comment_confirm_form".into())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let cid = self.comment.id().unwrap_or(0);
        // DeleteForm::getCancelUrl(): the host entity.
        let cancel = rupal_routing::Url::from_route(
            "entity.node.canonical",
            arr(&[("node", Value::Int(self.host.host.entity_id))]),
            PhpArray::new(),
        );
        let mut form = entity_form::confirm_form(
            form,
            &format!("comment:{cid}"),
            t(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str("comment")),
                    (
                        "%label",
                        Value::str(&text(&self.comment, "subject", "value")),
                    ),
                ],
            ),
            &cancel,
        );
        // DeleteForm::getDescription().
        set(
            &mut form,
            "description",
            Value::Array(arr(&[(
                "#markup",
                t(
                    "Any replies to this comment will be lost. This action cannot be undone.",
                    &[],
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
        let cid = self.comment.id().unwrap_or(0);
        delete_comment(&self.services, &self.comment, &self.host)
            .await
            .map_err(form_err)?;
        let _ = cid;
        // DeleteForm::getDeletionMessage().
        ctx.messenger.add_message(
            t("The comment and all its replies have been deleted.", &[]),
            "status",
        );
        state.redirect = Some(rupal_routing::Url::from_route(
            "entity.node.canonical",
            arr(&[("node", Value::Int(self.host.host.entity_id))]),
            PhpArray::new(),
        ));
        Ok(())
    }
}

/// `$comment->delete()`: the comment, then its replies
/// (`Comment::postDelete()`: `getChildCids()`, recursively), then the
/// statistics of the host.
async fn delete_comment(
    services: &RequestServices,
    comment: &ContentEntity,
    host: &HostInfo,
) -> Result<(), String> {
    let conn = &services.conn;
    let mut pending = vec![comment.id().unwrap_or(0)];
    while let Some(cid) = pending.pop() {
        entity_form::delete_entity(conn, "comment", cid).await?;
        let children = conn
            .fetch_all(
                "SELECT [cid] FROM {comment_field_data} WHERE [pid] = :cid AND [default_langcode] = 1",
                &rupal_database::args![":cid" => cid],
            )
            .await
            .map_err(|e| e.to_string())?;
        for row in children {
            if let Some(c) = row.get("cid").and_then(|v| {
                v.as_i64()
                    .or_else(|| v.to_php_string().and_then(|s| s.parse().ok()))
            }) {
                pending.push(c);
            }
        }
        entity_form::invalidate_tags(services, &[format!("comment:{cid}")]).await;
    }
    entity_form::invalidate_tags(
        services,
        &[
            format!("{}:{}", host.host.entity_type, host.host.entity_id),
            "comment_list".to_owned(),
        ],
    )
    .await;
    statistics::update(conn, &host.host, host.owner, host.changed).await
}

fn needs_request() -> PageError {
    PageError::NotImplemented("the comment forms need the request".into())
}

async fn storage(
    conn: &rupal_database::Connection,
) -> Result<SqlContentEntityStorage<'_>, PageError> {
    let t = rupal_entity::entity_type::entity_type("comment")
        .ok_or_else(|| setup("no comment entity type"))?;
    SqlContentEntityStorage::new(conn, t).await.map_err(setup)
}

async fn load_comment(
    ctx: &PageContext,
    req: &ControllerRequest,
) -> Result<ContentEntity, PageError> {
    let cid = ctx
        .request
        .raw_parameter("comment")
        .and_then(|n| n.parse::<i64>().ok())
        .ok_or_else(|| setup("no comment parameter"))?;
    storage(&req.services.conn)
        .await?
        .load_entity(cid)
        .await
        .map_err(setup)?
        .ok_or_else(|| setup(format!("comment {cid} vanished")))
}

fn field_set(ctx: &PageContext) -> Result<FieldConfigSet, PageError> {
    FieldConfigSet::from_config(
        ctx.config
            .objects
            .iter()
            .filter(|(n, _)| {
                n.starts_with("field.field.")
                    || n.starts_with("field.storage.")
                    || n.starts_with("core.base_field_override.")
            })
            .map(|(n, a)| (n.as_str(), a)),
    )
    .map_err(setup)
}

/// The host node and its comment field (only node hosts are ported).
async fn host_info(
    ctx: &PageContext,
    req: &ControllerRequest,
    entity_type: &str,
    entity_id: i64,
    field_name: &str,
) -> Result<HostInfo, PageError> {
    if entity_type != "node" {
        return Err(PageError::NotImplemented(format!(
            "comments on {entity_type} entities"
        )));
    }
    let t = rupal_entity::entity_type::entity_type("node")
        .ok_or_else(|| setup("no node entity type"))?;
    let node = SqlContentEntityStorage::new(&req.services.conn, t)
        .await
        .map_err(setup)?
        .load_entity(entity_id)
        .await
        .map_err(setup)?
        .ok_or_else(|| setup(format!("node {entity_id} vanished")))?;
    let bundle = node.bundle();
    let settings = ctx
        .config
        .objects
        .get(&format!("field.field.node.{bundle}.{field_name}"))
        .and_then(|f| match f.get("settings") {
            Some(Value::Array(s)) => Some(s.clone()),
            _ => None,
        })
        .unwrap_or_default();
    let int = |f: &str, p: &str| node.get_value(f, p).and_then(DbValue::as_i64).unwrap_or(0);
    // CommentFieldItemList::get(): a host saved before the field existed has
    // no item; its status is the field's default value.
    let status = if node.get(field_name).is_empty() {
        ctx.config
            .value(
                &format!("field.field.node.{bundle}.{field_name}"),
                &["default_value"],
            )
            .and_then(Value::as_array)
            .and_then(|a| a.get(0i64))
            .and_then(|first| first.get("status"))
            .map_or(0, rupal_typed_data_int)
    } else {
        int(field_name, "status")
    };
    Ok(HostInfo {
        host: Host {
            entity_type: entity_type.to_owned(),
            entity_id,
            field_name: field_name.to_owned(),
        },
        status: CommentingStatus::from_int(status),
        owner: int("uid", "target_id"),
        changed: int("changed", "value"),
        label: text(&node, "title", "value"),
        bundle,
        settings,
    })
}

async fn comment_form(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    comment: ContentEntity,
    host: HostInfo,
    parent_thread: Option<String>,
) -> Result<CommentForm, PageError> {
    let conn = &req.services.conn;
    let bundle = comment.bundle();
    let fields: Vec<FieldDefinition> =
        field_definitions("comment", &bundle, &field_set(ctx)?).map_err(setup)?;
    let display = collect_form_display(
        |n| ctx.config.get(n),
        "comment",
        &bundle,
        "default",
        &comment_base_field_form_options(),
    );
    let timezone = ctx
        .config
        .string("system.date", &["timezone", "default"])
        .unwrap_or_else(|| "UTC".into());
    let cid = comment.id();
    let env = WidgetEnv {
        entity_bundle: bundle.clone(),
        entity_langcode: comment.langcode(),
        ckeditor5: ctx.modules.iter().any(|m| m == "ckeditor5"),
        media: ctx.module_exists("media"),
        layout_builder: ctx.module_exists("layout_builder"),
        text_formats: entity_form::text_formats(ctx),
        current_uid: i64::try_from(ctx.account.uid).unwrap_or(0),
        candidates: Vec::new(),
        entity_is_new: comment.is_new(),
        entity_type: "comment".into(),
        entity_id: cid,
        internal_path: cid.map(|c| format!("comment/{c}")),
        labels: Vec::new(),
        timezone,
        hash_salt: ctx.config.hash_salt.clone(),
        has_advanced: false,
        comment_counts: Vec::new(),
        ..WidgetEnv::default()
    };
    let edit_denied =
        entity_form::edit_denied_fields(conn, &ctx.account, &comment, &display).await?;
    let owner = comment
        .get_value("uid", "target_id")
        .and_then(DbValue::as_i64)
        .unwrap_or(0);
    let owner_label = conn
        .fetch_field(
            "SELECT [name] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
            &rupal_database::args![":uid" => owner],
        )
        .await
        .map_err(setup)?
        .and_then(|v| v.to_php_string())
        .unwrap_or_default();
    let default_langcode = ctx
        .config
        .string("system.site", &["default_langcode"])
        .unwrap_or_else(|| "en".into());
    Ok(CommentForm {
        base: ContentEntityForm {
            entity: comment,
            fields,
            display,
            env,
            edit_denied,
            services: req.services.clone(),
            default_langcode,
        },
        host,
        parent_thread,
        administer: ctx.account.has_permission("administer comments"),
        post_comments: ctx.account.has_permission("post comments"),
        skip_approval: ctx.account.has_permission("skip comment approval"),
        anonymous_user: !ctx.account.is_authenticated(),
        anonymous_label: ctx
            .config
            .string("user.settings", &["anonymous"])
            .unwrap_or_else(|| "Anonymous".into()),
        owner_label,
        preview_env: None,
    })
}

impl CommentForm {
    /// The request for `::preview` (set by the controllers that take the
    /// form's POST: the reply and edit pages; the form of the host's page
    /// posts to the reply page).
    fn with_preview(mut self, ctx: &PageContext, request: &Arc<ControllerRequest>) -> Self {
        self.preview_env = Some(Arc::new(PreviewEnv {
            ctx: ctx.clone(),
            request: Arc::clone(request),
        }));
        self
    }
}

pub(crate) fn comment_form_context(
    form: &CommentForm,
    ctx: &PageContext,
    req: &ControllerRequest,
) -> FormContext {
    let mut fctx = rupal_page::form::form_context(ctx, req);
    entity_form::register_selection_settings_key(&mut fctx, form.base.env.hash_salt.clone());
    fctx
}

/// `CommentController::getReplyForm()` and `CommentLazyBuilders::renderForm()`:
/// the form of a new comment (a reply to `pid`) on the host, and the
/// host's label.
pub(crate) async fn new_comment_form(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    entity_type: &str,
    entity_id: i64,
    field_name: &str,
    pid: Option<i64>,
) -> Result<(CommentForm, String), PageError> {
    let host = host_info(ctx, request, entity_type, entity_id, field_name).await?;
    let comment_type = ctx
        .config
        .string(
            &format!("field.storage.{entity_type}.{field_name}"),
            &["settings", "comment_type"],
        )
        .unwrap_or_else(|| "comment".into());
    let langcode = ctx
        .config
        .string("system.site", &["default_langcode"])
        .unwrap_or_else(|| "en".into());
    let save_ctx = SaveContext {
        time: request.services.time.as_ref(),
        current_user: i64::try_from(ctx.account.uid).unwrap_or(0),
        default_langcode: &langcode,
    };
    let mut values = vec![
        ("comment_type".to_owned(), Value::str(&comment_type)),
        ("entity_id".to_owned(), Value::Int(entity_id)),
        ("entity_type".to_owned(), Value::str(entity_type)),
        ("field_name".to_owned(), Value::str(field_name)),
    ];
    let mut parent_thread = None;
    if let Some(pid) = pid {
        values.push(("pid".to_owned(), Value::Int(pid)));
        parent_thread = request
                .services
                .conn
                .fetch_field(
                    "SELECT [thread] FROM {comment_field_data} WHERE [cid] = :cid AND [default_langcode] = 1",
                    &rupal_database::args![":cid" => pid],
                )
                .await
                .map_err(setup)?
                .and_then(|v| v.to_php_string());
    }
    let mut comment = storage(&request.services.conn)
        .await?
        .create(&values, &save_ctx)
        .await
        .map_err(setup)?;
    // Comment::getDefaultStatus().
    let status = i64::from(ctx.account.has_permission("skip comment approval"));
    comment.set("status", vec![vec![("value".into(), DbValue::Int(status))]]);
    comment.set(
        "hostname",
        vec![vec![("value".into(), DbValue::Str(String::new()))]],
    );
    let label = host.label.clone();
    let form = comment_form(ctx, request, comment, host, parent_thread).await?;
    Ok((form, label))
}

/// `CommentController::getReplyForm()` (`comment.reply`).
#[plugin(Controller, id = "Drupal\\comment\\Controller\\CommentController.getReplyForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\comment\\Controller\\CommentController::getReplyForm"),
})]
#[derive(Debug)]
pub struct CommentReplyController;

impl CreatePlugin<Controller> for CommentReplyController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for CommentReplyController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let raw = |k: &str| ctx.request.raw_parameter(k).unwrap_or_default().to_owned();
            let entity_type = raw("entity_type");
            let entity_id = raw("entity")
                .parse::<i64>()
                .map_err(|_| setup("no entity parameter"))?;
            let field_name = raw("field_name");
            let pid = raw("pid").parse::<i64>().ok().filter(|p| *p > 0);
            let (form, label) =
                new_comment_form(ctx, request, &entity_type, entity_id, &field_name, pid).await?;
            let form = form.with_preview(ctx, request);
            let fctx = comment_form_context(&form, ctx, request);
            let mut response = rupal_page::form::run_form(&form, fctx).await?;
            // CommentController::getReplyForm(): a new comment on the host
            // shows the host's full view above the form, with its comment
            // field hidden (no comments, no second form).
            if let (ControllerResponse::Page(c), None) = (&mut response, pid)
                && let Some(host) = host_view_hidden(ctx, request, &form.host).await?
            {
                let mut build = PhpArray::new();
                build.insert("commented_entity", Value::Array(host));
                build.insert("comment_form", Value::Array(c.element.to_php()));
                c.element = rupal_render::Element::from_php(&build).map_err(setup)?;
            }
            // A reply shows the parent comment above the form
            // (`CommentViewBuilder::view($comment)`).
            if let (ControllerResponse::Page(c), Some(pid)) = (&mut response, pid) {
                let mut list = crate::view::view_multiple(ctx, request, &[pid], "full").await?;
                if let Some(Value::Array(parent)) = list.remove(pid) {
                    let mut build = PhpArray::new();
                    build.insert("comment_parent", Value::Array(parent));
                    build.insert("comment_form", Value::Array(c.element.to_php()));
                    c.element = rupal_render::Element::from_php(&build).map_err(setup)?;
                }
            }
            // CommentController::replyFormTitle().
            if let ControllerResponse::Page(c) = &mut response {
                c.title = Some(t(
                    "Add new comment to %label",
                    &[("%label", Value::str(&label))],
                ));
            }
            Ok(response)
        })
    }
}

/// `entity_form.comment.default` (`entity.comment.edit_form`).
#[plugin(Controller, id = "entity_form.comment.default", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.comment.default"),
})]
#[derive(Debug)]
pub struct CommentEditController;

impl CreatePlugin<Controller> for CommentEditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

async fn comment_host(
    ctx: &PageContext,
    req: &ControllerRequest,
    comment: &ContentEntity,
) -> Result<HostInfo, PageError> {
    let entity_type = text(comment, "entity_type", "value");
    let entity_id = comment
        .get_value("entity_id", "target_id")
        .and_then(DbValue::as_i64)
        .unwrap_or(0);
    let field_name = text(comment, "field_name", "value");
    host_info(ctx, req, &entity_type, entity_id, &field_name).await
}

impl HtmlController for CommentEditController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let comment = load_comment(ctx, request).await?;
            let host = comment_host(ctx, request, &comment).await?;
            let form = comment_form(ctx, request, comment, host, None)
                .await?
                .with_preview(ctx, request);
            let fctx = comment_form_context(&form, ctx, request);
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

/// `entity_form.comment.delete` (`entity.comment.delete_form`).
#[plugin(Controller, id = "entity_form.comment.delete", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.comment.delete"),
})]
#[derive(Debug)]
pub struct CommentDeleteController;

impl CreatePlugin<Controller> for CommentDeleteController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for CommentDeleteController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let comment = load_comment(ctx, request).await?;
            let host = comment_host(ctx, request, &comment).await?;
            let form = CommentDeleteForm {
                comment,
                host,
                services: request.services.clone(),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

/// `CommentController::commentApprove()` (`comment.approve`): publishes the
/// comment, "Comment approved.", redirect to the comment's permalink on the
/// host (`/node/N#comment-C`, as the permalink route resolves).
#[plugin(Controller, id = "Drupal\\comment\\Controller\\CommentController.commentApprove", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\comment\\Controller\\CommentController::commentApprove"),
})]
#[derive(Debug)]
pub struct CommentApproveController;

impl CreatePlugin<Controller> for CommentApproveController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for CommentApproveController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let mut comment = load_comment(ctx, request).await?;
            let host = comment_host(ctx, request, &comment).await?;
            comment.set("status", vec![vec![("value".into(), DbValue::Int(1))]]);
            let langcode = ctx
                .config
                .string("system.site", &["default_langcode"])
                .unwrap_or_else(|| "en".into());
            let save_ctx = SaveContext {
                time: request.services.time.as_ref(),
                current_user: i64::try_from(ctx.account.uid).unwrap_or(0),
                default_langcode: &langcode,
            };
            // ChangedItem::preSave(): `changed` follows the request time.
            comment.set(
                "changed",
                vec![vec![(
                    "value".into(),
                    DbValue::Int(request.services.time.request_time()),
                )]],
            );
            let cid = storage(&request.services.conn)
                .await?
                .save(&mut comment, &save_ctx)
                .await
                .map_err(setup)?;
            entity_form::invalidate_tags(
                &request.services,
                &[format!("{}:{}", host.host.entity_type, host.host.entity_id)],
            )
            .await;
            statistics::update(&request.services.conn, &host.host, host.owner, host.changed)
                .await
                .map_err(setup)?;
            let messenger = rupal_page::form::form_context(ctx, request).messenger;
            messenger.add_message(t("Comment approved.", &[]), "status");
            // Comment::permalink(), absolute: the host with `#comment-<cid>`
            // (path aliases of the host are not applied).
            let location = format!(
                "http://{}/node/{}#comment-{cid}",
                rupal_page::form::http_host(ctx),
                host.host.entity_id
            );
            Ok(ControllerResponse::Redirect {
                status: 302,
                location,
            })
        })
    }
}

/// `CommentController::redirectNode()` (`comment.node_redirect`,
/// `/comment/{node}/reply`): a 302 to the reply form of the first comment
/// field of nodes (`CommentManager::getFields('node')`, the field map of
/// the `comment` field type; Rupal takes the `field.storage.node.*`
/// configs of type `comment` in name order), else 404.
#[plugin(Controller, id = "Drupal\\comment\\Controller\\CommentController.redirectNode", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\comment\\Controller\\CommentController::redirectNode"),
})]
#[derive(Debug)]
pub struct CommentNodeRedirectController;

impl CreatePlugin<Controller> for CommentNodeRedirectController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// The comment field names of nodes, in name order.
///
/// # Errors
///
/// Config storage errors.
pub async fn node_comment_fields(
    conn: &rupal_database::Connection,
) -> Result<Vec<String>, PageError> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let names = storage
        .list_all("", "field.storage.node.")
        .await
        .map_err(setup)?;
    let rows = storage.read_multiple("", &names).await.map_err(setup)?;
    let mut fields: Vec<String> = rows
        .into_iter()
        .filter(|(_, data)| data.get("type").and_then(Value::as_str) == Some("comment"))
        .filter_map(|(name, _)| name.strip_prefix("field.storage.node.").map(str::to_owned))
        .collect();
    fields.sort();
    Ok(fields)
}

impl HtmlController for CommentNodeRedirectController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let nid = ctx
                .request
                .raw_parameter("node")
                .ok_or(PageError::NotFound)?
                .to_owned();
            let fields = node_comment_fields(&request.services.conn).await?;
            let Some(field_name) = fields.first() else {
                return Err(PageError::NotFound);
            };
            // ControllerBase::redirect(): the absolute URL of the route.
            let url = rupal_routing::Url::from_route(
                "comment.reply",
                arr(&[
                    ("entity_type", Value::str("node")),
                    ("entity", Value::str(&nid)),
                    ("field_name", Value::str(field_name)),
                ]),
                arr(&[("absolute", Value::Bool(true))]),
            );
            let location = rupal_routing::UrlGenerator::new(
                &request.services.routes,
                ctx.request
                    .language
                    .url_context(rupal_page::form::http_host(ctx)),
            )
            .to_string(&url)
            .map_err(setup)?
            .url;
            Ok(ControllerResponse::Redirect {
                status: 302,
                location,
            })
        })
    }
}

/// `$comment->delete()` by ID for the "Delete all comments" batch of the
/// uninstall page: a comment that a
/// parent's delete already removed is skipped.
fn delete_registered<'a>(
    ctx: &'a PageContext,
    request: &'a ControllerRequest,
    cid: i64,
) -> rupal_page::entity_delete::DeleteFuture<'a> {
    Box::pin(async move {
        let storage = storage(&request.services.conn)
            .await
            .map_err(|e| e.to_string())?;
        let Some(comment) = storage.load_entity(cid).await.map_err(|e| e.to_string())? else {
            return Ok(());
        };
        let host = comment_host(ctx, request, &comment)
            .await
            .map_err(|e| e.to_string())?;
        delete_comment(&request.services, &comment, &host).await
    })
}

inventory::submit! {
    rupal_page::entity_delete::EntityDelete {
        entity_type: "comment",
        delete: delete_registered,
    }
}
