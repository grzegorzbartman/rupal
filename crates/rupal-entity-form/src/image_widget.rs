//! The `image_image` widget of a single-value image field and the
//! `file_generic` widget of a single-value file field in a content entity
//! form: `ImageWidget`
//! with the alt field or `FileWidget`, both on `ManagedFile`
//! ([`ManagedFileWidget`]).
//!
//! The approach (the user picture of `modules/user`), for any field:
//!
//! 1. [`resolve`] runs before the form build: `ManagedFile::valueCallback()`
//!    (an upload of the submitted form is saved as a temporary file),
//!    `ManagedFile::submit()` for the Remove button, the widget data of the
//!    file (link, size, preview with the image style URL).
//! 2. [`element`] is the widget's form element: a container with the
//!    markup of `rupal_module_image::widget` (filled in by the
//!    `#after_build` callback with the IDs of the build), the alt
//!    `textfield` as a real form element between the two markup parts
//!    (`ImageWidget::process()`: `#access` with a file, `#required` from
//!    `alt_field_required`), and the Upload and Remove buttons as submit
//!    elements that are not printed (so that the form API finds the
//!    triggering element and its `#submit`).
//! 3. [`items`] is `ImageWidget::massageFormValues()` with
//!    `ImageItem::preSave()` (width and height of the file).
//!
//! The `file_generic` widget is the same without the preview and the alt
//! field (`rupal_module_file::widget::file_generic_markup`), with
//! `FileWidget::process()`'s `display` element (a checkbox "Include file in
//! display" with a file and `display_field`, else a hidden input: the
//! `display_default` or `1`) and `description` element (with a file and
//! `description_field`: `file.settings:description.type`/`length`); the
//! values follow `FileWidget::value()` ([`ImageWidgetState::display`],
//! [`ImageWidgetState::description`]).
//!
//! Field settings: `max_filesize` (the
//! `FileSizeLimit` validator and the help text's limit), `title_field` and
//! `title_field_required` (the title element after the alt element). A
//! refused AJAX upload answers the widget with the error in its
//! `status_messages` ([`ajax_response`]). Revision 2: `min_resolution`/
//! `max_resolution` (`FileImageDimensions`: the resize with the image
//! toolkit and its status message, [`add_upload_statuses`], the too-small
//! error, the help text line). Revision 3: a resolution with one side
//! (`800x`, `x600`: PHP compares the empty side as a string) and the
//! display and description inputs of `file_generic`.
//!
//! Revision 5: fields with more than one value ([`FileWidgets`],
//! `FileWidget::formMultipleElements()`): one widget per item at its delta,
//! the empty upload slot, the `_weight` selects and the AJAX wrapper of the
//! whole widget.
//!
//! Not ported (the caller gets `NotImplemented`): transliterated file
//! names, several files in one upload.

use std::sync::Arc;

use rupal_database::Value as DbValue;
use rupal_field::definitions::FieldDefinition;
use rupal_field::widget::FormDisplayComponent;
use rupal_form::FormState;
use rupal_form::php::{self, set, t as tr};
use rupal_page::{ControllerRequest, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

use crate::arr;

/// `Drupal\file\Element\ManagedFile::submit` (the Upload and Remove
/// buttons): the form is rebuilt; the value change happened in [`resolve`].
pub const MANAGED_FILE_SUBMIT: &str = "Drupal\\file\\Element\\ManagedFile::submit";

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn empty(v: Option<&Value>) -> bool {
    v.is_none_or(rupal_render::markup::php_empty)
}

/// The widget plugin of a [`ImageWidgetField`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagedFileWidget {
    /// `image_image` (`ImageWidget`).
    Image,
    /// `file_generic` (`FileWidget`).
    File,
}

/// The facts of an image or file field and its `image_image` or
/// `file_generic` widget.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageWidgetField {
    /// The widget plugin.
    pub widget: ManagedFileWidget,
    /// The field name (`field_media_image`).
    pub name: String,
    /// The field label.
    pub label: String,
    /// The field description.
    pub description: String,
    /// `file_extensions`.
    pub extensions: String,
    /// `file_directory` (with `[date:custom:…]` tokens).
    pub file_directory: String,
    /// The storage's `uri_scheme`.
    pub uri_scheme: String,
    /// The widget's `preview_image_style`.
    pub preview_style: String,
    /// The field is required.
    pub required: bool,
    /// `alt_field`.
    pub alt_field: bool,
    /// `alt_field_required`.
    pub alt_required: bool,
    /// `title_field`.
    pub title_field: bool,
    /// `max_resolution` (`FileImageDimensions` `maxDimensions`).
    pub max_resolution: Option<rupal_module_file::Resolution>,
    /// `min_resolution` (`FileImageDimensions` `minDimensions`).
    pub min_resolution: Option<rupal_module_file::Resolution>,
    /// `display_field` of a file field (the "Include file in display"
    /// checkbox).
    pub display_field: bool,
    /// `display_default` of a file field.
    pub display_default: bool,
    /// `description_field` of a file field.
    pub description_field: bool,
    /// The default image of an image field (`ImageWidget::formElement()`'s
    /// `#default_image`: the field's, else the storage's `default_image`
    /// with a `uuid`), shown as the preview of the empty widget.
    pub default_image: Option<PhpArray>,
    /// `title_field_required`.
    pub title_required: bool,
    /// `max_filesize` in bytes (`Bytes::toNumber()`; 0: the upload limit).
    pub max_filesize: u64,
    /// The form display weight.
    pub weight: Value,
    /// The storage's cardinality (`-1`: unlimited).
    pub cardinality: i64,
    /// The delta of this widget in its field's widgets (0 for a
    /// single-value field).
    pub delta: usize,
}

impl ImageWidgetField {
    /// The widget facts of a field definition and its form display
    /// component.
    ///
    /// # Errors
    ///
    /// `NotImplemented` for the settings this widget does not port.
    pub fn new(
        field: &FieldDefinition,
        component: &FormDisplayComponent,
    ) -> Result<Self, PageError> {
        let s = &field.settings;
        let unported = |what: &str| {
            Err(PageError::NotImplemented(format!(
                "image_image widget of {} with {what}",
                field.name
            )))
        };
        // `WxH`, `800x` or `x600`; other values are not ported.
        let resolution = |key: &str| {
            let v = s.get(key).map(php::to_str).unwrap_or_default();
            rupal_module_file::ImageDimensions::parse(&v)
        };
        let (Some(max_resolution), Some(min_resolution)) =
            (resolution("max_resolution"), resolution("min_resolution"))
        else {
            return unported("a max_resolution or min_resolution that is not WxH");
        };
        let text = |a: &PhpArray, k: &str| a.get(k).map(php::to_str).unwrap_or_default();
        let uri_scheme = match text(&field.storage.settings, "uri_scheme") {
            s if s.is_empty() => "public".to_owned(),
            s => s,
        };
        // `public` and `private` (FileItem's scheme options: the writable,
        // visible stream wrappers).
        if uri_scheme != "public" && uri_scheme != "private" {
            return unported(&format!("uri_scheme {uri_scheme}"));
        }
        Ok(Self {
            widget: ManagedFileWidget::Image,
            name: field.name.clone(),
            label: field.label.clone().unwrap_or_else(|| field.name.clone()),
            description: field.description.clone().unwrap_or_default(),
            extensions: text(s, "file_extensions"),
            file_directory: text(s, "file_directory"),
            uri_scheme,
            preview_style: text(&component.settings, "preview_image_style"),
            required: field.required,
            alt_field: !empty(s.get("alt_field")),
            alt_required: !empty(s.get("alt_field_required")),
            title_field: !empty(s.get("title_field")),
            title_required: !empty(s.get("title_field_required")),
            max_resolution,
            min_resolution,
            display_field: false,
            display_default: false,
            description_field: false,
            default_image: rupal_field::formatter::default_image(s, &field.storage.settings)
                .cloned(),
            max_filesize: rupal_file::upload::bytes_to_number(&text(s, "max_filesize")),
            weight: component.weight.clone(),
            cardinality: field.storage.cardinality,
            delta: 0,
        })
    }

