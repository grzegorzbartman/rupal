//! The add form of the library for file sources after an upload: `FileUploadForm::uploadButtonSubmit()` (the
//! upload saved as a temporary file and moved to the source field's upload
//! location), `AddFormBase::buildForm()` with the added media item
//! (`buildEntityFormElement()`: the preview, the name, the source field's
//! `image_image` widget of the `media_library` form display with its alt
//! field when the display has it, the language wrapper, the remove button),
//! `submitForm()` (the media item saved), and the AJAX answers
//! `updateFormCallback()` and `updateLibrary()`. Sources: `image` (core's
//! image type: the display has the `image_image` widget), `file` (core's
//! document type: an empty display) and `oembed:video` (`OEmbedForm`:
//! `addButtonSubmit()` fetches the resource of the URL; the preview is the
//! downloaded local thumbnail; core's remote video type: an empty
//! display).
//!
//! The form is multistep like PHP's: the rebuilt form and its state (the
//! added media items in the storage key `media`) go into the form cache
//! (`key_value_expire` `form`/`form_state`, Rust format), and "Save" is processed on the cached form.
//!
//! Not ported (`NotImplemented`): more than one upload, sources other than
//! `image`, `file` and `oembed:*`, a URL without an oEmbed resource
//! (`validateUrl()`'s error), a `media_library` form display with other components
//! than the image source field, the remove button, validation errors (the form returned
//! with its messages), the "advanced UI" (`Save and select`/`Save and
//! insert`).

use std::sync::Arc;

use rupal_database::Value as DbValue;
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormState};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::ajax::{AjaxCommand, AjaxResponse, InsertMethod};

use crate::state::MediaLibraryState;

/// The `#process` callback of the added media list (`media`).
pub const PROCESS_ADDED: &str = "Drupal\\media_library\\Form\\AddFormBase::buildEntityFormElement";

/// The added media item of the upload form (`buildEntityFormElement()`):
/// preview, name, the source field's widget (its hidden `fids` input; the
/// alt element at `{alt}`), the langcode wrapper and the Remove button.
/// Rupal's own markup (the `r-` classes of the Rupal
/// themes) with the IDs and input names of the form.
const ADDED_IMAGE: &str = concat!(
    "<p class=\"r-media-library-add__description\">{description}</p>",
    "<ul class=\"r-media-library-add__added\" aria-label=\"Added media items\" tabindex=\"-1\">",
    "<li aria-label=\"{name}\" tabindex=\"-1\" data-media-library-added-delta=\"0\" class=\"r-media-library-add__item\">",
    "<div class=\"r-media-library-add__preview\" id=\"{id_preview}\"><img src=\"{thumbnail}\" alt=\"\" class=\"image-style-media-library\" /></div>\n",
    "<div class=\"r-media-library-add__fields\" id=\"{id_fields}\">",
    "<div id=\"{id_name}\" class=\"r-form-item r-form-item--item\"><span class=\"r-label\">Name</span> {name}</div>\n",
    "<div class=\"r-media-library-add__source-field\" id=\"{id_source_wrapper}\"><div id=\"{id_ajax_wrapper}\">",
    "<div class=\"r-managed-file r-managed-file--has-value\">",
    "{alt}",
    "<input type=\"hidden\" name=\"media[0][fields][{field_name}][0][fids]\" value=\"{fid}\"/>",
    "</div></div></div>\n",
    "<div class=\"r-media-library-add__langcode\" id=\"{id_langcode}\"></div>\n",
    "</div>\n",
    "<input aria-label=\"Remove {name}\" class=\"button r-button--small\" formnovalidate=\"formnovalidate\" type=\"submit\" id=\"{id_remove}\" name=\"media-0-remove-button\" value=\"Remove\"/>",
    "</li></ul>",
);

fn s(v: &str) -> Value {
    Value::str(v)
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    crate::arr(pairs)
}

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::NotImplemented(e.to_string())
}

/// A media item created from an upload (or an oEmbed URL) and not saved yet
/// (an entry of `$form_state->get('media')`): its source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddedMedia {
    /// The file ID (0 for an oEmbed URL).
    pub fid: i64,
    /// `$media->getName()`: the source's `default_name` (the file name, or
    /// the oEmbed resource's title).
    pub filename: String,
    /// The file URI after the move to the upload location, or the oEmbed
    /// URL.
    pub uri: String,
    /// The thumbnail URI of the unsaved media item (the image, or the MIME
    /// icon of a `file` source).
    pub thumbnail: String,
}

