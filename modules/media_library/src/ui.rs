//! `MediaLibraryUiBuilder`: the access
//! check of the media library UI (`media_library.ui` and the widget displays
//! of the `media_library` view) and the hash key of [`MediaLibraryState`].

use std::borrow::Cow;
use std::sync::Arc;

use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController,
};
use rupal_page::custom_access::{AccessFuture, CustomAccess, CustomAccessArgs, CustomAccessCheck};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::state::MediaLibraryState;

/// The callable of `media_library.ui` and of the widget display routes.
pub const CHECK_ACCESS: &str = "media_library.ui_builder:checkAccess";

/// The opener ID of the field widget (`media_library.opener.field_widget`).
pub const FIELD_WIDGET_OPENER: &str = "media_library.opener.field_widget";

/// `private_key->get() . Settings::getHashSalt()`: the key of the state hash.
///
/// # Errors
///
/// A database error.
pub async fn hash_key(
    conn: &Arc<rupal_database::Connection>,
    hash_salt: &str,
) -> Result<String, String> {
    let state = Arc::new(rupal_keyvalue::State::new(Arc::new(
        rupal_keyvalue::DatabaseStorage::new(Arc::clone(conn), "state"),
    )));
    let key = rupal_keyvalue::PrivateKey::new(state)
        .get()
        .await
        .map_err(|e| format!("private key: {e}"))?;
    Ok(format!("{key}{hash_salt}"))
}

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

/// `MediaLibraryUiBuilder::checkAccess()` with
/// `MediaLibraryFieldWidgetOpener::checkAccess()` (the only opener ported).
fn check_access<'a>(args: &'a CustomAccessArgs<'a>) -> AccessFuture<'a> {
    Box::pin(async move {
        let key = hash_key(args.conn, args.hash_salt).await?;
        // fromRequest(): an invalid state is forbidden.
        let Ok(state) = MediaLibraryState::from_query(args.query, &key) else {
            return Ok(CustomAccess::Forbidden);
        };
        // The view and its widget display: installed with the module.
        let can_view_media = CustomAccess::allowed_if((args.has_permission)("view media"));
        if state.opener_id() != FIELD_WIDGET_OPENER {
            return Err(format!(
                "media library opener {} is not ported",
                state.opener_id()
            ));
        }
        let parameters = state.opener_parameters();
        for k in ["entity_type_id", "bundle", "field_name"] {
            if text(parameters.get(k)).is_empty() || text(parameters.get(k)) == "0" {
                return Ok(CustomAccess::Forbidden);
            }
        }
        let entity_type = text(parameters.get("entity_type_id"));
        let entity_id = text(parameters.get("entity_id"));
        let entity_access = if entity_id.is_empty() || entity_id == "0" {
            (args.entity_access)(
                entity_type.clone(),
                "create".into(),
                text(parameters.get("bundle")),
            )
            .await?
        } else {
            (args.entity_access)(entity_type.clone(), "update".into(), entity_id).await?
        };
        let Some(entity_access) = entity_access else {
            return Err(format!(
                "media library opener access for entity type {entity_type}"
            ));
        };
        if entity_access != CustomAccess::Allowed {
            return Ok(entity_access.and_if(can_view_media));
        }
        // fieldAccess('edit'): no field access hooks of the ported modules
        // deny media reference fields (allowed).
        Ok(entity_access.and_if(can_view_media))
    })
}

inventory::submit! {
    CustomAccessCheck {
        callable: CHECK_ACCESS,
        module: "media_library",
        check: check_access,
    }
}

// ---------------------------------------------------------------------------
// The UI: buildUi(), the type menu, the add form, the view.
// ---------------------------------------------------------------------------

/// The `#process` callback of the upload element of [`UploadForm`].
pub const PROCESS_UPLOAD: &str =
    "Drupal\\media_library\\Form\\FileUploadForm::processUploadElement";