    /// The widget facts of a file field and its `file_generic` form
    /// display component.
    ///
    /// # Errors
    ///
    /// `NotImplemented` for the settings this widget does not port.
    pub fn file_generic(
        field: &FieldDefinition,
        component: &FormDisplayComponent,
    ) -> Result<Self, PageError> {
        let s = &field.settings;
        let unported = |what: &str| {
            Err(PageError::NotImplemented(format!(
                "file_generic widget of {} with {what}",
                field.name
            )))
        };
        let text = |a: &PhpArray, k: &str| a.get(k).map(php::to_str).unwrap_or_default();
        let uri_scheme = match text(&field.storage.settings, "uri_scheme") {
            s if s.is_empty() => "public".to_owned(),
            s => s,
        };
        // `public` and `private` (FileItem's scheme options: the writable,
        // visible stream wrappers).
        if uri_scheme != "public" && uri_scheme != "private" {
            return unported(&format!("uri_scheme {uri_scheme}"));
        }
        Ok(Self {
            widget: ManagedFileWidget::File,
            name: field.name.clone(),
            label: field.label.clone().unwrap_or_else(|| field.name.clone()),
            description: field.description.clone().unwrap_or_default(),
            extensions: text(s, "file_extensions"),
            file_directory: text(s, "file_directory"),
            uri_scheme,
            preview_style: String::new(),
            required: field.required,
            alt_field: false,
            alt_required: false,
            title_field: false,
            title_required: false,
            max_resolution: None,
            min_resolution: None,
            display_field: !empty(field.storage.settings.get("display_field")),
            display_default: !empty(field.storage.settings.get("display_default")),
            description_field: !empty(s.get("description_field")),
            default_image: None,
            max_filesize: rupal_file::upload::bytes_to_number(&text(s, "max_filesize")),
            weight: component.weight.clone(),
            cardinality: field.storage.cardinality,
            delta: 0,
        })
    }

    fn is_image(&self) -> bool {
        self.widget == ManagedFileWidget::Image
    }

    /// `FileImageDimensions` of the field (`ImageItem::getUploadValidators()`).
    fn dimensions(&self) -> Option<rupal_module_file::ImageDimensions> {
        (self.is_image() && (self.max_resolution.is_some() || self.min_resolution.is_some()))
            .then_some(rupal_module_file::ImageDimensions {
                max: self.max_resolution.clone(),
                min: self.min_resolution.clone(),
                scale: scale_image,
            })
    }

    /// `file_upload_help`'s line of `FileImageDimensions`.
    fn dimensions_help(&self) -> Option<String> {
        let d = |r: &Option<rupal_module_file::Resolution>| r.as_ref().map(|r| r.raw.clone());
        match (d(&self.min_resolution), d(&self.max_resolution)) {
            (Some(min), Some(max)) if min == max => Some(format!(
                "Images must be exactly <strong>{max}</strong> pixels."
            )),
            (Some(min), Some(max)) => Some(format!(
                "Images must be larger than <strong>{min}</strong> pixels. Images larger than <strong>{max}</strong> pixels will be resized."
            )),
            (Some(min), None) => Some(format!(
                "Images must be larger than <strong>{min}</strong> pixels."
            )),
            (None, Some(max)) => Some(format!(
                "Images larger than <strong>{max}</strong> pixels will be resized."
            )),
            (None, None) => None,
        }
    }

    fn process_callback(&self) -> String {
        format!(
            "Drupal\\image\\rupal::imageWidgetProcess:{}:{}",
            self.name, self.delta
        )
    }

    fn after_build_callback(&self) -> String {
        format!(
            "Drupal\\image\\rupal::imageWidgetAfterBuild:{}:{}",
            self.name, self.delta
        )
    }

    /// The name of the widget's Upload button (`<field>_<delta>_upload_button`).
    #[must_use]
    pub fn upload_button(&self) -> String {
        format!("{}_{}_upload_button", self.name, self.delta)
    }

    /// The name of the widget's Remove button.
    #[must_use]
    pub fn remove_button(&self) -> String {
        format!("{}_{}_remove_button", self.name, self.delta)
    }

    /// The field has more than one value (`FileWidget::formMultipleElements()`).
    #[must_use]
    pub fn is_multiple(&self) -> bool {
        self.cardinality != 1
    }

    /// This widget at another delta.
    #[must_use]
    pub fn at(&self, delta: usize) -> Self {
        Self {
            delta,
            ..self.clone()
        }
    }

    fn delta_key(&self) -> String {
        self.delta.to_string()
    }
}

/// The value of an image widget for this request.
#[derive(Debug, Clone, Default)]
pub struct ImageWidgetState {
    /// The file of the value, with its widget data.
    pub file: Option<rupal_module_image::widget::WidgetFile>,
    /// The file URI.
    pub uri: Option<String>,
    /// `width`/`height` of the file (`ImageItem::preSave()`).
    pub dimensions: Option<(u32, u32)>,
    /// The upload limit text (`100 MB`).
    pub limit: String,
    /// Upload violations (HTML).
    pub upload_errors: Vec<String>,
    /// Status messages of the upload (HTML): `FileImageDimensions`' resize.
    pub statuses: Vec<String>,
    /// The refused file name.
    pub refused_upload: Option<String>,
    /// The stored alt text (the default value of the alt element).
    pub alt: String,
    /// The stored title.
    pub title: String,
    /// `display` of a `file_generic` value (`FileWidget::value()`).
    pub display: bool,
    /// `description` of a `file_generic` value.
    pub description: String,
    /// `file.settings:description` (`type`, `length`): the description
    /// element of `file_generic`.
    pub description_element: (String, i64),
    /// The preview of the default image in the empty widget
    /// (`ImageWidget::process()`: `image_style` of the preview style with the
    /// default image's `width` and `height`): style, URL, width, height.
    pub default_preview: Option<(String, String, i64, i64)>,
    /// The submitted `_weight` of a multi-value item.
    pub weight: Option<i64>,
}

/// The stored item of the widget's field (the default value).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoredItem {
    /// `target_id`.
    pub fid: i64,
    /// `alt` (image fields).
    pub alt: String,
    /// `title` (image fields).
    pub title: String,
    /// `display` (file fields; `None` when the column is NULL).
    pub display: Option<bool>,
    /// `description` (file fields).
    pub description: String,
}

impl StoredItem {
    /// The stored item of a loaded field item, `None` without a file.
    #[must_use]
    pub fn from_item(item: &[(String, DbValue)]) -> Option<Self> {
        let get = |k: &str| item.iter().find(|(n, _)| n == k).map(|(_, v)| v);
        let fid = get("target_id").and_then(DbValue::as_i64)?;
        let text = |k: &str| get(k).and_then(DbValue::to_php_string).unwrap_or_default();
        Some(Self {
            fid,
            alt: text("alt"),
            title: text("title"),
            display: get("display")
                .and_then(DbValue::to_php_string)
                .map(|d| !d.is_empty() && d != "0"),
            description: text("description"),
        })
    }
}

/// `ManagedFile::valueCallback()` and `ManagedFile::submit()` of the widget
/// for this request (before the build), and the widget data of its file.
/// `default` is the stored item.
///
/// # Errors
///
/// Database or file errors; `NotImplemented` for unported settings.
pub async fn resolve(
    ctx: &PageContext,
    req: &ControllerRequest,
    field: &ImageWidgetField,
    default: Option<StoredItem>,
    form_id: &str,
    timezone: &str,
) -> Result<ImageWidgetState, PageError> {
    resolve_at(ctx, req, field, default, form_id, timezone, true).await
}