impl AddedMedia {
    fn to_value(&self) -> Value {
        Value::Array(arr(&[
            ("fid", Value::Int(self.fid)),
            ("filename", s(&self.filename)),
            ("uri", s(&self.uri)),
            ("thumbnail", s(&self.thumbnail)),
        ]))
    }

    fn from_value(v: &Value) -> Option<Self> {
        let a = v.as_array()?;
        Some(Self {
            fid: php::str_of(a, "fid").parse().ok()?,
            filename: php::str_of(a, "filename"),
            uri: php::str_of(a, "uri"),
            thumbnail: php::str_of(a, "thumbnail"),
        })
    }
}

/// `getAddedMediaItems()`.
#[must_use]
pub fn added_media(state: &FormState) -> Vec<AddedMedia> {
    match state.get("media") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|(_, v)| AddedMedia::from_value(v))
            .collect(),
        _ => Vec::new(),
    }
}

/// The source field facts of the add form's media type (an `image` or
/// `file` source with its `media_library` form display).
#[derive(Debug, Clone)]
pub struct AddSource {
    /// The media type ID.
    pub bundle: String,
    /// The source plugin (`image`, `file`).
    pub plugin: String,
    /// The display has the source field's `image_image` widget (core's
    /// image type); `false`: an empty display (core's document type).
    pub widget: bool,
    /// The source field name.
    pub field: String,
    /// `file_extensions`.
    pub extensions: String,
    /// `file_directory` (with date tokens).
    pub directory: String,
    /// The storage's `uri_scheme`.
    pub scheme: String,
    /// `alt_field_required`.
    pub alt_required: bool,
}

/// What the form needs from the request to upload and save.
#[derive(Debug, Clone)]
pub struct AddEnv {
    /// The page context.
    pub ctx: PageContext,
    /// The request.
    pub req: Arc<ControllerRequest>,
    /// The source field.
    pub source: AddSource,
}

/// The source facts of an `image` media type whose `media_library` form
/// display has the source field's `image_image` widget only, or of a `file`
/// media type whose display is empty; `None` for other sources (the add
/// form submissions answer 501 for them).
#[must_use]
pub fn add_source(ctx: &PageContext, bundle: &str) -> Option<AddSource> {
    let ty = format!("media.type.{bundle}");
    let plugin = ctx.config.string(&ty, &["source"])?;
    if !matches!(plugin.as_str(), "image" | "file") && !plugin.starts_with("oembed:") {
        return None;
    }
    let field = ctx
        .config
        .string(&ty, &["source_configuration", "source_field"])?;
    let display = format!("core.entity_form_display.media.{bundle}.media_library");
    let content = match ctx.config.value(&display, &["content"])? {
        Value::Array(a) => a.clone(),
        _ => PhpArray::new(),
    };
    let keys: Vec<String> = content.iter().map(|(k, _)| php::key_str(k)).collect();
    let widget = !keys.is_empty();
    if widget
        && (plugin != "image"
            || keys != [field.clone()]
            || ctx
                .config
                .string(&display, &["content", field.as_str(), "type"])
                .as_deref()
                != Some("image_image"))
    {
        return None;
    }
    let fc = format!("field.field.media.{bundle}.{field}");
    let fs = format!("field.storage.media.{field}");
    let setting = |k: &str| ctx.config.string(&fc, &["settings", k]).unwrap_or_default();
    for k in ["max_resolution", "min_resolution", "max_filesize"] {
        if !setting(k).is_empty() {
            return None;
        }
    }
    let flag = |k: &str| {
        ctx.config
            .value(&fc, &["settings", k])
            .is_some_and(|v| !rupal_render::markup::php_empty(v))
    };
    Some(AddSource {
        bundle: bundle.to_owned(),
        plugin,
        widget,
        extensions: setting("file_extensions"),
        directory: setting("file_directory"),
        scheme: ctx
            .config
            .string(&fs, &["settings", "uri_scheme"])
            .unwrap_or_else(|| "public".into()),
        alt_required: flag("alt_field_required"),
        field,
    })
}