/// The upload element of the media library's upload form without a file
/// (`FileUploadForm::buildInputElement()`): the file input, the Upload
/// button (hidden when JS uploads on change) and the hidden `fids` input.
/// Rupal's own markup (the `r-` classes of the Rupal
/// themes) with the IDs and input names of the form.
const UPLOAD_EMPTY: &str = concat!(
    "<div id=\"{id_wrapper}\"><div class=\"r-form-item r-form-item--managed-file\">\n",
    "<label for=\"{id_upload}\" id=\"{id_element}--label\" class=\"r-label\">{title}</label>\n",
    "<div id=\"{id_element}\" class=\"r-managed-file\">\n",
    "<input aria-describedby=\"{id_element}--description\"{multiple_attr} type=\"file\" id=\"{id_upload}\" name=\"files[upload]{name_suffix}\" class=\"r-file-input\"/>\n",
    "<input class=\"button r-button--small r-js-hide\" formnovalidate=\"formnovalidate\" type=\"submit\" id=\"{id_upload_button}\" name=\"upload_upload_button\" value=\"Upload\"/>\n",
    "<input type=\"hidden\" name=\"upload[fids]\"/>\n",
    "</div>\n",
    "<div id=\"{id_element}--description\" class=\"r-description\">{help}</div>\n",
    "</div></div>",
);

fn s(v: &str) -> Value {
    Value::str(v)
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    crate::arr(pairs)
}

fn list(items: &[&str]) -> Value {
    crate::list(items)
}

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

/// The `media.type.<id>` facts the UI needs.
#[derive(Debug, Clone)]
struct MediaType {
    label: String,
    source: String,
    source_field: String,
}

fn media_type(ctx: &PageContext, id: &str) -> Option<MediaType> {
    let name = format!("media.type.{id}");
    Some(MediaType {
        label: ctx.config.string(&name, &["label"])?,
        source: ctx.config.string(&name, &["source"]).unwrap_or_default(),
        source_field: ctx
            .config
            .string(&name, &["source_configuration", "source_field"])
            .unwrap_or_default(),
    })
}

/// `MediaLibraryUiBuilder::buildMediaTypeMenu()`.
fn build_menu(
    ctx: &PageContext,
    state: &MediaLibraryState,
    key: &str,
) -> Result<PhpArray, PageError> {
    let allowed = state.allowed_type_ids();
    if allowed.len() <= 1 {
        return Ok(PhpArray::new());
    }
    let selected = state.selected_type_id();
    let mut links = PhpArray::new();
    for (_, id) in allowed.iter() {
        let id = text(Some(id));
        let Some(t) = media_type(ctx, &id) else {
            continue;
        };
        let mut link_state = MediaLibraryState::create(
            &state.opener_id(),
            allowed.clone(),
            &id,
            Value::Int(state.available_slots()),
            state.opener_parameters(),
            key,
        )
        .map_err(setup)?;
        link_state.set("media_library_content", Value::Int(1));
        let title = if id == selected {
            rupal_form::php::t(
                "<span class=\"visually-hidden\">Show </span>@title<span class=\"visually-hidden\"> media</span><span class=\"active-tab visually-hidden\"> (selected)</span>",
                &[("@title", s(&t.label))],
            )
        } else {
            rupal_form::php::t(
                "<span class=\"visually-hidden\">Show </span>@title<span class=\"visually-hidden\"> media</span>",
                &[("@title", s(&t.label))],
            )
        };
        let url = rupal_routing::Url::from_route(
            "media_library.ui",
            PhpArray::new(),
            arr(&[("query", Value::Array(link_state.params.clone()))]),
        );
        let mut attributes = arr(&[("role", s("button")), ("data-title", s(&t.label))]);
        if id == selected {
            attributes.insert("class", list(&["active"]));
        }
        links.insert(
            format!("media-library-menu-{id}").as_str(),
            Value::Array(arr(&[
                ("title", title),
                ("url", rupal_theme::values::url_value(&url)),
                ("attributes", Value::Array(attributes)),
            ])),
        );
    }
    Ok(arr(&[
        ("#theme", s("links__media_library_menu")),
        ("#links", Value::Array(links)),
        (
            "#attributes",
            Value::Array(arr(&[("class", list(&["js-media-library-menu"]))])),
        ),
    ]))
}