/// [`resolve`] of the widget at `field.delta`; without `use_input` the
/// request's input is ignored (the new empty upload slot of a multi-value
/// field after its items were renumbered).
async fn resolve_at(
    ctx: &PageContext,
    req: &ControllerRequest,
    field: &ImageWidgetField,
    default: Option<StoredItem>,
    form_id: &str,
    timezone: &str,
    use_input: bool,
) -> Result<ImageWidgetState, PageError> {
    let settings = &req.services.settings;
    let limits = settings.upload_limits;
    // FileItem::getUploadValidators(): `FileSizeLimit` is the upload limit
    // or the field's `max_filesize`, whichever is smaller; the help text
    // (`file_upload_help`) prints that limit.
    let max_filesize = match field.max_filesize {
        0 => limits.upload_max_size(),
        m => m.min(limits.upload_max_size()),
    };
    let mut out = ImageWidgetState {
        limit: rupal_file::upload::format_size(max_filesize as f64),
        description_element: description_settings(ctx),
        ..ImageWidgetState::default()
    };
    if let Some(d) = &default {
        out.alt.clone_from(&d.alt);
        out.title.clone_from(&d.title);
    }
    let wrappers = Arc::new(
        rupal_file::stream_wrapper::StreamWrapperManager::from_settings(
            settings,
            ctx.site_root.clone(),
        ),
    );
    let fs = rupal_file::file_system::FileSystem::new(Arc::clone(&wrappers), settings);
    let now = req.services.time.request_time();
    let directory = rupal_module_file::replace_date_tokens(&field.file_directory, now, timezone)
        .map_err(|e| PageError::NotImplemented(e.to_string()))?;
    let file_settings = |path: &[&str]| ctx.config.value("file.settings", path).cloned();
    let flag = |path: &[&str]| !empty(file_settings(path).as_ref());
    let sanitize = rupal_file::upload::SanitizeConfig {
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
        allow_insecure_uploads: !empty(
            ctx.config.value("system.file", &["allow_insecure_uploads"]),
        ),
    };
    if sanitize.filename_sanitization.transliterate {
        return Err(PageError::NotImplemented(
            "file.settings filename_sanitization.transliterate".into(),
        ));
    }
    let target = rupal_module_file::UploadTarget {
        destination: format!("{}://{}", field.uri_scheme, directory.trim_matches('/')),
        extensions: field.extensions.clone(),
        max_filesize,
        is_image: field.is_image(),
        sanitize,
    };
    let submitted = use_input
        && req.method == "POST"
        && req.post.get("form_id").map(php::to_str).as_deref() == Some(form_id);
    let input_item = req
        .post
        .get(field.name.as_str())
        .and_then(Value::as_array)
        .and_then(|a| a.get(field.delta_key().as_str()))
        .and_then(Value::as_array)
        .cloned();
    let input_fids = submitted.then(|| {
        input_item
            .as_ref()
            .and_then(|a| a.get("fids"))
            .map(php::to_str)
            .unwrap_or_default()
    });
    // FileWidget::value(): an empty `display` input is the default without
    // fids, else 0 with the display field (an unchecked checkbox) or 1;
    // without input, the stored item or FileWidget's defaults.
    if let Some(fids) = &input_fids {
        let input = |k: &str| {
            input_item
                .as_ref()
                .and_then(|a| a.get(k))
                .map(php::to_str)
                .unwrap_or_default()
        };
        let display = input("display");
        out.display = if display.is_empty() || display == "0" {
            if fids.trim().is_empty() {
                field.display_default
            } else {
                !field.display_field
            }
        } else {
            true
        };
        out.description = input("description");
        // The items of a multi-value field move to other deltas when one is
        // removed: their submitted alt and title go with them.
        if field.is_multiple() {
            for (key, slot) in [("alt", &mut out.alt), ("title", &mut out.title)] {
                if input_item.as_ref().is_some_and(|a| a.contains_key(key)) {
                    *slot = input(key);
                }
            }
            out.weight = input("_weight").trim().parse::<i64>().ok();
        }
    } else {
        out.display = default
            .as_ref()
            .map_or(field.display_default, |d| d.display.unwrap_or(true));
        out.description = default
            .as_ref()
            .map(|d| d.description.clone())
            .unwrap_or_default();
    }
    let remove = field.remove_button();
    let prefix = format!("{}_{}", field.name, field.delta);
    let request = rupal_module_file::managed::ManagedFileRequest {
        parents_prefix: &prefix,
        input_fids: input_fids.as_deref(),
        default_fids: default.iter().map(|d| d.fid).collect(),
        // The button's own field (no JavaScript) or ajax.js's
        // `_triggering_element_name`.
        remove_clicked: submitted
            && (req.post.contains_key(remove.as_str())
                || req
                    .post
                    .get("_triggering_element_name")
                    .map(php::to_str)
                    .as_deref()
                    == Some(remove.as_str())),
    };
    let upload_ctx = rupal_module_file::UploadContext {
        conn: &req.services.conn,
        fs: &fs,
        time: req.services.time.as_ref(),
        uid: i64::try_from(ctx.account.uid).unwrap_or(0),
    };
    let dimensions = field.dimensions();
    let value = rupal_module_file::managed::resolve_with_dimensions(
        &upload_ctx,
        &target,
        &request,
        &req.files,
        dimensions.as_ref(),
    )
    .await
    .map_err(setup)?;
    out.upload_errors = value.upload_errors;
    out.statuses = value.statuses;
    out.refused_upload = value.refused_upload;
    if let Some(f) = value.files.first() {
        let url_ctx = rupal_file::stream_wrapper::UrlContext::new("http://localhost");
        let url = rupal_file::url::FileUrlGenerator::new(&wrappers, &url_ctx)
            .generate_string(&f.uri)
            .map_err(setup)?;
        let mut preview = (String::new(), String::new(), 0, 0);
        if field.is_image() {
            let bytes = fs
                .realpath(&f.uri)
                .and_then(|path| std::fs::read(path).ok())
                .unwrap_or_default();
            let info = rupal_module_file::toolkit::image_info(&bytes);
            out.dimensions = info.map(|i| (i.width, i.height));
            let style = rupal_module_image::style(ctx, &field.preview_style).ok_or_else(|| {
                PageError::NotImplemented(format!("image style {}", field.preview_style))
            })?;
            let mut dims = (
                info.map(|i| i64::from(i.width)),
                info.map(|i| i64::from(i.height)),
            );
            style.transform_dimensions(&mut dims);
            preview = (
                field.preview_style.clone(),
                style.build_url(&f.uri, &ctx.config.private_key, &ctx.config.hash_salt),
                dims.0.unwrap_or(0),
                dims.1.unwrap_or(0),
            );
        }
        out.uri = Some(f.uri.clone());
        out.file = Some(rupal_module_image::widget::WidgetFile {
            fid: f.fid,
            filename: f.filename.clone(),
            url,
            mime: f.filemime.clone(),
            icon_class: rupal_module_file::icon_class(&f.filemime).into(),
            size: rupal_file::upload::format_size(f.filesize as f64),
            preview,
        });
    } else if let Some(d) = &field.default_image
        && !field.preview_style.is_empty()
    {
        out.default_preview = default_preview(ctx, req, field, d).await?;
    }
    Ok(out)
}

/// `ImageWidget::process()`'s preview of the default image: the file with
/// the setting's UUID through the preview style (`image_style` with the
/// setting's `width` and `height`); `None` when no file has the UUID.
async fn default_preview(
    ctx: &PageContext,
    req: &ControllerRequest,
    field: &ImageWidgetField,
    default: &PhpArray,
) -> Result<Option<(String, String, i64, i64)>, PageError> {
    let rows = req
        .services
        .conn
        .fetch_all(
            "SELECT [uri] FROM {file_managed} WHERE [uuid] = :uuid",
            &rupal_database::args![":uuid" => rupal_field::formatter::default_image_uuid(default)],
        )
        .await
        .map_err(setup)?;
    let Some(uri) = rows
        .first()
        .and_then(|r| r.get("uri"))
        .and_then(DbValue::as_str)
        .map(str::to_owned)
    else {
        return Ok(None);
    };
    let style = rupal_module_image::style(ctx, &field.preview_style)
        .ok_or_else(|| PageError::NotImplemented(format!("image style {}", field.preview_style)))?;
    let number = |k: &str| {
        default
            .get(k)
            .map(php::to_str)
            .and_then(|v| v.trim().parse::<i64>().ok())
    };
    let mut dims = (number("width"), number("height"));
    style.transform_dimensions(&mut dims);
    Ok(Some((
        field.preview_style.clone(),
        style.build_url(&uri, &ctx.config.private_key, &ctx.config.hash_salt),
        dims.0.unwrap_or(0),
        dims.1.unwrap_or(0),
    )))
}