fn sanitize_config(ctx: &PageContext) -> rupal_file::upload::SanitizeConfig {
    let file_settings = |path: &[&str]| ctx.config.value("file.settings", path).cloned();
    let flag = |path: &[&str]| {
        file_settings(path)
            .as_ref()
            .is_some_and(|v| !rupal_render::markup::php_empty(v))
    };
    rupal_file::upload::SanitizeConfig {
        filename_sanitization: rupal_file::upload::FilenameSanitization {
            transliterate: flag(&["filename_sanitization", "transliterate"]),
            replace_whitespace: flag(&["filename_sanitization", "replace_whitespace"]),
            replace_non_alphanumeric: flag(&["filename_sanitization", "replace_non_alphanumeric"]),
            deduplicate_separators: flag(&["filename_sanitization", "deduplicate_separators"]),
            lowercase: flag(&["filename_sanitization", "lowercase"]),
            replacement_character: file_settings(&[
                "filename_sanitization",
                "replacement_character",
            ])
            .map(|v| php::to_str(&v))
            .unwrap_or_else(|| "-".into()),
        },
        allow_insecure_uploads: ctx
            .config
            .value("system.file", &["allow_insecure_uploads"])
            .is_some_and(|v| !rupal_render::markup::php_empty(v)),
    }
}

fn file_system(env: &AddEnv) -> rupal_file::file_system::FileSystem {
    let settings = &env.req.services.settings;
    let wrappers = Arc::new(
        rupal_file::stream_wrapper::StreamWrapperManager::from_settings(
            settings,
            env.ctx.site_root.clone(),
        ),
    );
    rupal_file::file_system::FileSystem::new(wrappers, settings)
}

/// `OEmbedForm::addButtonSubmit()` (with `validateUrl()`'s fetch): the
/// resource of the URL, `createMediaFromValue()` (the name from the
/// resource title, the thumbnail downloaded like `getMetadata('thumbnail_uri')`
/// of the preview), the added media item in the storage, and a rebuild.
///
/// # Errors
///
/// `NotImplemented` for a URL without a resource (PHP's validation error)
/// and for added media items.
pub async fn oembed_add_submit(env: &AddEnv, state: &mut FormState) -> rupal_form::Result<()> {
    if php::truthy(&state.storage, "media") {
        return Err(form_err("media library oEmbed Add with added media"));
    }
    let url = php::str_of(&state.values, "url");
    let services = &env.req.services;
    let fetcher = rupal_module_media::media_form::oembed_fetcher(&env.req).map_err(form_err)?;
    let resource =
        match rupal_module_media::media_form::fetch_resource(&env.ctx, services, &fetcher, &url)
            .await
        {
            Ok(r) => r,
            Err(e) => {
                return Err(form_err(format!(
                    "the validation error of a media library oEmbed URL ({e})"
                )));
            }
        };
    let source = rupal_module_media::media_form::MediaSource::of_type(&env.ctx, &env.source.bundle)
        .map_err(form_err)?;
    let name = resource
        .title
        .clone()
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| url.clone());
    let timezone = timezone(&env.ctx);
    let save = rupal_module_media::media_form::OEmbedSave {
        resource: Some(resource),
        fetcher: &fetcher,
        timezone: &timezone,
    };
    let fs = file_system(env);
    let created = services.time.request_time();
    let thumbnail =
        rupal_module_media::media_form::oembed_local_thumbnail(&fs, &source, created, &save)
            .await
            .unwrap_or_else(|| {
                rupal_module_media::media_form::file_thumbnail_uri(
                    &env.ctx,
                    &fs,
                    &source.plugin,
                    None,
                )
            });
    let mut media = PhpArray::new();
    media.push(
        AddedMedia {
            fid: 0,
            filename: name,
            uri: url,
            thumbnail,
        }
        .to_value(),
    );
    state.set("media", Value::Array(media));
    state.rebuild = true;
    Ok(())
}

/// The site's default time zone (`system.date`), the date tokens of the
/// oEmbed thumbnail directory.
fn timezone(ctx: &PageContext) -> String {
    ctx.config
        .string("system.date", &["timezone", "default"])
        .unwrap_or_else(|| "UTC".into())
}