/// `FileUploadForm` without added media (the upload input). The upload itself is not ported.
#[derive(Debug, Clone)]
pub struct UploadForm {
    /// `MediaLibraryState::all()`.
    pub state: PhpArray,
    /// `getAvailableSlots()`.
    pub slots: i64,
    /// `file_upload_help` (HTML).
    pub help: String,
    /// The allowed extensions (space separated).
    pub extensions: String,
    /// The request, for the submissions (Upload, Save); `None` when the
    /// form is only built.
    pub env: Option<crate::add::AddEnv>,
    /// `OEmbedForm` (an `oembed:*` source): the media type label and the
    /// allowed providers of the URL input; `None`: `FileUploadForm`.
    pub oembed: Option<OEmbedInput>,
}

/// The URL input of `OEmbedForm::buildInputElement()`.
#[derive(Debug, Clone)]
pub struct OEmbedInput {
    /// The media type label (`Add @type via URL`).
    pub label: String,
    /// `getProviders()` (`Allowed providers: @providers.`).
    pub providers: Vec<String>,
}

impl UploadForm {
    /// The form class of the type (`media-library-add-form--upload` or
    /// `--oembed`: default_admin's alters).
    fn kind_class(&self) -> &'static str {
        if self.oembed.is_some() {
            "media-library-add-form--oembed"
        } else {
            "media-library-add-form--upload"
        }
    }

    /// `OEmbedForm::buildInputElement()` with default_admin's classes.
    fn oembed_container(&self, input: &OEmbedInput) -> Value {
        let mut query = self.state.clone();
        query.insert("ajax_form", Value::Bool(true));
        let url = arr(&[
            ("#type", s("url")),
            (
                "#title",
                rupal_form::php::t("Add @type via URL", &[("@type", s(&input.label))]),
            ),
            (
                "#description",
                rupal_form::php::t(
                    "Allowed providers: @providers.",
                    &[("@providers", s(&input.providers.join(", ")))],
                ),
            ),
            ("#required", Value::Bool(true)),
            (
                "#attributes",
                Value::Array(arr(&[
                    ("placeholder", s("https://")),
                    ("class", list(&["media-library-add-form-oembed-url"])),
                ])),
            ),
        ]);
        let submit = arr(&[
            ("#type", s("submit")),
            ("#value", rupal_form::php::t("Add", &[])),
            ("#button_type", s("primary")),
            ("#validate", list(&["::validateUrl"])),
            ("#submit", list(&["::addButtonSubmit"])),
            (
                "#ajax",
                Value::Array(arr(&[
                    ("callback", s("::updateFormCallback")),
                    ("wrapper", s("media-library-wrapper")),
                    (
                        "url",
                        Value::Array(arr(&[(rupal_form::ajax::URL_PATH, s("/media-library"))])),
                    ),
                    (
                        "options",
                        Value::Array(arr(&[("query", Value::Array(query))])),
                    ),
                ])),
            ),
            (
                "#attributes",
                Value::Array(arr(&[(
                    "class",
                    list(&["media-library-add-form-oembed-submit"]),
                )])),
            ),
        ]);
        Value::Array(arr(&[
            ("#type", s("container")),
            (
                "#attributes",
                Value::Array(arr(&[(
                    "class",
                    list(&["media-library-add-form__input-wrapper"]),
                )])),
            ),
            ("url", Value::Array(url)),
            ("submit", Value::Array(submit)),
        ]))
    }
}