/// The `#ajax` of a `managed_file` button before the wrapper ID is known
/// (`processManagedFile()`: the remove button has effect `none`).
fn managed_file_ajax(field: &ImageWidgetField, effect: &str) -> Value {
    let mut query = PhpArray::new();
    query.insert(
        "element_parents",
        Value::str(&if field.is_multiple() {
            // FileWidget::process(): the buttons of a multi-value widget
            // replace the whole widget.
            format!("{}/widget", field.name)
        } else {
            format!("{}/widget/0", field.name)
        }),
    );
    Value::Array(arr(&[
        (
            "callback",
            php::list(&["Drupal\\file\\Element\\ManagedFile", "uploadAjaxCallback"]),
        ),
        (
            "options",
            Value::Array(arr(&[("query", Value::Array(query))])),
        ),
        ("wrapper", Value::Null),
        ("effect", Value::str(effect)),
        (
            "progress",
            Value::Array(arr(&[
                ("type", Value::str("throbber")),
                ("message", Value::Null),
            ])),
        ),
    ]))
}

/// The widget's form element (the `field_*` key of the form): see the
/// module documentation.
#[must_use]
pub fn element(field: &ImageWidgetField, state: &ImageWidgetState, access: bool) -> PhpArray {
    let description = &state.description_element;
    let button = |name: String, value: &str, effect: &str| {
        Value::Array(arr(&[
            ("#type", Value::str("submit")),
            ("#name", Value::str(&name)),
            ("#value", Value::str(value)),
            ("#validate", Value::Array(PhpArray::new())),
            ("#submit", php::list(&[MANAGED_FILE_SUBMIT])),
            // ImageWidget::validateRequiredFields(): the buttons of the
            // widget set no validation errors.
            ("#limit_validation_errors", Value::Array(PhpArray::new())),
            ("#ajax", managed_file_ajax(field, effect)),
            ("#printed", Value::Bool(true)),
        ]))
    };
    let markup = |weight: i64| {
        Value::Array(arr(&[
            ("#markup", Value::str("")),
            ("#weight", Value::Int(weight)),
        ]))
    };
    // ImageWidget::process(): the alt element.
    let alt = arr(&[
        ("#type", Value::str("textfield")),
        ("#title", tr("Alternative text", &[])),
        ("#default_value", Value::str(&state.alt)),
        (
            "#description",
            tr(
                "Short description of the image used by screen readers and displayed when the image is not loaded. This is important for accessibility.",
                &[],
            ),
        ),
        ("#maxlength", Value::Int(512)),
        ("#weight", Value::Int(1)),
        (
            "#access",
            Value::Bool(state.file.is_some() && field.alt_field),
        ),
        ("#required", Value::Bool(field.alt_required)),
        (
            "#parents",
            php::list(&[field.name.as_str(), &field.delta_key(), "alt"]),
        ),
    ]);
    // ... and the title element (after the alt element, as PHP's weights
    // -12 and -11).
    let title = arr(&[
        ("#type", Value::str("textfield")),
        ("#title", tr("Title", &[])),
        ("#default_value", Value::str(&state.title)),
        (
            "#description",
            tr(
                "The title is used as a tool tip when the user hovers the mouse over the image.",
                &[],
            ),
        ),
        ("#maxlength", Value::Int(1024)),
        ("#weight", Value::Int(2)),
        (
            "#access",
            Value::Bool(state.file.is_some() && field.title_field),
        ),
        ("#required", Value::Bool(field.title_required)),
        (
            "#parents",
            php::list(&[field.name.as_str(), &field.delta_key(), "title"]),
        ),
    ]);
    let class = |prefix: &str, v: &str| format!("{prefix}{}", v.replace('_', "-"));
    let (type_class, widget_class) = if field.is_image() {
        ("field--type-image", "field--widget-image-image")
    } else {
        ("field--type-file", "field--widget-file-generic")
    };
    let mut widget = arr(&[("before", markup(0))]);
    if field.is_image() {
        widget.insert("alt", Value::Array(alt));
        widget.insert("title", Value::Array(title));
        widget.insert("after", markup(3));
    } else {
        // FileWidget::process(): the display checkbox (`#value`, not a
        // default: FileWidget::value() decided it) and the description.
        // The hidden display input of an empty widget or of a field without
        // `display_field` is not printed by the admin theme (its
        // `file_managed_file` template leaves `display` out): no input, and
        // FileWidget::value() gives the same value without it.
        let parents = |k: &str| php::list(&[field.name.as_str(), &field.delta_key(), k]);
        if field.display_field && state.file.is_some() {
            widget.insert(
                "display",
                Value::Array(arr(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", tr("Include file in display", &[])),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", php::list(&["file-display"]))])),
                    ),
                    ("#value", Value::str(if state.display { "1" } else { "" })),
                    ("#return_value", Value::Int(1)),
                    ("#weight", Value::Int(2)),
                    ("#parents", parents("display")),
                ])),
            );
        }
        if field.description_field && state.file.is_some() {
            widget.insert(
                "description",
                Value::Array(arr(&[
                    ("#type", Value::str(&description.0)),
                    ("#title", tr("Description", &[])),
                    ("#value", Value::str(&state.description)),
                    ("#maxlength", Value::Int(description.1)),
                    (
                        "#description",
                        tr(
                            "The description may be used as the label of the link to the file.",
                            &[],
                        ),
                    ),
                    ("#weight", Value::Int(1)),
                    ("#parents", parents("description")),
                ])),
            );
        }
        widget.insert("after", markup(3));
    }
    let mut el = arr(&[
        ("#type", Value::str("container")),
        (
            "#parents",
            php::list(&[format!("{}_wrapper", field.name).as_str()]),
        ),
        (
            "#attributes",
            Value::Array(arr(&[(
                "class",
                php::list(&[
                    type_class,
                    class("field--name-", &field.name).as_str(),
                    widget_class,
                ]),
            )])),
        ),
        ("#weight", field.weight.clone()),
        ("#access", Value::Bool(access)),
        (
            "#process",
            php::list(&[
                "Drupal\\Core\\Render\\Element\\Container::processGroup",
                "Drupal\\Core\\Render\\Element\\Container::processContainer",
                field.process_callback().as_str(),
            ]),
        ),
        (
            "#after_build",
            php::list(&[field.after_build_callback().as_str()]),
        ),
        ("widget", Value::Array(widget)),
        (
            "rupal_enctype",
            Value::Array(arr(&[
                ("#type", Value::str("file")),
                ("#access", Value::Bool(false)),
            ])),
        ),
    ]);
    el.insert(
        field.upload_button().as_str(),
        button(field.upload_button(), "Upload", "fade"),
    );
    el.insert(
        field.remove_button().as_str(),
        button(field.remove_button(), "Remove", "none"),
    );
    el
}