/// `FileUploadForm::uploadButtonSubmit()`: the upload of `files[upload]`
/// saved as a temporary file (`ManagedFile::valueCallback()`, no
/// `#upload_location`: `temporary://`), `createMediaFromValue()` (the file
/// moved to the source field's upload location with
/// `FileRepository::move()`), the added media item in the storage, and a
/// rebuild.
///
/// # Errors
///
/// `NotImplemented` for a refused upload or more than one file; database
/// and file errors.
pub async fn upload_button_submit(env: &AddEnv, state: &mut FormState) -> rupal_form::Result<()> {
    if php::truthy(&state.storage, "media") {
        return Err(form_err("media library upload with added media"));
    }
    let req = &env.req;
    let files = &req.files;
    if files.get(&["files", "upload", "1"]).is_some() {
        return Err(form_err("media library upload of more than one file"));
    }
    let Some(upload) = files
        .get(&["files", "upload", "0"])
        .or_else(|| files.get(&["files", "upload"]))
    else {
        return Err(form_err("media library Upload without a file"));
    };
    let fs = file_system(env);
    let settings = &req.services.settings;
    let uid = i64::try_from(env.ctx.account.uid).unwrap_or(0);
    let upload_ctx = rupal_module_file::UploadContext {
        conn: &req.services.conn,
        fs: &fs,
        time: req.services.time.as_ref(),
        uid,
    };
    let target = rupal_module_file::UploadTarget {
        destination: "temporary://".into(),
        extensions: env.source.extensions.clone(),
        max_filesize: settings.upload_limits.upload_max_size(),
        is_image: env.source.plugin == "image",
        sanitize: sanitize_config(&env.ctx),
    };
    let file = match rupal_module_file::save_upload(&upload_ctx, &target, upload)
        .await
        .map_err(form_err)?
    {
        Ok(f) => f,
        Err(_) => {
            return Err(form_err(
                "the error messages of a refused media library upload",
            ));
        }
    };
    // createMediaFromValue(): FileItem::getUploadLocation() and
    // FileRepository::move() with FileExists::Rename.
    let timezone = env
        .ctx
        .config
        .string("system.date", &["timezone", "default"])
        .unwrap_or_else(|| "UTC".into());
    let directory = rupal_module_file::replace_date_tokens(
        &env.source.directory,
        req.services.time.request_time(),
        &timezone,
    )
    .map_err(form_err)?;
    let mut location = format!("{}://{}", env.source.scheme, directory.trim_matches('/'));
    if !fs.prepare_directory(
        &mut location,
        rupal_file::file_system::PrepareDirectory::CREATE_DIRECTORY,
    ) {
        return Err(form_err(format!(
            "The destination directory '{location}' is not writable"
        )));
    }
    let destination = format!(
        "{}/{}",
        location.trim_end_matches('/'),
        file.uri.rsplit('/').next().unwrap_or(&file.filename)
    );
    let uri = fs
        .move_file(
            &file.uri,
            &destination,
            rupal_file::file_system::FileExists::Rename,
        )
        .map_err(form_err)?;
    let filename = uri.rsplit('/').next().unwrap_or(&uri).to_owned();
    let conn = &req.services.conn;
    conn.query(
        "UPDATE {file_managed} SET [uri] = :uri, [filename] = :filename, [changed] = :changed WHERE [fid] = :fid",
        &rupal_database::args![
            ":uri" => uri.as_str(),
            ":filename" => filename.as_str(),
            ":changed" => req.services.time.request_time(),
            ":fid" => file.fid
        ],
    )
    .await
    .map_err(form_err)?;
    // File::save(): the memory and persistent entity cache items.
    rupal_entity::memory_cache::reset_cache(conn, "file", &[file.fid]).await;
    let moved = rupal_module_file::FileRecord {
        uri: uri.clone(),
        filename: filename.clone(),
        ..file.clone()
    };
    let thumbnail = rupal_module_media::media_form::file_thumbnail_uri(
        &env.ctx,
        &fs,
        &env.source.plugin,
        Some(&moved),
    );
    let mut media = PhpArray::new();
    media.push(
        AddedMedia {
            fid: file.fid,
            filename,
            uri,
            thumbnail,
        }
        .to_value(),
    );
    state.set("media", Value::Array(media));
    state.rebuild = true;
    Ok(())
}