#[async_trait::async_trait]
impl FormInterface for UploadForm {
    fn form_id(&self) -> String {
        if self.oembed.is_some() {
            "media_library_add_form_oembed".into()
        } else {
            "media_library_add_form_upload".into()
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("media_library_add_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        form.insert("#prefix", s("<div id=\"media-library-add-form-wrapper\">"));
        form.insert("#suffix", s("</div>"));
        form.insert(
            "#action",
            s(&format!(
                "/media-library?{}",
                rupal_component::url_helper::build_query(&self.state)
            )),
        );
        form.insert(
            "status_messages",
            Value::Array(arr(&[("#type", s("status_messages"))])),
        );
        let added = crate::add::added_media(state);
        if let (false, Some(env)) = (added.is_empty(), &self.env) {
            form.insert(
                "#attributes",
                Value::Array(arr(&[
                    (
                        "class",
                        list(&[
                            "js-media-library-add-form",
                            "media-library-add-form",
                            "media-library-add-form--with-input",
                            self.kind_class(),
                        ]),
                    ),
                    ("data-input", s("true")),
                ])),
            );
            crate::add::build_added(&mut form, &env.source, &added);
            form.insert(
                "current_selection",
                Value::Array(arr(&[
                    ("#type", s("hidden")),
                    ("#default_value", s("")),
                    (
                        "#attributes",
                        Value::Array(arr(&[(
                            "class",
                            list(&["js-media-library-add-form-current-selection"]),
                        )])),
                    ),
                ])),
            );
            return Ok(form);
        }
        // AddFormBase::buildForm() and default_admin's alters of
        // `media_library_add_form` and `media_library_add_form_upload`.
        form.insert(
            "#attributes",
            Value::Array(arr(&[(
                "class",
                list(&[
                    "js-media-library-add-form",
                    "media-library-add-form",
                    "media-library-add-form--without-input",
                    self.kind_class(),
                ]),
            )])),
        );
        if let Some(input) = &self.oembed {
            if self.slots != 0 {
                form.insert("container", self.oembed_container(input));
            }
        } else if self.slots != 0 {
            let title = rupal_string_translation::format_plural(
                self.slots as f64,
                "Add file",
                "Add files",
                "",
                None,
            );
            let mut query = self.state.clone();
            query.insert("ajax_form", Value::Bool(true));
            let upload = arr(&[
                ("#process", list(&[PROCESS_UPLOAD])),
                ("#rupal_title", s(&title)),
                ("#rupal_help", s(&self.help)),
                ("#rupal_multiple", Value::Bool(self.slots != 1)),
                ("#rupal_extensions", s(&self.extensions)),
                ("#rupal_ajax_query", Value::Array(query)),
            ]);
            form.insert(
                "container",
                Value::Array(arr(&[
                    ("#type", s("container")),
                    (
                        "#attributes",
                        Value::Array(arr(&[(
                            "class",
                            list(&["media-library-add-form__input-wrapper"]),
                        )])),
                    ),
                    ("upload", Value::Array(upload)),
                ])),
            );
        }
        form.insert(
            "current_selection",
            Value::Array(arr(&[
                ("#type", s("hidden")),
                ("#default_value", s("")),
                (
                    "#attributes",
                    Value::Array(arr(&[(
                        "class",
                        list(&["js-media-library-add-form-current-selection"]),
                    )])),
                ),
            ])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match &self.env {
            Some(env) if !crate::add::added_media(state).is_empty() => {
                crate::add::save_added(env, state).await.map(|_| ())
            }
            _ => Err(rupal_form::FormError::NotImplemented(
                "media library add form submit without added media".into(),
            )),
        }
    }

    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match (method, &self.env) {
            ("uploadButtonSubmit", Some(env)) => crate::add::upload_button_submit(env, state).await,
            ("addButtonSubmit", Some(env)) => crate::add::oembed_add_submit(env, state).await,
            // OEmbedForm::validateUrl(): the resource is fetched by
            // addButtonSubmit(); a URL without a resource answers 501 there.
            ("validateUrl", _) => Ok(()),
            ("validateForm", _) => self.validate_form(form, state, ctx).await,
            ("submitForm", _) => self.submit_form(form, state, ctx).await,
            (other, _) => Err(rupal_form::FormError::NotImplemented(format!(
                "media library add form handler ::{other}"
            ))),
        }
    }
}

/// Registers [`PROCESS_UPLOAD`]: `ManagedFile::processManagedFile()` and
/// `processUploadElement()` as the markup of a `managed_file`
/// without files (`UPLOAD_EMPTY`), with the Upload button's
/// `#ajax` settings.
pub fn register_upload_process(callbacks: &mut rupal_form::FormCallbacks) {
    callbacks.process(PROCESS_UPLOAD, |el, _state, build| {
        let str_of = |k: &str| rupal_form::php::str_of(&el, k);
        // The builder gave the element its `#id` (`edit-upload`).
        let element = match el.get("#id") {
            Some(Value::String(id)) => String::from_utf8_lossy(id).into_owned(),
            _ => build.ids.get_unique_id("edit-upload"),
        };
        let wrapper = build.ids.get_unique_id("ajax-wrapper");
        let upload = build.ids.get_unique_id("edit-upload-upload");
        let button_id = build.ids.get_unique_id("edit-upload-upload-button");
        let multiple = rupal_form::php::truthy(&el, "#rupal_multiple");
        let vars = [
            ("id_wrapper", rupal_component::html::escape(&wrapper)),
            ("id_element", rupal_component::html::escape(&element)),
            ("id_upload", rupal_component::html::escape(&upload)),
            ("sel_upload", rupal_component::html::get_id(&upload)),
            (
                "id_upload_button",
                rupal_component::html::escape(&button_id),
            ),
            (
                "title",
                rupal_component::html::escape(&str_of("#rupal_title")),
            ),
            (
                "multiple_class",
                if multiple { "is-multiple" } else { "is-single" }.to_owned(),
            ),
            (
                "multiple_attr",
                if multiple {
                    " multiple=\"multiple\""
                } else {
                    ""
                }
                .to_owned(),
            ),
            ("name_suffix", if multiple { "[]" } else { "" }.to_owned()),
            ("help", str_of("#rupal_help")),
        ];
        let markup = fill(UPLOAD_EMPTY, &vars);
        // The Upload button's #ajax (AddFormBase::processUploadElement():
        // `::updateFormCallback`, the media library wrapper, the UI URL).
        let query = match el.get("#rupal_ajax_query") {
            Some(Value::Array(q)) => q.clone(),
            _ => PhpArray::new(),
        };
        let mut button = arr(&[
            ("#type", s("submit")),
            ("#name", s("upload_upload_button")),
            ("#value", rupal_form::php::t("Upload", &[])),
            ("#is_button", Value::Bool(true)),
            ("#id", s(&button_id)),
            (
                "#ajax",
                Value::Array(arr(&[
                    ("callback", s("::updateFormCallback")),
                    ("wrapper", s("media-library-wrapper")),
                    (
                        "url",
                        Value::Array(arr(&[(rupal_form::ajax::URL_PATH, s("/media-library"))])),
                    ),
                    (
                        "options",
                        Value::Array(arr(&[("query", Value::Array(query))])),
                    ),
                ])),
            ),
        ]);
        rupal_form::ajax::pre_render_ajax_form(&mut button, &build.request);
        let mut attached = match button.get("#attached") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let extensions = str_of("#rupal_extensions");
        let exts: Vec<&str> = extensions
            .split(' ')
            .filter(|e| !e.is_empty())
            .collect::<Vec<_>>();
        let elements = arr(&[(format!("#{upload}").as_str(), s(&exts.join(",")))]);
        let extra = arr(&[
            ("library", list(&["file/drupal.file"])),
            (
                "drupalSettings",
                Value::Array(arr(&[(
                    "file",
                    Value::Array(arr(&[("elements", Value::Array(elements))])),
                )])),
            ),
        ]);
        attached = rupal_render::metadata::merge_attachments(&attached, &extra);
        // The Upload button itself is not printed (the markup has it); it
        // is the triggering element of the upload (processUploadElement():
        // `::uploadButtonSubmit`, the limited validation errors).
        let mut limit = PhpArray::new();
        limit.push(list(&["upload"]));
        limit.push(list(&["current_selection"]));
        let mut hidden = button.clone();
        hidden.remove("#attached");
        hidden.insert("#submit", list(&["::uploadButtonSubmit"]));
        hidden.insert("#limit_validation_errors", Value::Array(limit));
        hidden.insert("#printed", Value::Bool(true));
        Ok(arr(&[
            ("#markup", rupal_render::markup::markup_value(&markup)),
            ("#attached", Value::Array(attached)),
            ("upload_button", Value::Array(hidden)),
        ]))
    });
}

/// `fill()` of the `{name}` placeholders (see modules/file `widget::fill`).
pub(crate) fn fill(template: &str, vars: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let value = after.find('}').and_then(|close| {
            let name = &after[..close];
            vars.iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| (v, close))
        });
        match value {
            Some((v, close)) => {
                out.push_str(v);
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `template_preprocess_file_upload_help()` of the upload element.
fn upload_help(
    ctx: &PageContext,
    req: &ControllerRequest,
    t: &MediaType,
    bundle: &str,
    slots: i64,
) -> Result<(String, String), PageError> {
    let field = format!("field.field.media.{bundle}.{}", t.source_field);
    let settings = |k: &str| {
        ctx.config
            .string(&field, &["settings", k])
            .unwrap_or_default()
    };
    for k in ["max_resolution", "min_resolution"] {
        if !settings(k).is_empty() {
            return Err(PageError::NotImplemented(format!(
                "media library upload help with {k}"
            )));
        }
    }
    let mut parts: Vec<String> = Vec::new();
    if slots == -1 {
        parts.push(rupal_form::php::to_str(&rupal_form::php::t(
            "Unlimited number of files can be uploaded to this field.",
            &[],
        )));
    } else {
        parts.push(
            rupal_string_translation::format_plural(
                slots as f64,
                "@count file only.",
                "Maximum @count files.",
                "",
                None,
            )
            .replace("@count", &slots.to_string()),
        );
    }
    let max = settings("max_filesize");
    if !max.is_empty() {
        return Err(PageError::NotImplemented(
            "media library upload help with max_filesize".into(),
        ));
    }
    let limit = rupal_file::upload::format_size(
        req.services.settings.upload_limits.upload_max_size() as f64,
    );
    parts.push(rupal_form::php::to_str(&rupal_form::php::t(
        "@size limit.",
        &[("@size", s(&limit))],
    )));
    let extensions = settings("file_extensions");
    parts.push(rupal_form::php::to_str(&rupal_form::php::t(
        "Allowed types: @extensions.",
        &[("@extensions", s(&extensions))],
    )));
    Ok((parts.join("<br />"), extensions))
}

/// The `FileUploadForm` object of the selected type (`None`: no create
/// access or no media type).
///
/// # Errors
///
/// `NotImplemented` for sources without a ported add form.
pub fn upload_form(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    state: &MediaLibraryState,
    env: Option<crate::add::AddEnv>,
) -> Result<UploadForm, PageError> {
    let selected = state.selected_type_id();
    let t = media_type(ctx, &selected)
        .ok_or_else(|| PageError::NotImplemented(format!("media type {selected}")))?;
    // MediaLibraryHooks::mediaSourceInfoAlter(): FileUploadForm for the
    // file sources, OEmbedForm for oEmbed.
    let slots = state.available_slots();
    if t.source.starts_with("oembed:") {
        let providers = match ctx.config.value(
            &format!("media.type.{selected}"),
            &["source_configuration", "providers"],
        ) {
            Some(Value::Array(a)) => a.iter().map(|(_, v)| rupal_form::php::to_str(v)).collect(),
            _ => Vec::new(),
        };
        return Ok(UploadForm {
            state: state.params.clone(),
            slots,
            help: String::new(),
            extensions: String::new(),
            env,
            oembed: Some(OEmbedInput {
                label: t.label.clone(),
                providers,
            }),
        });
    }
    if !matches!(
        t.source.as_str(),
        "image" | "file" | "audio_file" | "video_file"
    ) {
        return Err(PageError::NotImplemented(format!(
            "media library add form of source {}",
            t.source
        )));
    }
    let (help, extensions) = upload_help(ctx, req, &t, &selected, slots)?;
    Ok(UploadForm {
        state: state.params.clone(),
        slots,
        help,
        extensions,
        env,
        oembed: None,
    })
}

/// `MediaLibraryUiBuilder::buildMediaTypeAddForm()`; `fresh`: the
/// `_media_library_form_rebuild` state (`setUserInput([])`: the request's
/// input is not the add form's).
async fn build_add_form(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    state: &MediaLibraryState,
    fresh: bool,
) -> Result<PhpArray, PageError> {
    let selected = state.selected_type_id();
    // MediaAccessControlHandler::checkCreateAccess().
    if !(ctx.account.has_permission("administer media")
        || ctx
            .account
            .has_permission(&format!("create {selected} media")))
    {
        return Ok(PhpArray::new());
    }
    if media_type(ctx, &selected).is_none() {
        return Ok(PhpArray::new());
    }
    let form = upload_form(ctx, req, state, None)?;
    let mut fctx = rupal_page::form::form_context(ctx, req);
    let mut callbacks = (*fctx.callbacks).clone();
    register_upload_process(&mut callbacks);
    fctx.callbacks = Arc::new(callbacks);
    let mut builder = rupal_form::FormBuilder::new(fctx);
    let mut form_state = FormState::new();
    if fresh {
        form_state.input = Some(PhpArray::new());
    }
    match builder
        .build_form(&form, &mut form_state)
        .await
        .map_err(|e| match e {
            rupal_form::FormError::NotImplemented(m) => PageError::NotImplemented(m),
            other => setup(other),
        })? {
        rupal_form::BuildResult::Form(mut f) => {
            // ManagedFile::processManagedFile(): the multipart enctype.
            if let (None, Some(Value::Array(attrs))) = (&form.oembed, f.get_mut("#attributes")) {
                attrs.insert("enctype", s("multipart/form-data"));
            }
            Ok(f)
        }
        rupal_form::BuildResult::Response(_) => Err(PageError::NotImplemented(
            "media library add form submit".into(),
        )),
    }
}

/// `MediaLibraryUiBuilder::buildMediaLibraryView()`: the widget display
/// with the state in the view's request query.
async fn build_view(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    state: &MediaLibraryState,
) -> Result<PhpArray, PageError> {
    let display = state
        .get("views_display_id")
        .map(rupal_form::php::to_str)
        .unwrap_or_else(|| "widget".into());
    let mut view_req = (**req).clone();
    for (k, v) in state.params.iter() {
        view_req.query.insert(k.clone(), v.clone());
    }
    rupal_views::controller::view_renderable(
        ctx,
        &Arc::new(view_req),
        "media_library",
        &display,
        vec![state.selected_type_id()],
    )
    .await
}

/// `MediaLibraryUiBuilder::buildLibraryContent()`.
async fn build_content(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    state: &MediaLibraryState,
    fresh: bool,
) -> Result<PhpArray, PageError> {
    let form = build_add_form(ctx, req, state, fresh).await?;
    let view = build_view(ctx, req, state).await?;
    Ok(arr(&[
        ("#type", s("container")),
        (
            "#theme_wrappers",
            list(&["container__media_library_content"]),
        ),
        (
            "#attributes",
            Value::Array(arr(&[("id", s("media-library-content"))])),
        ),
        ("form", Value::Array(form)),
        ("view", Value::Array(view)),
    ]))
}

/// `MediaLibraryUiBuilder::buildUi()`.
///
/// # Errors
///
/// Unported parts (oEmbed add forms, upload settings), view errors.
pub async fn build_ui(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    state: &MediaLibraryState,
    key: &str,
) -> Result<PhpArray, PageError> {
    build_ui_with(ctx, req, state, key, false).await
}

/// `buildUi()` of `AddFormBase::buildMediaLibraryUi()`: the state has
/// `_media_library_form_rebuild`, so the add form is built without the
/// request's input.
///
/// # Errors
///
/// As [`build_ui`].
pub async fn build_ui_fresh(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    state: &MediaLibraryState,
    key: &str,
) -> Result<PhpArray, PageError> {
    build_ui_with(ctx, req, state, key, true).await
}

async fn build_ui_with(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    state: &MediaLibraryState,
    key: &str,
    fresh: bool,
) -> Result<PhpArray, PageError> {
    if state
        .get("media_library_content")
        .map(rupal_form::php::to_str)
        .as_deref()
        == Some("1")
    {
        return build_content(ctx, req, state, fresh).await;
    }
    let menu = build_menu(ctx, state, key)?;
    let content = build_content(ctx, req, state, fresh).await?;
    Ok(arr(&[
        ("#theme", s("media_library_wrapper")),
        (
            "#attributes",
            Value::Array(arr(&[("id", s("media-library-wrapper"))])),
        ),
        ("menu", Value::Array(menu)),
        ("content", Value::Array(content)),
        (
            "#attached",
            Value::Array(arr(&[
                ("library", list(&["media_library/ui"])),
                (
                    "drupalSettings",
                    Value::Array(arr(&[(
                        "media_library",
                        Value::Array(arr(&[(
                            "selection_remaining",
                            Value::Int(state.available_slots()),
                        )])),
                    )])),
                ),
            ])),
        ),
    ]))
}

/// `MediaLibraryUiBuilder::dialogOptions()`.
#[must_use]
pub fn dialog_options() -> PhpArray {
    arr(&[
        (
            "classes",
            Value::Array(arr(&[("ui-dialog", s("media-library-widget-modal"))])),
        ),
        ("title", rupal_form::php::t("Add or select media", &[])),
        ("height", s("75%")),
        ("width", s("75%")),
    ])
}

/// The `media_library.ui` route (`media_library.ui_builder:buildUi`).
#[plugin(Controller, id = "media_library.ui_builder.buildUi", definition = ControllerDefinition {
    callable: Cow::Borrowed("media_library.ui_builder:buildUi"),
})]
#[derive(Debug)]
pub struct UiController;

impl CreatePlugin<Controller> for UiController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for UiController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the media library UI needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let key = hash_key(&request.services.conn, &request.services.settings.hash_salt)
                .await
                .map_err(setup)?;
            let state = MediaLibraryState::from_query(&request.query, &key)
                .map_err(|e| PageError::NotImplemented(format!("media library state: {e}")))?;
            // A POST without a form ID is a type tab: media_library.ui.js
            // loads the tab with `Drupal.ajax({url}).execute()`, and the
            // `drupal_ajax` main content renderer inserts `buildUi()` (the
            // content only, `media_library_content=1`).
            let form_id = request
                .post
                .get("form_id")
                .map(rupal_form::php::to_str)
                .unwrap_or_default();
            if request.method == "POST" && !form_id.is_empty() {
                if form_id == "media_library_add_form_upload"
                    || form_id == "media_library_add_form_oembed"
                {
                    return crate::add::respond(ctx, request, &state, &key).await;
                }
                return crate::select::respond(ctx, request, &state).await;
            }
            let ui = build_ui(ctx, request, &state, &key).await?;
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: rupal_render::Element::from_php(&ui)?,
                title: None,
                parameters: Vec::new(),
            })))
        })
    }
}