/// Registers the widget's `#process` and `#after_build` callbacks and the
/// `ManagedFile::submit` handler for this request's widget state.
pub fn register_callbacks(
    callbacks: &mut rupal_form::FormCallbacks,
    field: &ImageWidgetField,
    state: &ImageWidgetState,
) {
    callbacks.handler(
        MANAGED_FILE_SUBMIT,
        |_form: &mut PhpArray, state: &mut FormState| {
            state.rebuild = true;
            Ok(())
        },
    );
    let name = field.name.clone();
    let delta = field.delta;
    let (upload_name, remove_name) = (field.upload_button(), field.remove_button());
    let upload_error = upload_error_message(state);
    callbacks.process(
        &field.process_callback(),
        move |mut el, form_state, build| {
            // ManagedFileElementHelper::saveFileUploads() sets the error of a
            // refused upload while the form is processed (the value callback):
            // an error set in the form builder is lost when a submitted form is
            // built again (FormBuilder::buildForm() restores the form state from
            // before the retrieval), so the Save of a form with a refused upload
            // was not stopped.
            // (A rebuild after validation cannot set errors: ignored there.)
            if let Some(message) = &upload_error {
                let _ = form_state.set_error_by_name(
                    &format!("{name}][{delta}"),
                    rupal_render::markup::markup_value(message),
                );
            }
            // processManagedFile(): the element's #id (doBuildForm), the AJAX
            // wrapper, the upload input.
            let ids = arr(&[
                (
                    "element",
                    Value::str(&build.ids.get_unique_id(&format!("edit-{name}-{delta}"))),
                ),
                (
                    "wrapper",
                    Value::str(&build.ids.get_unique_id("ajax-wrapper")),
                ),
                (
                    "upload",
                    Value::str(
                        &build
                            .ids
                            .get_unique_id(&format!("edit-{name}-{delta}-upload")),
                    ),
                ),
            ]);
            // A multi-value widget's buttons replace the whole widget: its
            // wrapper ID comes from the outer element (`#rupal_multi_wrapper`).
            let wrapper = match form_state
                .storage
                .get(MULTI_WRAPPER_STORAGE)
                .and_then(Value::as_array)
                .and_then(|w| w.get(name.as_str()))
            {
                Some(w) => w.clone(),
                None => ids.get("wrapper").cloned().unwrap_or(Value::Null),
            };
            for b in [&upload_name, &remove_name] {
                if let Some(Value::Array(button)) = el.get_mut(b.as_str())
                    && let Some(Value::Array(ajax)) = button.get_mut("#ajax")
                {
                    ajax.insert("wrapper", wrapper.clone());
                }
            }
            set(&mut el, "#rupal_widget_ids", Value::Array(ids));
            Ok(el)
        },
    );
    let field = field.clone();
    let state = state.clone();
    callbacks.process(
        &field.after_build_callback(),
        move |mut el, _form_state, _build| {
            let ids = php::arr(&el, "#rupal_widget_ids");
            let child_id = |key: &str| php::str_of(&php::arr(&el, key), "#id");
            let widget_ids = rupal_module_image::widget::WidgetIds {
                element: php::str_of(&ids, "element"),
                wrapper: php::str_of(&ids, "wrapper"),
                upload: php::str_of(&ids, "upload"),
                upload_button: child_id(&field.upload_button()),
                remove_button: child_id(&field.remove_button()),
            };
            let (head, tail) = if field.is_image() {
                let wf = rupal_module_image::widget::WidgetField {
                    name: field.name.clone(),
                    label: field.label.clone(),
                    description: field.description.clone(),
                    extensions: field.extensions.clone(),
                    limit: state.limit.clone(),
                    required: field.required,
                    // The alt and title elements go between the parts.
                    alt_field: field.alt_field || field.title_field,
                };
                let (mut head, tail) =
                    rupal_module_image::widget::markup_parts(&wf, state.file.as_ref(), &widget_ids);
                // ImageWidget::process(): the default image's preview in
                // the empty widget.
                if state.file.is_none()
                    && let Some((style, src, w, h)) = &state.default_preview
                {
                    let esc = rupal_component::html::escape;
                    head = head.replacen(
                        "<input aria-describedby=",
                        &format!(
                            "<div class=\"r-image-widget__preview\"><img src=\"{}\" width=\"{w}\" height=\"{h}\" alt=\"\" loading=\"lazy\" class=\"image-style-{}\" /></div>\n<input aria-describedby=",
                            esc(src),
                            esc(style)
                        ),
                        1,
                    );
                }
                // file_upload_help: the dimensions line after the types.
                if let Some(help) = field.dimensions_help() {
                    let types = format!(
                        "Allowed types: {}.</div>",
                        rupal_component::html::escape(&field.extensions)
                    );
                    head = head.replacen(
                        &types,
                        &format!("{}<br />{help}</div>", types.trim_end_matches("</div>")),
                        1,
                    );
                }
                (head, tail)
            } else {
                let wf = rupal_module_file::widget::FileWidgetMarkup {
                    name: field.name.clone(),
                    label: field.label.clone(),
                    description: field.description.clone(),
                    extensions: field.extensions.clone(),
                    limit: state.limit.clone(),
                    required: field.required,
                };
                let link = state
                    .file
                    .as_ref()
                    .map(rupal_module_image::widget::WidgetFile::link);
                let html =
                    rupal_module_file::widget::file_generic_markup(&wf, link.as_ref(), &widget_ids);
                // The display and description elements go inside the form
                // item, after the file (or the help text).
                const CLOSE: &str = "</div>\n</div></details></div>";
                match html.rfind(CLOSE) {
                    Some(at) => (html[..at].to_owned(), html[at..].to_owned()),
                    None => (html, String::new()),
                }
            };
            // The markup templates print delta 0's names.
            let (head, tail) = if field.delta == 0 {
                (head, tail)
            } else {
                let renumber = |html: &str| {
                    html.replace(
                        &format!("{}_0", field.name),
                        &format!("{}_{}", field.name, field.delta),
                    )
                    .replace(
                        &format!("{}[0]", field.name),
                        &format!("{}[{}]", field.name, field.delta),
                    )
                };
                (renumber(&head), renumber(&tail))
            };
            // file_upload_help of a multi-value field: the cardinality line.
            let head = if field.is_multiple() {
                let line = if field.cardinality < 0 {
                    php::to_str(&tr(
                        "Unlimited number of files can be uploaded to this field.",
                        &[],
                    ))
                } else {
                    rupal_string_translation::format_plural(
                        field.cardinality as f64,
                        "@count file only.",
                        "Maximum @count files.",
                        "",
                        None,
                    )
                    .replace("@count", &field.cardinality.to_string())
                };
                head.replacen("1 file only.", &line, 1)
            } else {
                head
            };
            // ManagedFile::getInfo() attaches `file/drupal.file`; the visible
            // button (preRenderManagedFile() hides the other one) brings its
            // `#ajax` settings; processManagedFile() adds the allowed
            // extensions of the upload input (only rendered without a file).
            let visible = if state.file.is_some() {
                field.remove_button()
            } else {
                field.upload_button()
            };
            let button_attached = php::arr(&php::arr(&el, &visible), "#attached");
            let mut attached = arr(&[("library", php::list(&["file/drupal.file"]))]);
            attached = rupal_render::metadata::merge_attachments(&attached, &button_attached);
            if state.file.is_none() {
                let list: Vec<&str> = field
                    .extensions
                    .split(' ')
                    .filter(|e| !e.is_empty())
                    .collect();
                let elements = arr(&[(
                    &format!("#{}", widget_ids.upload) as &str,
                    Value::str(&list.join(",")),
                )]);
                let file = arr(&[("elements", Value::Array(elements))]);
                let extra = arr(&[(
                    "drupalSettings",
                    Value::Array(arr(&[("file", Value::Array(file))])),
                )]);
                attached = rupal_render::metadata::merge_attachments(&attached, &extra);
            }
            let widget = php::arr_mut(&mut el, "widget");
            let before = php::arr_mut(widget, "before");
            before.insert("#markup", rupal_render::markup::markup_value(&head));
            before.insert("#attached", Value::Array(attached));
            if let Some(Value::Array(after)) = widget.get_mut("after") {
                after.insert("#markup", rupal_render::markup::markup_value(&tail));
            }
            Ok(el)
        },
    );
}

/// `ImageWidget::massageFormValues()` + `ImageItem::preSave()`: the field
/// items of the widget value (`alt` from the submitted alt element). For
/// `file_generic`: `FileWidget::massageFormValues()` with the `display` and
/// `description` of `FileWidget::value()`.
#[must_use]
pub fn items(
    field: &ImageWidgetField,
    state: &ImageWidgetState,
    form_state: &FormState,
) -> Vec<rupal_entity::sql::Item> {
    let Some(f) = &state.file else {
        return Vec::new();
    };
    if !field.is_image() {
        return vec![vec![
            ("target_id".to_owned(), DbValue::Int(f.fid)),
            ("display".to_owned(), DbValue::Int(i64::from(state.display))),
            (
                "description".to_owned(),
                DbValue::Str(state.description.clone()),
            ),
        ]];
    }
    let submitted = |key: &str, stored: &str| {
        form_state
            .values
            .get(field.name.as_str())
            .and_then(Value::as_array)
            .and_then(|a| a.get(field.delta_key().as_str()))
            .and_then(Value::as_array)
            .and_then(|a| a.get(key))
            .map_or_else(|| stored.to_owned(), php::to_str)
    };
    let alt = if field.alt_field {
        submitted("alt", &state.alt)
    } else {
        String::new()
    };
    // Without `title_field` the element has no access: its default (the
    // stored title) is the value.
    let title = if field.title_field {
        submitted("title", &state.title)
    } else {
        state.title.clone()
    };
    let (w, h) = state.dimensions.unwrap_or((0, 0));
    let dim = |n: u32| {
        if n == 0 {
            DbValue::Null
        } else {
            DbValue::Int(i64::from(n))
        }
    };
    vec![vec![
        ("target_id".to_owned(), DbValue::Int(f.fid)),
        ("alt".to_owned(), DbValue::Str(alt)),
        ("title".to_owned(), DbValue::Str(title)),
        ("width".to_owned(), dim(w)),
        ("height".to_owned(), dim(h)),
    ]]
}