/// The elements of `AddFormBase::buildForm()` with added media: the
/// description, the media list (`#process` [`PROCESS_ADDED`] fills the
/// markup around the alt field), the actions.
pub fn build_added(form: &mut PhpArray, source: &AddSource, added: &[AddedMedia]) {
    let count = added.len() as f64;
    let text = rupal_string_translation::format_plural(
        count,
        "The media item has been created but has not yet been saved. Fill in any required fields and save to add it to the media library.",
        "The media items have been created but have not yet been saved. Fill in any required fields and save to add them to the media library.",
        "",
        None,
    );
    let mut list = PhpArray::new();
    for m in added {
        list.push(m.to_value());
    }
    let field = &source.field;
    let alt = arr(&[
        ("#type", s("textfield")),
        ("#title", t("Alternative text", &[])),
        ("#default_value", s("")),
        (
            "#description",
            t(
                "Short description of the image used by screen readers and displayed when the image is not loaded. This is important for accessibility.",
                &[],
            ),
        ),
        ("#maxlength", Value::Int(512)),
        ("#weight", Value::Int(1)),
        ("#required", Value::Bool(source.alt_required)),
        (
            "#parents",
            php::list(&["media", "0", "fields", field.as_str(), "0", "alt"]),
        ),
    ]);
    let remove = arr(&[
        ("#type", s("submit")),
        ("#name", s("media-0-remove-button")),
        ("#value", t("Remove", &[])),
        ("#submit", php::list(&["::removeButtonSubmit"])),
        ("#limit_validation_errors", Value::Array(PhpArray::new())),
        ("#printed", Value::Bool(true)),
    ]);
    let mut media = arr(&[
        ("#process", php::list(&[PROCESS_ADDED])),
        ("#rupal_added", Value::Array(list)),
        ("#rupal_description", s(&text)),
        ("#rupal_field", s(field)),
        ("#rupal_widget", Value::Bool(source.widget)),
        (
            "before",
            Value::Array(arr(&[("#markup", s("")), ("#weight", Value::Int(0))])),
        ),
    ]);
    if source.widget {
        media.insert("alt", Value::Array(alt));
    }
    media.insert(
        "after",
        Value::Array(arr(&[("#markup", s("")), ("#weight", Value::Int(2))])),
    );
    media.insert("remove_button", Value::Array(remove));
    form.insert("media", Value::Array(media));
    form.insert(
        "actions",
        Value::Array(arr(&[
            ("#type", s("actions")),
            (
                "save_select",
                Value::Array(arr(&[
                    ("#type", s("submit")),
                    ("#button_type", s("primary")),
                    ("#value", t("Save", &[])),
                    (
                        "#ajax",
                        Value::Array(arr(&[
                            ("callback", s("::updateLibrary")),
                            ("wrapper", s("media-library-add-form-wrapper")),
                        ])),
                    ),
                ])),
            ),
        ])),
    );
}