/// The error of a refused upload on the widget's element
/// (`ManagedFileElementHelper::saveFileUploads()`).
///
/// # Errors
///
/// A form state error.
pub fn set_upload_error(
    field: &ImageWidgetField,
    state: &ImageWidgetState,
    form_state: &mut FormState,
) -> rupal_form::Result<()> {
    if let Some(message) = upload_error_message(state) {
        form_state.set_error_by_name(
            &format!("{}][{}", field.name, field.delta),
            rupal_render::markup::markup_value(&message),
        )?;
    }
    Ok(())
}

/// The status messages of the upload (`FileImageDimensions`' resize,
/// `MessengerInterface::addStatus()` of the validator).
pub fn add_upload_statuses(state: &ImageWidgetState, messenger: &dyn rupal_form::Messenger) {
    for message in &state.statuses {
        messenger.add_message(rupal_render::markup::markup_value(message), "status");
    }
}

/// `Image::scale($width, $height)` and `save()` of the GD toolkit
/// (`system.image.gd:jpeg_quality` 75, its default): the new bytes and
/// dimensions.
fn scale_image(
    bytes: &[u8],
    width: Option<u32>,
    height: Option<u32>,
) -> Option<(Vec<u8>, u32, u32)> {
    let mut image = rupal_module_image::toolkit::ToolkitImage::load(bytes).ok()?;
    image
        .scale(width.map(f64::from), height.map(f64::from), false)
        .ok()?;
    let out = image.save(75).ok()?;
    Some((out, image.width(), image.height()))
}

/// `FormFileUploader::saveFormUploadedFiles()`'s message of a refused
/// upload: the file name and the violations as an item list.
fn upload_error_message(state: &ImageWidgetState) -> Option<String> {
    let name = state.refused_upload.as_ref()?;
    let items: String = state
        .upload_errors
        .iter()
        .map(|e| format!("<li>{e}</li>"))
        .collect();
    Some(format!(
        "The specified file <em class=\"placeholder\">{}</em> could not be uploaded.<div class=\"item-list\"><ul>{items}</ul></div>",
        rupal_component::html::escape(name)
    ))
}

/// `ManagedFile::uploadAjaxCallback()`'s `status_messages` in the
/// element's `#prefix`: the messages of the request (deleted from the
/// messenger, as `StatusMessages::renderMessages()`), inside the AJAX
/// wrapper `<div>` that opens the widget markup.
fn add_status_messages(widget: &mut PhpArray, messages: Vec<(String, Vec<Value>)>) {
    if messages.iter().all(|(_, m)| m.is_empty()) {
        return;
    }
    let mut list = PhpArray::new();
    for (kind, items) in messages {
        let mut l = PhpArray::new();
        for m in items {
            l.push(m);
        }
        list.insert(kind.as_str(), Value::Array(l));
    }
    let headings = arr(&[
        ("status", tr("Status message", &[])),
        ("error", tr("Error message", &[])),
        ("warning", tr("Warning message", &[])),
    ]);
    let before = php::arr_mut(widget, "before");
    let head = php::str_of(before, "#markup");
    // The widget markup starts with the wrapper `<div id="ajax-wrapper…">`.
    let (open, rest) = match head.find('>') {
        Some(i) if head.starts_with("<div") => head.split_at(i + 1),
        _ => ("", head.as_str()),
    };
    let (open, rest) = (open.to_owned(), rest.to_owned());
    before.insert("#markup", rupal_render::markup::markup_value(&rest));
    widget.insert(
        "wrapper_open",
        Value::Array(arr(&[
            ("#markup", rupal_render::markup::markup_value(&open)),
            ("#weight", Value::Int(-2)),
        ])),
    );
    widget.insert(
        "status_messages",
        Value::Array(arr(&[
            ("#theme", Value::str("status_messages")),
            ("#message_list", Value::Array(list)),
            ("#status_headings", Value::Array(headings)),
            ("#weight", Value::Int(-1)),
        ])),
    );
}

/// `ManagedFile::uploadAjaxCallback()` (the buttons' `#ajax['callback']`).
pub const UPLOAD_AJAX_CALLBACK: &str = "Drupal\\file\\Element\\ManagedFile::uploadAjaxCallback";

/// `FormAjaxSubscriber::onException()` and `FormAjaxResponseBuilder` for
/// the widget's Upload and Remove buttons (`?ajax_form=1`,
/// `_wrapper_format=drupal_ajax`):
/// `ManagedFile::uploadAjaxCallback()` replaces the AJAX wrapper with the
/// widget of the rebuilt form (random IDs), after `update_build_id`.
///
/// A refused upload (too large, a wrong extension) gives the widget without
/// a file and the error message in the `status_messages` before it.
///
/// # Errors
///
/// `NotImplemented` for another callback; form errors.
pub async fn ajax_response(
    form: &dyn rupal_form::FormInterface,
    fctx: rupal_form::FormContext,
    field: &ImageWidgetField,
    state: &ImageWidgetState,
) -> Result<rupal_page::ControllerResponse, PageError> {
    let messenger = Arc::clone(&fctx.messenger);
    let mut builder = rupal_form::FormBuilder::new(fctx);
    let mut form_state = FormState::new();
    set(
        &mut form_state.build_info,
        "args",
        Value::Array(PhpArray::new()),
    );
    let built = builder
        .build_form_ajax(form, &mut form_state)
        .await
        .map_err(|e| match e {
            rupal_form::FormError::NotImplemented(m) => PageError::NotImplemented(m),
            other => PageError::Setup(format!("form: {other}")),
        })?;
    let rupal_form::AjaxBuildResult::Ajax(built) = built else {
        return Err(PageError::NotImplemented(
            "ajax_form request that is not an AJAX submission of the form".into(),
        ));
    };
    if rupal_form::ajax::triggering_callback(&form_state).as_deref() != Some(UPLOAD_AJAX_CALLBACK) {
        return Err(PageError::NotImplemented(
            "an #ajax callback other than uploadAjaxCallback".into(),
        ));
    }
    // The widget of the rebuilt form: the markup parts and, for an image
    // with a file, the processed alt element between them; the page site
    // renders it (with the `#attached` of the markup).
    let mut widget = php::arr(&php::arr(&built, &field.name), "widget");
    // The messages of the request: the form error handler's (the refused
    // upload's error, set while the form was built), or the upload error
    // itself when the form came from the form cache.
    let mut messages = messenger.delete_all();
    if let Some(message) = upload_error_message(state) {
        let message = rupal_render::markup::markup_value(&message);
        match messages.iter_mut().find(|(kind, _)| kind == "error") {
            Some((_, list)) if list.contains(&message) => {}
            Some((_, list)) => list.push(message),
            None => messages.push(("error".to_owned(), vec![message])),
        }
    }
    add_status_messages(&mut widget, messages);
    let element = rupal_render::Element::from_php(&widget)
        .map_err(|e| PageError::Setup(format!("ajax widget: {e}")))?;
    let mut response = rupal_render::ajax::AjaxResponse::new();
    response.add_insert_element(rupal_render::ajax::InsertMethod::ReplaceWith, None, element);
    let old = php::str_of(&built, "#build_id_old");
    let new = php::str_of(&built, "#build_id");
    if built.contains_key("#build_id_old") && old != new {
        response.add_command(
            rupal_render::ajax::AjaxCommand::UpdateBuildId { old, new },
            true,
        );
    }
    Ok(rupal_page::ControllerResponse::Ajax(Box::new(response)))
}