/// Registers [`PROCESS_ADDED`]: the markup of `ADDED_IMAGE` (the item list
/// of `preRenderAddedMedia()`, Rupal's own markup)
/// with the build's random IDs, the thumbnail URL of the `media_library`
/// image style, and the remove button's `#ajax` settings.
pub fn register_added_process(callbacks: &mut rupal_form::FormCallbacks, ctx: &PageContext) {
    let style = rupal_module_image::style(ctx, "media_library");
    let private_key = ctx.config.private_key.clone();
    let hash_salt = ctx.config.hash_salt.clone();
    callbacks.process(PROCESS_ADDED, move |mut el, _state, build| {
        let added: Vec<AddedMedia> = php::arr(&el, "#rupal_added")
            .iter()
            .filter_map(|(_, v)| AddedMedia::from_value(v))
            .collect();
        let Some(media) = added.first() else {
            return Ok(el);
        };
        let field = php::str_of(&el, "#rupal_field");
        let thumbnail = style
            .as_ref()
            .map(|st| st.build_url(&media.thumbnail, &private_key, &hash_salt))
            .unwrap_or_default();
        let mut id = |base: &str| build.ids.get_unique_id(base);
        let id_preview = id("edit-preview");
        let id_fields = id("edit-media-0-fields");
        let id_name = id("edit-name");
        let field_css = field.replace('_', "-");
        let widget = php::truthy(&el, "#rupal_widget");
        let (id_source_wrapper, id_ajax_wrapper) = if widget {
            (
                id(&format!("edit-media-0-fields-{field_css}-wrapper")),
                id("ajax-wrapper"),
            )
        } else {
            (String::new(), String::new())
        };
        let id_langcode = id("edit-media-0-fields-langcode-wrapper");
        let id_remove = id("edit-remove-button");
        let esc = rupal_component::html::escape;
        let vars = [
            ("description", esc(&php::str_of(&el, "#rupal_description"))),
            ("name", esc(&media.filename)),
            ("thumbnail", esc(&thumbnail)),
            ("id_preview", esc(&id_preview)),
            ("id_fields", esc(&id_fields)),
            ("id_name", esc(&id_name)),
            ("id_source_wrapper", esc(&id_source_wrapper)),
            ("id_ajax_wrapper", esc(&id_ajax_wrapper)),
            ("id_langcode", esc(&id_langcode)),
            ("id_remove", esc(&id_remove)),
            ("fid", media.fid.to_string()),
            ("field_css", field_css.clone()),
            ("field_name", field.clone()),
        ];
        let template = if widget {
            ADDED_IMAGE.to_owned()
        } else {
            without_widget(ADDED_IMAGE)
        };
        let (head, tail) = template.split_once("{alt}").unwrap_or((&template, ""));
        // The remove button's #ajax (buildEntityFormElement()): its
        // drupalSettings come with the markup.
        let mut button = arr(&[
            ("#type", s("submit")),
            ("#name", s("media-0-remove-button")),
            ("#value", t("Remove", &[])),
            ("#is_button", Value::Bool(true)),
            ("#id", s(&id_remove)),
            (
                "#ajax",
                Value::Array(arr(&[
                    ("callback", s("::updateFormCallback")),
                    ("wrapper", s("media-library-add-form-wrapper")),
                    (
                        "message",
                        t("Removing @label.", &[("@label", s(&media.filename))]),
                    ),
                ])),
            ),
        ]);
        rupal_form::ajax::pre_render_ajax_form(&mut button, &build.request);
        let mut attached = arr(&[(
            "library",
            php::list(&[rupal_template::library_map::core::DRUPAL_ITEM_LIST]),
        )]);
        attached =
            rupal_render::metadata::merge_attachments(&attached, &php::arr(&button, "#attached"));
        let before = php::arr_mut(&mut el, "before");
        before.insert(
            "#markup",
            rupal_render::markup::markup_value(&crate::ui::fill(head, &vars)),
        );
        before.insert("#attached", Value::Array(attached));
        php::arr_mut(&mut el, "after").insert(
            "#markup",
            rupal_render::markup::markup_value(&crate::ui::fill(tail, &vars)),
        );
        Ok(el)
    });
}

/// The markup template without the source field's widget (an empty
/// `media_library` form display): the name and the language wrapper only.
fn without_widget(template: &str) -> String {
    const START: &str = "<div class=\"r-media-library-add__source-field\"";
    const END: &str = "<div class=\"r-media-library-add__langcode\"";
    match (template.find(START), template.find(END)) {
        (Some(a), Some(b)) if a < b => format!("{}{{alt}}{}", &template[..a], &template[b..]),
        _ => template.to_owned(),
    }
}

/// `AddFormBase::submitForm()` + `FileUploadForm::prepareMediaEntityForSave()`:
/// each added media item saved (`Media::prepareSave()`: the name, the
/// thumbnail), its file made permanent by the usage. Returns the new IDs.
///
/// # Errors
///
/// Database and file errors.
pub async fn save_added(env: &AddEnv, state: &mut FormState) -> rupal_form::Result<Vec<i64>> {
    let added = added_media(state);
    let services = &env.req.services;
    let source = rupal_module_media::media_form::MediaSource::of_type(&env.ctx, &env.source.bundle)
        .map_err(form_err)?;
    let fields = rupal_module_media::media_form::bundle_fields(&env.ctx.config, &env.source.bundle)
        .map_err(form_err)?;
    let t = rupal_entity::entity_type::entity_type("media")
        .ok_or_else(|| form_err("no media entity type"))?;
    let storage = rupal_entity::sql::SqlContentEntityStorage::new(&services.conn, t)
        .await
        .map_err(form_err)?;
    let uid = i64::try_from(env.ctx.account.uid).unwrap_or(0);
    let save_ctx = rupal_entity::save::SaveContext {
        time: services.time.as_ref(),
        current_user: uid,
        default_langcode: "en",
    };
    let fs = file_system(env);
    let mut ids = Vec::new();
    for (delta, m) in added.iter().enumerate() {
        let alt = php::str_of(
            &php::arr(
                &php::arr(
                    &php::arr(
                        &php::arr(&php::arr(&state.values, "media"), &delta.to_string()),
                        "fields",
                    ),
                    &env.source.field,
                ),
                "0",
            ),
            "alt",
        );
        let values = vec![
            ("bundle".to_owned(), s(&env.source.bundle)),
            ("uid".to_owned(), Value::Int(uid)),
        ];
        let mut media = storage.create(&values, &save_ctx).await.map_err(form_err)?;
        let item = if source.is_oembed() {
            vec![("value".to_owned(), DbValue::Str(m.uri.clone()))]
        } else if env.source.plugin == "image" {
            // ImageItem::preSave(): the image size.
            let info = fs
                .realpath(&m.uri)
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|b| rupal_module_file::toolkit::image_info(&b));
            let dim = |n: Option<u32>| n.map_or(DbValue::Null, |n| DbValue::Int(i64::from(n)));
            vec![
                ("target_id".to_owned(), DbValue::Int(m.fid)),
                ("alt".to_owned(), DbValue::Str(alt)),
                ("title".to_owned(), DbValue::Str(String::new())),
                ("width".to_owned(), dim(info.map(|i| i.width))),
                ("height".to_owned(), dim(info.map(|i| i.height))),
            ]
        } else {
            // `$media->set($source_field, $file)`: the target only; the
            // `display` and `description` columns stay NULL like PHP's.
            vec![
                ("target_id".to_owned(), DbValue::Int(m.fid)),
                ("display".to_owned(), DbValue::Null),
                ("description".to_owned(), DbValue::Null),
            ]
        };
        media.set(&env.source.field, vec![item]);
        // createMediaFromValue(): `$media->setName($media->getName())`.
        media.set(
            "name",
            vec![vec![("value".to_owned(), DbValue::Str(m.filename.clone()))]],
        );
        let fetcher = if source.is_oembed() {
            Some(rupal_module_media::media_form::oembed_fetcher(&env.req).map_err(form_err)?)
        } else {
            None
        };
        let timezone = timezone(&env.ctx);
        let mut oembed = None;
        if let Some(fetcher) = &fetcher {
            let resource =
                rupal_module_media::media_form::fetch_resource(&env.ctx, services, fetcher, &m.uri)
                    .await
                    .ok();
            oembed = Some(rupal_module_media::media_form::OEmbedSave {
                resource,
                fetcher,
                timezone: &timezone,
            });
        }
        rupal_module_media::media_form::prepare_save(
            services,
            &env.ctx,
            &source,
            &fields,
            &mut media,
            None,
            oembed.as_ref(),
        )
        .await
        .map_err(form_err)?;
        let id = storage
            .save(&mut media, &save_ctx)
            .await
            .map_err(form_err)?;
        rupal_entity_form::invalidate_tags(
            services,
            &[
                "media_list".to_owned(),
                format!("media_list:{}", env.source.bundle),
            ],
        )
        .await;
        ids.push(id);
    }
    let mut list = PhpArray::new();
    for id in &ids {
        list.push(Value::Int(*id));
    }
    state.set("media_ids", Value::Array(list));
    Ok(ids)
}

/// The form cache of the add form (`key_value_expire` `form` and
/// `form_state`, `form_cache_expiration` 21600).
#[must_use]
pub fn form_cache(req: &ControllerRequest) -> rupal_form::FormCache {
    rupal_page::form::form_cache(&req.services)
}