/// `file.settings:description` (`type`, `length`).
fn description_settings(ctx: &PageContext) -> (String, i64) {
    let kind = ctx
        .config
        .string("file.settings", &["description", "type"])
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "textfield".to_owned());
    let length = ctx
        .config
        .value("file.settings", &["description", "length"])
        .map(php::to_str)
        .and_then(|l| l.parse::<i64>().ok())
        .unwrap_or(128);
    (kind, length)
}

/// The form state storage key of the AJAX wrapper IDs of multi-value
/// widgets (`<field>` => `edit-<field>-ajax-wrapper`), set by the outer
/// element's `#process` before its children are processed.
const MULTI_WRAPPER_STORAGE: &str = "rupal_file_widget_multi_wrapper";

/// The widgets of one image or file field: one widget for a single-value
/// field; for a multi-value field `FileWidget::formMultipleElements()`:
/// one widget per item and an empty
/// upload slot while the cardinality allows one.
#[derive(Debug, Clone)]
pub struct FileWidgets {
    /// The field (delta 0).
    pub field: ImageWidgetField,
    /// The widgets in delta order: the items, then the empty slot.
    pub slots: Vec<(ImageWidgetField, ImageWidgetState)>,
}

impl FileWidgets {
    /// The field's widgets for this request. `defaults` are the stored
    /// items in delta order.
    ///
    /// A single-value field is [`resolve`]. A multi-value field: without
    /// input one widget per stored item; with input every submitted delta
    /// is resolved (`ManagedFile::valueCallback()`, the Upload and Remove
    /// buttons), the deltas without a file are dropped and the others
    /// renumbered (`FileWidget::submit()`), then the empty slot is added
    /// when the cardinality allows it.
    ///
    /// # Errors
    ///
    /// Database or file errors; `NotImplemented` for unported settings.
    pub async fn resolve(
        ctx: &PageContext,
        req: &ControllerRequest,
        field: ImageWidgetField,
        defaults: Vec<StoredItem>,
        form_id: &str,
        timezone: &str,
    ) -> Result<Self, PageError> {
        if !field.is_multiple() {
            let state = resolve(
                ctx,
                req,
                &field,
                defaults.into_iter().next(),
                form_id,
                timezone,
            )
            .await?;
            return Ok(Self {
                slots: vec![(field.clone(), state)],
                field,
            });
        }
        let submitted = req.method == "POST"
            && req.post.get("form_id").map(php::to_str).as_deref() == Some(form_id);
        let input_deltas: Vec<usize> = if submitted {
            let mut d: Vec<usize> = req
                .post
                .get(field.name.as_str())
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|(k, _)| match k {
                            rupal_php_compat::ArrayKey::Int(i) => usize::try_from(*i).ok(),
                            rupal_php_compat::ArrayKey::Str(_) => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            d.sort_unstable();
            d
        } else {
            (0..defaults.len()).collect()
        };
        let mut filled = Vec::new();
        for d in input_deltas {
            let at = field.at(d);
            let state = resolve(ctx, req, &at, defaults.get(d).cloned(), form_id, timezone).await?;
            if state.file.is_some() {
                filled.push(state);
            }
        }
        let mut slots: Vec<(ImageWidgetField, ImageWidgetState)> = filled
            .into_iter()
            .enumerate()
            .map(|(d, s)| (field.at(d), s))
            .collect();
        let count = slots.len();
        if field.cardinality < 0 || i64::try_from(count).unwrap_or(i64::MAX) < field.cardinality {
            let at = field.at(count);
            let state = resolve_at(ctx, req, &at, None, form_id, timezone, false).await?;
            slots.push((at, state));
        }
        Ok(Self { field, slots })
    }

    /// The field name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.field.name
    }

    /// The button of one of the widgets is the triggering element `name`.
    #[must_use]
    pub fn has_button(&self, name: &str) -> bool {
        self.slots
            .iter()
            .any(|(f, _)| f.upload_button() == name || f.remove_button() == name)
    }

    /// The widget's form element (the `field_*` key of the form): the single
    /// widget, or the multi-value element with the widgets, the `_weight`
    /// selects of the items (`FileWidget::processMultiple()`) and the AJAX
    /// wrapper around them.
    #[must_use]
    pub fn element(&self, access: bool) -> PhpArray {
        if !self.field.is_multiple() {
            return match self.slots.first() {
                Some((f, s)) => element(f, s, access),
                None => PhpArray::new(),
            };
        }
        let count = i64::try_from(self.slots.len()).unwrap_or(0);
        let mut widgets = PhpArray::new();
        for (i, (f, s)) in self.slots.iter().enumerate() {
            let mut el = element(f, s, true);
            el.insert("#weight", Value::Int(i64::try_from(i).unwrap_or(0)));
            el.insert(
                "#parents",
                php::list(&[format!("{}_wrapper_{}", f.name, f.delta).as_str()]),
            );
            let parents = php::list(&[f.name.as_str(), &f.delta_key(), "_weight"]);
            let delta = i64::try_from(f.delta).unwrap_or(0);
            let weight = match &s.file {
                Some(file) => {
                    // getDescriptionFromElement(): the description, else the
                    // file name.
                    let label = if s.description.is_empty() {
                        file.filename.clone()
                    } else {
                        s.description.clone()
                    };
                    arr(&[
                        ("#type", Value::str("weight")),
                        (
                            "#title",
                            tr("Weight for @title", &[("@title", Value::str(&label))]),
                        ),
                        ("#title_display", Value::str("invisible")),
                        ("#delta", Value::Int(count)),
                        ("#default_value", Value::Int(delta)),
                        (
                            "#attributes",
                            Value::Array(arr(&[("class", php::list(&["r-file-weight"]))])),
                        ),
                        ("#weight", Value::Int(4)),
                        ("#parents", parents),
                    ])
                }
                None => arr(&[
                    ("#type", Value::str("hidden")),
                    ("#default_value", Value::Int(delta)),
                    ("#parents", parents),
                ]),
            };
            php::arr_mut(&mut el, "widget").insert("_weight", Value::Array(weight));
            widgets.insert(f.delta_key().as_str(), Value::Array(el));
        }
        let (type_class, widget_class) = if self.field.is_image() {
            ("field--type-image", "field--widget-image-image")
        } else {
            ("field--type-file", "field--widget-file-generic")
        };
        let mut el = arr(&[
            ("#type", Value::str("container")),
            (
                "#parents",
                php::list(&[format!("{}_wrapper", self.field.name).as_str()]),
            ),
            (
                "#attributes",
                Value::Array(arr(&[(
                    "class",
                    php::list(&[
                        type_class,
                        format!("field--name-{}", self.field.name.replace('_', "-")).as_str(),
                        widget_class,
                        "r-file-widget-multiple",
                    ]),
                )])),
            ),
            ("#weight", self.field.weight.clone()),
            ("#access", Value::Bool(access)),
            (
                "#process",
                php::list(&[
                    "Drupal\\Core\\Render\\Element\\Container::processGroup",
                    "Drupal\\Core\\Render\\Element\\Container::processContainer",
                    multi_process_callback(&self.field).as_str(),
                ]),
            ),
        ]);
        el.insert("widget", Value::Array(widgets));
        el
    }

    /// Registers the callbacks of every widget and of the multi-value
    /// element.
    pub fn register_callbacks(&self, callbacks: &mut rupal_form::FormCallbacks) {
        for (f, s) in &self.slots {
            register_callbacks(callbacks, f, s);
        }
        if !self.field.is_multiple() {
            return;
        }
        let name = self.field.name.clone();
        callbacks.process(
            &multi_process_callback(&self.field),
            move |mut el, form_state, build| {
                // FileWidget::processMultiple(): the AJAX wrapper of the
                // whole widget (`<#id>-ajax-wrapper`).
                let id = build.ids.get_unique_id(&format!("edit-{name}"));
                let wrapper = format!("{id}-ajax-wrapper");
                let mut ids = form_state
                    .storage
                    .get(MULTI_WRAPPER_STORAGE)
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                ids.insert(name.as_str(), Value::str(&wrapper));
                form_state
                    .storage
                    .insert(MULTI_WRAPPER_STORAGE, Value::Array(ids));
                el.insert(
                    "#prefix",
                    rupal_render::markup::markup_value(&format!("<div id=\"{wrapper}\">")),
                );
                el.insert("#suffix", rupal_render::markup::markup_value("</div>"));
                Ok(el)
            },
        );
    }