/// The AJAX submissions of the add form to `media_library.ui`
/// (`?ajax_form=1`): Upload (`updateFormCallback()`) and Save
/// (`updateLibrary()`).
///
/// # Errors
///
/// `NotImplemented` for the parts listed in the module documentation.
pub async fn respond(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    state: &MediaLibraryState,
    key: &str,
) -> Result<ControllerResponse, PageError> {
    let Some(source) = add_source(ctx, &state.selected_type_id()) else {
        return Err(PageError::NotImplemented(format!(
            "media library add form submissions of type {}",
            state.selected_type_id()
        )));
    };
    let env = AddEnv {
        ctx: ctx.clone(),
        req: Arc::clone(req),
        source,
    };
    let form = crate::ui::upload_form(ctx, req, state, Some(env))?;
    let mut fctx: FormContext = rupal_page::form::form_context(ctx, req);
    let mut callbacks = (*fctx.callbacks).clone();
    crate::ui::register_upload_process(&mut callbacks);
    register_added_process(&mut callbacks, ctx);
    fctx.callbacks = Arc::new(callbacks);
    fctx.cache = Some(form_cache(req));
    let mut builder = rupal_form::FormBuilder::new(fctx);
    let mut form_state = FormState::new();
    let built = builder
        .build_form_ajax(&form, &mut form_state)
        .await
        .map_err(|e| match e {
            rupal_form::FormError::NotImplemented(m) => PageError::NotImplemented(m),
            other => setup(format!("form: {other}")),
        })?;
    let rupal_form::AjaxBuildResult::Ajax(mut built) = built else {
        return Err(PageError::NotImplemented(
            "media library add form request that is not an AJAX submission".into(),
        ));
    };
    // ManagedFile::processManagedFile(): the multipart enctype.
    if let (None, Some(Value::Array(attrs))) = (&form.oembed, built.get_mut("#attributes")) {
        attrs.insert("enctype", s("multipart/form-data"));
    }
    if form_state.any_errors {
        return Err(PageError::NotImplemented(
            "media library add form with validation errors".into(),
        ));
    }
    let callback = rupal_form::ajax::triggering_callback(&form_state).unwrap_or_default();
    let mut response = AjaxResponse::new();
    match callback.as_str() {
        "::updateFormCallback" => {
            let te = form_state.triggering_element.clone().unwrap_or_default();
            let wrapper = php::str_of(&php::arr(&te, "#ajax"), "wrapper");
            let element = rupal_render::Element::from_php(&built)
                .map_err(|e| setup(format!("media library add form: {e}")))?;
            response.add_insert_element(
                InsertMethod::ReplaceWith,
                Some(&format!("#{wrapper}")),
                element,
            );
            response.add_command(
                AjaxCommand::Invoke {
                    selector: ".js-media-library-add-form-added-media".into(),
                    method: "focus".into(),
                    args: PhpArray::new(),
                },
                false,
            );
        }
        "::updateLibrary" => {
            let ids: Vec<String> = php::arr(&form_state.storage, "media_ids")
                .iter()
                .map(|(_, v)| php::to_str(v))
                .collect();
            let mut media_ids = PhpArray::new();
            for id in &ids {
                media_ids.push(s(id));
            }
            response.add_command(
                AjaxCommand::Custom {
                    command: "updateMediaLibrarySelection".into(),
                    fields: arr(&[("mediaIds", Value::Array(media_ids))]),
                },
                false,
            );
            // buildMediaLibraryUi(): the UI with a new add form.
            let mut ui_state = state.clone();
            ui_state.remove("media_library_content");
            let ui = crate::ui::build_ui_fresh(ctx, req, &ui_state, key).await?;
            let element = rupal_render::Element::from_php(&ui)
                .map_err(|e| setup(format!("media library UI: {e}")))?;
            response.add_insert_element(
                InsertMethod::ReplaceWith,
                Some("#media-library-add-form-wrapper"),
                element,
            );
            let focus = ids.last().cloned().unwrap_or_default();
            response.add_command(
                AjaxCommand::Invoke {
                    selector: format!("#media-library-content [value={focus}]"),
                    method: "focus".into(),
                    args: PhpArray::new(),
                },
                false,
            );
            let available = state.available_slots();
            let selected = ids.len()
                + php::str_of(&form_state.values, "current_selection")
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .count();
            if available > 0 && i64::try_from(selected).unwrap_or(i64::MAX) > available {
                return Err(PageError::NotImplemented(
                    "the media library slot warning after Save".into(),
                ));
            }
        }
        other => {
            return Err(PageError::NotImplemented(format!(
                "media library add form callback {other}"
            )));
        }
    }
    let old = php::str_of(&built, "#build_id_old");
    let new = php::str_of(&built, "#build_id");
    if built.contains_key("#build_id_old") && old != new {
        response.add_command(AjaxCommand::UpdateBuildId { old, new }, true);
    }
    Ok(ControllerResponse::Ajax(Box::new(response)))
}