    /// The upload errors of every widget.
    pub fn set_upload_errors(&self, form_state: &mut FormState) {
        for (f, s) in &self.slots {
            let _ = set_upload_error(f, s, form_state);
        }
    }

    /// The status messages of the uploads.
    pub fn add_upload_statuses(&self, messenger: &dyn rupal_form::Messenger) {
        for (_, s) in &self.slots {
            add_upload_statuses(s, messenger);
        }
    }

    /// `WidgetBase::extractFormValues()` (the items sorted by their
    /// `_weight`) with `FileWidget::massageFormValues()`: the field items in
    /// the submitted order.
    #[must_use]
    pub fn items(&self, form_state: &FormState) -> Vec<rupal_entity::sql::Item> {
        let mut weighted: Vec<(i64, usize, Vec<rupal_entity::sql::Item>)> = Vec::new();
        for (i, (f, s)) in self.slots.iter().enumerate() {
            let weight = form_state
                .values
                .get(f.name.as_str())
                .and_then(Value::as_array)
                .and_then(|a| a.get(f.delta_key().as_str()))
                .and_then(Value::as_array)
                .and_then(|a| a.get("_weight"))
                .map(php::to_str)
                .and_then(|w| w.trim().parse::<i64>().ok())
                .unwrap_or(i64::try_from(i).unwrap_or(0));
            weighted.push((weight, i, items(f, s, form_state)));
        }
        // SortArray::sortByKeyInt() keeps equal weights in delta order.
        weighted.sort_by_key(|(w, i, _)| (*w, *i));
        weighted
            .into_iter()
            .flat_map(|(_, _, items)| items)
            .collect()
    }

    /// The AJAX response of an Upload or Remove button of these widgets.
    ///
    /// # Errors
    ///
    /// See [`ajax_response`].
    pub async fn ajax_response(
        &self,
        form: &dyn rupal_form::FormInterface,
        fctx: rupal_form::FormContext,
        trigger: &str,
    ) -> Result<rupal_page::ControllerResponse, PageError> {
        let (field, state) = self
            .slots
            .iter()
            .find(|(f, _)| f.upload_button() == trigger || f.remove_button() == trigger)
            .or_else(|| self.slots.first())
            .ok_or_else(|| PageError::NotImplemented("a file widget without slots".into()))?;
        if self.field.is_multiple() {
            return ajax_response_multiple(form, fctx, &self.field, state).await;
        }
        ajax_response(form, fctx, field, state).await
    }
}

fn multi_process_callback(field: &ImageWidgetField) -> String {
    format!(
        "Drupal\\file\\Plugin\\Field\\FieldWidget\\FileWidget::processMultiple:{}",
        field.name
    )
}

/// `ManagedFile::uploadAjaxCallback()` of a multi-value widget: the whole
/// element (`element_parents` `<field>/widget`) replaces the wrapper.
async fn ajax_response_multiple(
    form: &dyn rupal_form::FormInterface,
    fctx: rupal_form::FormContext,
    field: &ImageWidgetField,
    state: &ImageWidgetState,
) -> Result<rupal_page::ControllerResponse, PageError> {
    let messenger = Arc::clone(&fctx.messenger);
    let mut builder = rupal_form::FormBuilder::new(fctx);
    let mut form_state = FormState::new();
    set(
        &mut form_state.build_info,
        "args",
        Value::Array(PhpArray::new()),
    );
    let built = builder
        .build_form_ajax(form, &mut form_state)
        .await
        .map_err(|e| match e {
            rupal_form::FormError::NotImplemented(m) => PageError::NotImplemented(m),
            other => PageError::Setup(format!("form: {other}")),
        })?;
    let rupal_form::AjaxBuildResult::Ajax(built) = built else {
        return Err(PageError::NotImplemented(
            "ajax_form request that is not an AJAX submission of the form".into(),
        ));
    };
    if rupal_form::ajax::triggering_callback(&form_state).as_deref() != Some(UPLOAD_AJAX_CALLBACK) {
        return Err(PageError::NotImplemented(
            "an #ajax callback other than uploadAjaxCallback".into(),
        ));
    }
    let mut element = php::arr(&built, &field.name);
    let mut messages = messenger.delete_all();
    if let Some(message) = upload_error_message(state) {
        let message = rupal_render::markup::markup_value(&message);
        match messages.iter_mut().find(|(kind, _)| kind == "error") {
            Some((_, list)) if list.contains(&message) => {}
            Some((_, list)) => list.push(message),
            None => messages.push(("error".to_owned(), vec![message])),
        }
    }
    if messages.iter().any(|(_, m)| !m.is_empty()) {
        let mut list = PhpArray::new();
        for (kind, items) in messages {
            let mut l = PhpArray::new();
            for m in items {
                l.push(m);
            }
            list.insert(kind.as_str(), Value::Array(l));
        }
        let widget = php::arr_mut(&mut element, "widget");
        widget.insert(
            "status_messages",
            Value::Array(arr(&[
                ("#theme", Value::str("status_messages")),
                ("#message_list", Value::Array(list)),
                (
                    "#status_headings",
                    Value::Array(arr(&[
                        ("status", tr("Status message", &[])),
                        ("error", tr("Error message", &[])),
                        ("warning", tr("Warning message", &[])),
                    ])),
                ),
                ("#weight", Value::Int(-1)),
            ])),
        );
    }
    let element = rupal_render::Element::from_php(&element)
        .map_err(|e| PageError::Setup(format!("ajax widget: {e}")))?;
    let mut response = rupal_render::ajax::AjaxResponse::new();
    response.add_insert_element(rupal_render::ajax::InsertMethod::ReplaceWith, None, element);
    let old = php::str_of(&built, "#build_id_old");
    let new = php::str_of(&built, "#build_id");
    if built.contains_key("#build_id_old") && old != new {
        response.add_command(
            rupal_render::ajax::AjaxCommand::UpdateBuildId { old, new },
            true,
        );
    }
    Ok(rupal_page::ControllerResponse::Ajax(Box::new(response)))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn refused_upload_message_lists_the_violations() {
        let state = ImageWidgetState {
            refused_upload: Some("a<b>.png".into()),
            upload_errors: vec!["The file is too big.".into()],
            ..ImageWidgetState::default()
        };
        assert_eq!(
            upload_error_message(&state).unwrap(),
            "The specified file <em class=\"placeholder\">a&lt;b&gt;.png</em> could not be uploaded.<div class=\"item-list\"><ul><li>The file is too big.</li></ul></div>"
        );
        assert!(upload_error_message(&ImageWidgetState::default()).is_none());
    }

    #[test]
    fn status_messages_go_inside_the_ajax_wrapper() {
        let mut widget = arr(&[(
            "before",
            Value::Array(arr(&[(
                "#markup",
                Value::str("<div id=\"ajax-wrapper--x\"><details>rest"),
            )])),
        )]);
        add_status_messages(&mut widget, Vec::new());
        assert!(!widget.contains_key("status_messages"));
        add_status_messages(
            &mut widget,
            vec![("error".into(), vec![Value::str("Refused")])],
        );
        assert_eq!(
            php::str_of(&php::arr(&widget, "wrapper_open"), "#markup"),
            "<div id=\"ajax-wrapper--x\">"
        );
        assert_eq!(
            php::str_of(&php::arr(&widget, "before"), "#markup"),
            "<details>rest"
        );
        let messages = php::arr(&widget, "status_messages");
        assert_eq!(php::str_of(&messages, "#theme"), "status_messages");
        assert_eq!(
            php::arr(&php::arr(&messages, "#message_list"), "error").len(),
            1
        );
    }
}
