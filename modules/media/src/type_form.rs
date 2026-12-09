//! `MediaTypeForm` (`entity.media_type.add_form`, `/admin/structure/media/add`,
//! and `entity.media_type.edit_form`): the
//! media type's name, description and source plugin, the source plugin's
//! configuration (`MediaSourceBase::buildConfigurationForm()`), the field
//! mapping of its metadata attributes, the publishing options and the
//! language settings.
//!
//! Choosing the source rebuilds the form: with JavaScript through the
//! select's `#ajax` callback (`ajaxHandlerData()`: the `#source-dependent`
//! container of the rebuilt form replaces the old one), without it through
//! "Save", a `button` until the type has a source (the chosen source is
//! kept in the form state of the cached form, PHP's entity of the form
//! object).
//!
//! Saving (`submitForm()` + `save()`): the source field's storage when the
//! source configuration names none (`createSourceFieldStorage()`: the field
//! name `field_media_<plugin>` with a `_N` suffix while it exists), the
//! media type, the source field (`createSourceField()`) and the form and
//! view displays (`prepareFormDisplay()`, `prepareViewDisplay()`), the
//! messages and the `media` log row, the `status` base field override of an
//! unpublished default; then media_library's `mediaTypeFormSubmit()` (the
//! `media_library` form and view displays of a new type) when that module
//! is enabled. The language element saves the bundle's content language
//! settings (and content_translation's "Enable translation") on the edit
//! form only: PHP's add form does not run that submit handler (compared
//! with a PHP `demo_umami` site, `parity/journeys/locale-media`).

use std::sync::Arc;

use async_trait::async_trait;
use rupal_field::crud::{self, DisplayContext, DisplaySpec};
use rupal_field::entity_view::FieldDisplayDefault;
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::{self, text};
use rupal_page::config_entity::{self, LogContext};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

use crate::arr;

/// The collection route (the redirect after a save).
const COLLECTION: &str = "entity.media_type.collection";
/// The `#machine_name['exists']` callback.
const EXISTS: &str = "Drupal\\media\\Entity\\MediaType::load";
/// The `#ajax` callback of the source select.
pub const AJAX_CALLBACK: &str = "::ajaxHandlerData";
/// `MediaSourceInterface::METADATA_FIELD_EMPTY`.
const FIELD_EMPTY: &str = "_none";
/// The form state key of the source a new type got on a rebuild.
const STATE_SOURCE: &str = "rupal_media_type_source";

/// A media source plugin (`#[MediaSource]` of the core sources).
#[derive(Debug)]
pub struct SourcePlugin {
    /// The plugin ID.
    pub id: &'static str,
    /// `label`.
    pub label: &'static str,
    /// `allowed_field_types[0]`.
    pub field_type: &'static str,
    /// `getMetadataAttributes()`.
    pub attributes: &'static [(&'static str, &'static str)],
    /// The `file_extensions` setting of `createSourceField()` (`File` and
    /// its subclasses; `Image` resets the settings to the field type's).
    pub file_extensions: Option<&'static str>,
    /// The formatter of `prepareViewDisplay()` (`None`: the field type's
    /// default).
    pub formatter: Option<&'static str>,
}

const FILE_ATTRIBUTES: &[(&str, &str)] = &[
    ("name", "Name"),
    ("mimetype", "MIME type"),
    ("filesize", "File size"),
];

/// The core media sources in `getDefinitions()` order (PHP's plugin
/// discovery order on the reference site).
pub const SOURCES: &[SourcePlugin] = &[
    SourcePlugin {
        id: "oembed:video",
        label: "Remote video",
        field_type: "string",
        attributes: &[
            ("type", "Resource type"),
            ("title", "Resource title"),
            ("author_name", "Author/owner name"),
            ("author_url", "Author/owner URL"),
            ("provider_name", "Provider name"),
            ("provider_url", "Provider URL"),
            ("cache_age", "Suggested cache lifetime"),
            ("default_name", "Media item default name"),
            ("thumbnail_uri", "Thumbnail local URI"),
            ("thumbnail_width", "Thumbnail width"),
            ("thumbnail_height", "Thumbnail height"),
            ("url", "Resource source URL"),
            ("width", "Resource width"),
            ("height", "Resource height"),
            ("html", "Resource HTML representation"),
        ],
        file_extensions: None,
        formatter: Some("oembed"),
    },
    SourcePlugin {
        id: "video_file",
        label: "Video file",
        field_type: "file",
        attributes: FILE_ATTRIBUTES,
        file_extensions: Some("mp4"),
        formatter: Some("file_video"),
    },
    SourcePlugin {
        id: "file",
        label: "File",
        field_type: "file",
        attributes: FILE_ATTRIBUTES,
        file_extensions: Some("txt doc docx pdf"),
        formatter: None,
    },
    SourcePlugin {
        id: "image",
        label: "Image",
        field_type: "image",
        attributes: &[
            ("name", "Name"),
            ("mimetype", "MIME type"),
            ("filesize", "File size"),
            ("width", "Width"),
            ("height", "Height"),
        ],
        file_extensions: None,
        formatter: None,
    },
    SourcePlugin {
        id: "audio_file",
        label: "Audio file",
        field_type: "file",
        attributes: FILE_ATTRIBUTES,
        file_extensions: Some("mp3 wav aac"),
        formatter: Some("file_audio"),
    },
];

/// The providers of the `oembed:video` derivative (`OEmbedDeriver`).
const VIDEO_PROVIDERS: &[&str] = &["YouTube", "Vimeo"];

/// The source plugin of an ID.
#[must_use]
pub fn source_plugin(id: &str) -> Option<&'static SourcePlugin> {
    SOURCES.iter().find(|s| s.id == id)
}

fn el(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

fn list_of(items: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

/// What the form reads of the site.
#[derive(Debug, Clone)]
pub struct MediaTypeEnv {
    /// The media field storages: (field name, field type).
    pub storages: Vec<(String, String)>,
    /// The configurable fields of every media bundle: (bundle, field name,
    /// label); and the base field overrides (bundle, field, label).
    pub bundle_fields: Vec<(String, String, String)>,
    /// The configurable languages (ID, name, locked), `STATE_ALL` order.
    pub languages: Vec<(String, String, bool)>,
    /// The default language's name.
    pub default_language: String,
    /// The language module is enabled.
    pub language: bool,
    /// content_translation is enabled and the user may administer it.
    pub content_translation: bool,
    /// media_library is enabled.
    pub media_library: bool,
    /// The stored content language settings of the bundle.
    pub content_settings: Option<PhpArray>,
    /// `media.settings:iframe_domain` is not a secure domain (the oEmbed
    /// warning).
    pub insecure_iframe: bool,
    /// The absolute URL of `media.settings`.
    pub media_settings_url: String,
    /// The URL of the languages list.
    pub languages_url: String,
    /// The `medium` image style exists.
    pub medium_style: bool,
    /// The `large` image style exists.
    pub large_style: bool,
    /// The registered stream wrapper schemes.
    pub schemes: Vec<String>,
    /// The `field_ui.settings:field_prefix`.
    pub field_prefix: String,
    /// The site's default langcode (new config).
    pub langcode: String,
}

/// `MediaTypeForm`.
#[derive(Debug, Clone)]
pub struct MediaTypeForm {
    /// The type's values (empty for a new type).
    pub values: PhpArray,
    /// A new type.
    pub is_new: bool,
    /// The site.
    pub env: MediaTypeEnv,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
    /// The log context of the request.
    pub log: LogContext,
}

impl MediaTypeForm {
    fn id(&self) -> String {
        text(self.values.get("id"))
    }

    /// The source of the type: the stored one, or the one a new type got
    /// on a rebuild.
    fn source(&self, state: &FormState) -> Option<&'static SourcePlugin> {
        let id = if self.is_new {
            state.get(STATE_SOURCE).map(php::to_str).unwrap_or_default()
        } else {
            text(self.values.get("source"))
        };
        source_plugin(&id)
    }

    fn source_configuration(&self) -> PhpArray {
        php::arr(&self.values, "source_configuration")
    }

    /// `getSourceFieldOptions()`: the media field storages of an allowed
    /// type (label: the storage ID).
    fn source_field_options(&self, source: &SourcePlugin) -> PhpArray {
        let mut options = PhpArray::new();
        for (name, field_type) in &self.env.storages {
            if field_type == source.field_type {
                options.insert(name.as_str(), Value::str(&format!("media.{name}")));
            }
        }
        options
    }

    fn label_of_field(&self, bundle: &str, field: &str) -> Option<String> {
        self.env
            .bundle_fields
            .iter()
            .find(|(b, f, _)| b == bundle && f == field)
            .map(|(_, _, l)| l.clone())
    }

    fn build_source_configuration(&self, source: &SourcePlugin) -> PhpArray {
        let config = self.source_configuration();
        let mut fieldset = arr(&[
            ("#type", Value::str("fieldset")),
            ("#title", t("Media source configuration", &[])),
            ("#tree", Value::Bool(true)),
        ]);
        if source.id.starts_with("oembed:") && self.env.insecure_iframe {
            // array_unshift(): the warning comes first (key 0).
            fieldset.insert(
                0,
                el(&[(
                    "#markup",
                    Value::str(&format!(
                        "<p>{}</p>",
                        php::to_str(&t(
                            "It is potentially insecure to display oEmbed content in a frame that is served from the same domain as your main Drupal site, as this may allow execution of third-party code. <a href=\":url\">You can specify a different domain for serving oEmbed content in the Media settings</a>.",
                            &[(":url", Value::str(&self.env.media_settings_url))],
                        ))
                    )),
                )]),
            );
        }
        let options = self.source_field_options(source);
        let has_options = !options.is_empty();
        fieldset.insert(
            "source_field",
            el(&[
                ("#type", Value::str("select")),
                ("#title", t("Field with source information", &[])),
                (
                    "#default_value",
                    Value::str(&text(config.get("source_field"))),
                ),
                ("#empty_option", t("- Create -", &[])),
                ("#options", Value::Array(options)),
                (
                    "#description",
                    t(
                        "Select the field that will store essential information about the media item. If \"Create\" is selected a new field will be automatically created.",
                        &[],
                    ),
                ),
            ]),
        );
        if self.is_new && !has_options {
            if let Some(Value::Array(f)) = fieldset.get_mut("source_field") {
                f.insert("#access", Value::Bool(false));
            }
            let label = rupal_entity::field_type::field_type(source.field_type)
                .map_or(source.field_type, |f| f.label);
            fieldset.insert(
                "source_field_message",
                el(&[(
                    "#markup",
                    t(
                        "%field_type field will be automatically created on this type to store the essential information about the media item.",
                        &[("%field_type", Value::str(label))],
                    ),
                )]),
            );
        } else if !self.is_new {
            if let Some(Value::Array(f)) = fieldset.get_mut("source_field") {
                f.insert("#access", Value::Bool(false));
            }
            let field = text(config.get("source_field"));
            let label = self
                .label_of_field(&self.id(), &field)
                .unwrap_or_else(|| field.clone());
            fieldset.insert(
                "source_field_message",
                el(&[(
                    "#markup",
                    t(
                        "%field_name field is used to store the essential information about the media item.",
                        &[("%field_name", Value::str(&label))],
                    ),
                )]),
            );
        }
        if source.id.starts_with("oembed:") {
            let directory = config
                .get("thumbnails_directory")
                .map(php::to_str)
                .unwrap_or_else(|| "public://oembed_thumbnails/[date:custom:Y-m]".into());
            fieldset.insert(
                "thumbnails_directory",
                el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Thumbnails location", &[])),
                    ("#default_value", Value::str(&directory)),
                    (
                        "#description",
                        t(
                            "Thumbnails will be fetched from the provider for local usage. This is the URI of the directory where they will be placed.",
                            &[],
                        ),
                    ),
                    ("#required", Value::Bool(true)),
                ]),
            );
            let mut providers = PhpArray::new();
            for p in VIDEO_PROVIDERS {
                providers.insert(*p, Value::str(p));
            }
            let mut default = PhpArray::new();
            if let Some(Value::Array(p)) = config.get("providers") {
                for (_, v) in p.iter() {
                    default.push(v.clone());
                }
            }
            fieldset.insert(
                "providers",
                el(&[
                    ("#type", Value::str("checkboxes")),
                    ("#title", t("Allowed providers", &[])),
                    ("#default_value", Value::Array(default)),
                    ("#options", Value::Array(providers)),
                    (
                        "#description",
                        t(
                            "Optionally select the allowed oEmbed providers for this media type. If left blank, all providers will be allowed.",
                            &[],
                        ),
                    ),
                ]),
            );
        }
        fieldset
    }

    /// The field map options: the bundle's fields that are not base fields
    /// (and `name`) without the source field, `natcasesort()`ed.
    fn field_map_options(&self, source_field: &str) -> PhpArray {
        let mut options: Vec<(String, String)> = vec![
            (
                FIELD_EMPTY.to_owned(),
                php::to_str(&t("- Skip field -", &[])),
            ),
            ("name".to_owned(), php::to_str(&t("Name", &[]))),
        ];
        let bundle = self.id();
        if !bundle.is_empty() {
            for (b, field, label) in &self.env.bundle_fields {
                if *b == bundle && field != source_field && field != "name" {
                    options.push((field.clone(), label.clone()));
                }
            }
        }
        options.sort_by(|a, b| natcase(&a.1, &b.1));
        let mut out = PhpArray::new();
        for (k, v) in options {
            out.insert(k.as_str(), Value::str(&v));
        }
        out
    }

    fn build_field_map(&self, source: Option<&SourcePlugin>) -> PhpArray {
        let mut fieldset = arr(&[
            ("#type", Value::str("fieldset")),
            ("#title", t("Field mapping", &[])),
            ("#tree", Value::Bool(true)),
        ]);
        fieldset.insert(
            "description",
            el(&[(
                "#markup",
                Value::str(&format!(
                    "<p>{}</p>",
                    php::to_str(&t(
                        "Media sources can provide metadata fields such as title, caption, size information, credits, etc. Media can automatically save this metadata information to entity fields, which can be configured below. Information will only be mapped if the entity field is empty.",
                        &[]
                    ))
                )),
            )]),
        );
        let Some(source) = source else {
            fieldset.insert("#access", Value::Bool(false));
            return fieldset;
        };
        let source_field = text(self.source_configuration().get("source_field"));
        let options = self.field_map_options(&source_field);
        let map = php::arr(&self.values, "field_map");
        for (name, label) in source.attributes {
            fieldset.insert(
                *name,
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", t(label, &[])),
                    ("#options", Value::Array(options.clone())),
                    (
                        "#default_value",
                        Value::str(
                            &map.get(*name)
                                .map(php::to_str)
                                .unwrap_or_else(|| FIELD_EMPTY.to_owned()),
                        ),
                    ),
                ]),
            );
        }
        fieldset
    }

    /// The `language_configuration` element (`LanguageConfiguration`) and
    /// content_translation's "Enable translation".
    fn build_language(&self) -> PhpArray {
        let settings = self.env.content_settings.clone().unwrap_or_default();
        let mut options = PhpArray::new();
        options.insert(
            "site_default",
            t(
                "Site's default language (@language)",
                &[("@language", Value::str(&self.env.default_language))],
            ),
        );
        options.insert(
            "current_interface",
            t("Interface text language selected for page", &[]),
        );
        options.insert("authors_default", t("Author's preferred language", &[]));
        for (id, name, locked) in &self.env.languages {
            options.insert(
                id.as_str(),
                if *locked {
                    t("- @name -", &[("@name", Value::str(name))])
                } else {
                    Value::str(name)
                },
            );
        }
        let mut element = arr(&[("#tree", Value::Bool(true))]);
        element.insert(
            "langcode",
            el(&[
                ("#type", Value::str("select")),
                ("#title", t("Default language", &[])),
                ("#options", Value::Array(options)),
                (
                    "#description",
                    t(
                        "Explanation of the language options is found on the <a href=\":languages_list_page\">languages list page</a>.",
                        &[(":languages_list_page", Value::str(&self.env.languages_url))],
                    ),
                ),
                (
                    "#default_value",
                    Value::str(
                        &settings
                            .get("default_langcode")
                            .map(php::to_str)
                            .unwrap_or_else(|| "site_default".into()),
                    ),
                ),
            ]),
        );
        element.insert(
            "language_alterable",
            el(&[
                ("#type", Value::str("checkbox")),
                (
                    "#title",
                    t("Show language selector on create and edit pages", &[]),
                ),
                (
                    "#default_value",
                    Value::Bool(php::truthy(&settings, "language_alterable")),
                ),
            ]),
        );
        if self.env.content_translation {
            element.insert(
                "content_translation",
                el(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t("Enable translation", &[])),
                    (
                        "#default_value",
                        Value::Bool(!self.is_new && translation_enabled(&settings)),
                    ),
                ]),
            );
        }
        element
    }

    fn source_field_name(&self, source: &SourcePlugin) -> String {
        source_field_name(source, &self.env.field_prefix, &self.env.storages)
    }
}

/// `getSourceFieldName()`: `<prefix>media_<plugin>` (`:` as `_`), with
/// `_N` while a storage of the name exists (32 characters at most).
fn source_field_name(source: &SourcePlugin, prefix: &str, storages: &[(String, String)]) -> String {
    let base = format!("{prefix}media_{}", source.id.replace(':', "_"));
    let max = 32;
    let mut tries = 0usize;
    loop {
        let mut id: String = base.chars().take(max).collect();
        if tries > 0 {
            let suffix = format!("_{tries}");
            id.push_str(&suffix);
            if id.len() > max {
                id = format!(
                    "{}{suffix}",
                    base.chars().take(max - suffix.len()).collect::<String>()
                );
            }
        }
        tries += 1;
        if !storages.iter().any(|(n, _)| *n == id) {
            return id;
        }
    }
}

/// `natcasesort()` of two labels (case-insensitive, digit runs as numbers).
fn natcase(a: &str, b: &str) -> std::cmp::Ordering {
    rupal_config::entity::strnatcasecmp(a.as_bytes(), b.as_bytes())
}

fn translation_enabled(settings: &PhpArray) -> bool {
    php::arr(
        &php::arr(settings, "third_party_settings"),
        "content_translation",
    )
    .get("enabled")
    .is_some_and(|v| !rupal_render::markup::php_empty(v))
}

#[async_trait]
impl FormInterface for MediaTypeForm {
    fn form_id(&self) -> String {
        if self.is_new {
            "media_type_add_form".into()
        } else {
            "media_type_edit_form".into()
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("media_type_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        // EntityForm::afterBuild() + buildEntity() on a rebuild: the chosen
        // source becomes the new type's.
        if self.is_new && state.rebuild {
            let chosen = state
                .get_value("source")
                .map(php::to_str)
                .unwrap_or_default();
            if source_plugin(&chosen).is_some() {
                state.set(STATE_SOURCE, Value::str(&chosen));
            }
        }
        let source = self.source(state);
        // The rebuilt form of a new type keeps the submitted name, machine
        // name and description (the entity of the form object).
        let mut v = self.values.clone();
        if self.is_new && state.rebuild {
            for key in ["label", "id", "description"] {
                if let Some(value) = state.get_value(key).cloned() {
                    v.insert(key, value);
                }
            }
        }
        let v = &v;
        if self.is_new {
            form.insert("#title", t("Add media type", &[]));
        }
        form.insert(
            "label",
            el(&[
                ("#title", t("Name", &[])),
                ("#type", Value::str("textfield")),
                ("#default_value", Value::str(&text(v.get("label")))),
                (
                    "#description",
                    t(
                        "The human-readable name for this media type, displayed on the <em>Media types</em> page.",
                        &[],
                    ),
                ),
                ("#required", Value::Bool(true)),
                ("#size", Value::Int(30)),
            ]),
        );
        form.insert(
            "id",
            el(&[
                ("#type", Value::str("machine_name")),
                ("#default_value", Value::str(&text(v.get("id")))),
                ("#maxlength", Value::Int(32)),
                ("#disabled", Value::Bool(!self.is_new)),
                ("#machine_name", el(&[("exists", Value::str(EXISTS))])),
                (
                    "#description",
                    t(
                        "Unique machine-readable name: lowercase letters, numbers, and underscores only.",
                        &[],
                    ),
                ),
            ]),
        );
        form.insert(
            "description",
            el(&[
                ("#title", t("Description", &[])),
                ("#type", Value::str("textarea")),
                ("#default_value", Value::str(&text(v.get("description")))),
                (
                    "#description",
                    t("Displays on the <em>Media types</em> page.", &[]),
                ),
            ]),
        );
        let mut options = PhpArray::new();
        for s in SOURCES {
            options.insert(s.id, t(s.label, &[]));
        }
        let mut dependent = arr(&[
            ("#type", Value::str("container")),
            ("#attributes", el(&[("id", Value::str("source-dependent"))])),
        ]);
        let source_description = if self.is_new {
            t(
                "Media source that is responsible for additional logic related to this media type.",
                &[],
            )
        } else {
            t(
                "<em>The media source cannot be changed after the media type is created.</em>",
                &[],
            )
        };
        dependent.insert(
            "source",
            el(&[
                ("#type", Value::str("select")),
                ("#title", t("Media source", &[])),
                (
                    "#default_value",
                    source.map_or(Value::Null, |s| Value::str(s.id)),
                ),
                ("#options", Value::Array(options)),
                ("#description", source_description),
                ("#ajax", el(&[("callback", Value::str(AJAX_CALLBACK))])),
                ("#required", Value::Bool(true)),
                ("#disabled", Value::Bool(!self.is_new)),
            ]),
        );
        if let Some(source) = source {
            dependent.insert(
                "source_configuration",
                Value::Array(self.build_source_configuration(source)),
            );
        }
        dependent.insert("field_map", Value::Array(self.build_field_map(source)));
        form.insert("source_dependent", Value::Array(dependent));
        form.insert(
            "additional_settings",
            el(&[("#type", Value::str("vertical_tabs"))]),
        );
        let mut workflow = arr(&[
            ("#type", Value::str("details")),
            ("#title", t("Publishing options", &[])),
            ("#group", Value::str("additional_settings")),
        ]);
        let status = if self.is_new {
            true
        } else {
            php::truthy(v, "status")
        };
        let mut defaults = PhpArray::new();
        for (key, on) in [
            ("status", status),
            ("new_revision", php::truthy(v, "new_revision")),
            (
                "queue_thumbnail_downloads",
                php::truthy(v, "queue_thumbnail_downloads"),
            ),
        ] {
            if on {
                defaults.insert(key, Value::str(key));
            }
        }
        let mut wf_options = PhpArray::new();
        wf_options.insert("status", t("Published", &[]));
        wf_options.insert("new_revision", t("Create new revision", &[]));
        wf_options.insert(
            "queue_thumbnail_downloads",
            t("Queue thumbnail downloads", &[]),
        );
        let mut checkboxes = arr(&[
            ("#type", Value::str("checkboxes")),
            ("#title", t("Default options", &[])),
            ("#default_value", Value::Array(defaults)),
            ("#options", Value::Array(wf_options)),
        ]);
        for (key, description) in [
            (
                "status",
                "Media will be automatically published when created.",
            ),
            (
                "new_revision",
                "Automatically create new revisions. Users with the \"Administer media\" permission will be able to override this option.",
            ),
            (
                "queue_thumbnail_downloads",
                "Download thumbnails via a queue. When using remote media sources, the thumbnail generation could be a slow process. Using a queue allows for this process to be handled in the background.",
            ),
        ] {
            checkboxes.insert(key, el(&[("#description", t(description, &[]))]));
        }
        workflow.insert("options", Value::Array(checkboxes));
        form.insert("workflow", Value::Array(workflow));
        if self.env.language {
            let mut language = arr(&[
                ("#type", Value::str("details")),
                ("#title", t("Language settings", &[])),
                ("#group", Value::str("additional_settings")),
            ]);
            language.insert(
                "language_configuration",
                Value::Array(self.build_language()),
            );
            form.insert("language", Value::Array(language));
        }
        // EntityForm::actions(): "Save" is a button until the type has a
        // source (the no-JavaScript rebuild).
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            el(&[
                (
                    "#type",
                    Value::str(if source.is_some() { "submit" } else { "button" }),
                ),
                ("#value", t("Save", &[])),
                ("#button_type", Value::str("primary")),
            ]),
        );
        if !self.is_new {
            let mut params = PhpArray::new();
            params.insert("media_type", Value::str(&self.id()));
            let url = rupal_routing::Url::from_route(
                "entity.media_type.delete_form",
                params,
                PhpArray::new(),
            );
            let mut classes = PhpArray::new();
            for c in ["button", "button--danger"] {
                classes.push(Value::str(c));
            }
            actions.insert(
                "delete",
                el(&[
                    ("#type", Value::str("link")),
                    ("#title", t("Delete", &[])),
                    ("#url", rupal_theme::values::url_value(&url)),
                    ("#attributes", el(&[("class", Value::Array(classes))])),
                ]),
            );
        }
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let Some(source) = self.source(state) else {
            return Ok(());
        };
        if source.id.starts_with("oembed:") {
            // OEmbed::validateConfigurationForm():
            // `StreamWrapperManager::isValidUri()`.
            let directory = state
                .get_value_at(&["source_configuration".into(), "thumbnails_directory".into()])
                .map(php::to_str)
                .unwrap_or_default();
            let valid = directory
                .split_once("://")
                .is_some_and(|(scheme, _)| self.env.schemes.iter().any(|s| s == scheme));
            if !valid {
                state.set_error_by_name(
                    "source_configuration][thumbnails_directory",
                    t(
                        "@path is not a valid path.",
                        &[("@path", Value::str(&directory))],
                    ),
                )?;
            }
        }
        if self.env.content_translation {
            // ContentTranslationEnableTranslationPerBundle::configElementValidate().
            let lang = state
                .get_value("language_configuration")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let langcode = lang.get("langcode").map(php::to_str).unwrap_or_default();
            let locked = self
                .env
                .languages
                .iter()
                .find(|(id, _, locked)| *id == langcode && *locked);
            if !php::truthy(&lang, "language_alterable")
                && php::truthy(&lang, "content_translation")
                && let Some((_, name, _)) = locked
            {
                state.set_error_by_name(
                    "",
                    t(
                        "\"Show language selector\" is not compatible with translating content that has default language: %choice. Either do not hide the language selector or pick a specific language.",
                        &[("%choice", Value::str(name))],
                    ),
                )?;
            }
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
        let Some(source) = self.source(state) else {
            return Err(rupal_form::FormError::Logic(
                "MediaTypeForm: no source".into(),
            ));
        };
        let mut values = self.values.clone();
        let id = if self.is_new {
            text(state.get_value("id"))
        } else {
            self.id()
        };
        // submitForm(): the field map without the skipped attributes.
        let mut field_map = PhpArray::new();
        if let Some(Value::Array(m)) = state.get_value("field_map") {
            for (k, v) in m.iter() {
                if php::to_str(v) != FIELD_EMPTY {
                    field_map.insert(k.clone(), v.clone());
                }
            }
        }
        let options = state
            .get_value("options")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let checked = |k: &str| options.get(k).is_some_and(|v| php::to_str(v) == k);
        values.insert("id", Value::str(&id));
        values.insert("label", Value::str(&text(state.get_value("label"))));
        values.insert(
            "description",
            Value::str(&text(state.get_value("description"))),
        );
        values.insert("source", Value::str(source.id));
        values.insert("status", Value::Bool(checked("status")));
        values.insert(
            "queue_thumbnail_downloads",
            Value::Bool(checked("queue_thumbnail_downloads")),
        );
        values.insert("new_revision", Value::Bool(checked("new_revision")));
        values.insert("field_map", Value::Array(field_map.clone()));
        // submitConfigurationForm(): the source configuration's keys from
        // the subform values; a new storage when no source field is set.
        let mut configuration = self.source_configuration();
        let submitted = state
            .get_value("source_configuration")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if self.is_new {
            configuration.insert(
                "source_field",
                Value::str(&text(submitted.get("source_field"))),
            );
        }
        if source.id.starts_with("oembed:") {
            configuration.insert(
                "thumbnails_directory",
                Value::str(&text(submitted.get("thumbnails_directory"))),
            );
            let mut providers = PhpArray::new();
            if let Some(Value::Array(p)) = submitted.get("providers") {
                for (_, v) in p.iter() {
                    if !rupal_render::markup::php_empty(v) {
                        providers.push(v.clone());
                    }
                }
            }
            configuration.insert("providers", Value::Array(providers));
        }
        if text(configuration.get("source_field")).is_empty() {
            let name = self.source_field_name(source);
            let storage =
                crud::new_field_storage("media", &name, source.field_type, &PhpArray::new(), 1)
                    .map_err(|e| db(e.to_string()))?;
            crud::create_field_storage(&self.conn, storage, &self.env.langcode)
                .await
                .map_err(|e| db(e.to_string()))?;
            configuration.insert("source_field", Value::str(&name));
        }
        values.insert("source_configuration", Value::Array(configuration.clone()));
        if !values.contains_key("dependencies") {
            values.insert("dependencies", Value::Array(PhpArray::new()));
        }
        let langcode = if self.is_new {
            self.env.langcode.clone()
        } else {
            text(values.get("langcode"))
        };
        // save(): the type.
        let saved = config_entity::save(&self.conn, "media_type", values, &langcode, self.is_new)
            .await
            .map_err(db)?;
        let label = text(saved.get("label"));
        let source_field = text(configuration.get("source_field"));
        // The source field of the bundle (`getSourceFieldDefinition()` is
        // NULL): `createSourceField()`, then the displays.
        let field_name = format!("field.field.media.{id}.{source_field}");
        if crud::read_config(&self.conn, &field_name)
            .await
            .map_err(|e| db(e.to_string()))?
            .is_none()
        {
            self.create_source_field(source, &id, &source_field, &field_map)
                .await?;
        }
        if self.is_new {
            ctx.messenger.add_message(
                t(
                    "The media type %name has been added.",
                    &[("%name", Value::str(&label))],
                ),
                "status",
            );
            self.log
                .log(
                    &self.conn,
                    rupal_logger::RfcLogLevel::Notice,
                    "media",
                    "Added media type %name.",
                    &[("%name", label.clone())],
                    "",
                )
                .await;
        } else {
            ctx.messenger.add_message(
                t(
                    "The media type %name has been updated.",
                    &[("%name", Value::str(&label))],
                ),
                "status",
            );
        }
        // The `status` base field's default of the bundle.
        let published = checked("status");
        let override_name = format!("core.base_field_override.media.{id}.status");
        let existing = crud::read_config(&self.conn, &override_name)
            .await
            .map_err(|e| db(e.to_string()))?;
        let current = existing
            .as_ref()
            .and_then(|o| php::arr(o, "default_value").get(0).cloned())
            .and_then(|d| d.as_array().and_then(|a| a.get("value")).cloned())
            .is_none_or(|v| !rupal_render::markup::php_empty(&v));
        if current != published {
            self.save_status_override(&id, existing, published).await?;
        }
        state.set_redirect(COLLECTION, PhpArray::new());
        if self.is_new {
            if self.env.media_library {
                self.media_library_displays(source, &id, &source_field, &field_map, &label, ctx)
                    .await?;
            }
        } else if self.env.language {
            self.save_language_settings(&id, state).await?;
        }
        crud::invalidate(
            &self.conn,
            &["entity_bundles", "entity_field_info", "views_data"],
        )
        .await
        .map_err(|e| db(e.to_string()))?;
        Ok(())
    }
}

impl MediaTypeForm {
    fn display_spec(
        &self,
        context: DisplayContext,
        bundle: &str,
        mode: &str,
        fields: Vec<(String, String)>,
    ) -> DisplaySpec {
        let base_fields = match context {
            DisplayContext::Form => crate::media_form::base_field_form_options(),
            DisplayContext::View => {
                let mut fields: Vec<FieldDisplayDefault> = ["uid", "thumbnail", "created"]
                    .into_iter()
                    .filter_map(|name| {
                        crate::view::base_display_options(name).map(|options| FieldDisplayDefault {
                            name: name.to_owned(),
                            configurable: true,
                            options,
                        })
                    })
                    .collect();
                // `name` (configurable, `'region' => 'hidden'`) and the
                // language module's `langcode`: hidden in a new display.
                for (name, configurable) in [("name", true), ("langcode", false)] {
                    fields.push(FieldDisplayDefault {
                        name: name.into(),
                        configurable,
                        options: arr(&[("region", Value::str("hidden"))]),
                    });
                }
                fields
            }
        };
        let kind = match context {
            DisplayContext::Form => "form",
            DisplayContext::View => "view",
        };
        DisplaySpec {
            context,
            entity_type: "media".into(),
            bundle: bundle.into(),
            mode: mode.into(),
            base_fields,
            extra: Vec::new(),
            config_fields: fields,
            bundle_config: format!("media.type.{bundle}").as_str().into(),
            langcode: self.env.langcode.clone(),
            mode_config: (mode != "default")
                .then(|| format!("core.entity_{kind}_mode.media.{mode}")),
        }
    }

    /// `createSourceField()` + `save()` and the default form and view
    /// displays (`prepareFormDisplay()`, `prepareViewDisplay()`).
    async fn create_source_field(
        &self,
        source: &SourcePlugin,
        bundle: &str,
        field: &str,
        _field_map: &PhpArray,
    ) -> rupal_form::Result<()> {
        let db = |e: String| rupal_form::FormError::Database(e);
        let label = if source.id.starts_with("oembed:") {
            php::to_str(&t("@type URL", &[("@type", Value::str(source.label))]))
        } else {
            source.label.to_owned()
        };
        let mut values = crud::new_field(
            "media",
            bundle,
            field,
            source.field_type,
            &label,
            &format!("media.type.{bundle}").as_str().into(),
        )
        .map_err(|e| db(e.to_string()))?;
        values.insert("required", Value::Bool(true));
        // `FieldConfigBase::$translatable` defaults to TRUE.
        values.insert("translatable", Value::Bool(true));
        // `->set('settings', ['file_extensions' => ...])` of the file
        // sources, completed with the defaults on save.
        let mut submitted = PhpArray::new();
        if let Some(extensions) = source.file_extensions {
            submitted.insert("file_extensions", Value::str(extensions));
        }
        let mut settings = crud::field_settings(source.field_type, &submitted);
        if matches!(source.field_type, "file" | "image") {
            // field_field_config_presave(): the selection handler of the
            // target type.
            let handler = php::str_of(&settings, "handler");
            if handler.is_empty() || handler == "default" {
                settings.insert("handler", Value::str("default:file"));
            }
        }
        values.insert("settings", Value::Array(settings));
        crud::create_field(&self.conn, values, &self.env.langcode)
            .await
            .map_err(|e| db(e.to_string()))?;
        let fields = vec![(field.to_owned(), source.field_type.to_owned())];
        // The form display: the source field after `name`.
        let mut form = crud::EntityDisplay::load(
            &self.conn,
            self.display_spec(DisplayContext::Form, bundle, "default", fields.clone()),
        )
        .await
        .map_err(|e| db(e.to_string()))?;
        self.prepare_form_display(source, &mut form, field);
        form.save(&self.conn).await.map_err(|e| db(e.to_string()))?;
        // The view display: every default component removed, then the
        // source field.
        let mut view = crud::EntityDisplay::load(
            &self.conn,
            self.display_spec(DisplayContext::View, bundle, "default", fields),
        )
        .await
        .map_err(|e| db(e.to_string()))?;
        let names: Vec<String> = view
            .content()
            .iter()
            .map(|(k, _)| php::key_str(k))
            .collect();
        for name in names {
            view.remove_component(&name);
        }
        let mut options = arr(&[("label", Value::str("visually_hidden"))]);
        if let Some(formatter) = source.formatter {
            options.insert("type", Value::str(formatter));
        }
        if source.id == "image" {
            view.set_component(field, options);
            let mut component = view.component(field).cloned().unwrap_or_default();
            let mut settings = php::arr(&component, "settings");
            settings.insert("image_link", Value::str(""));
            settings.insert(
                "image_style",
                Value::str(if self.env.large_style { "large" } else { "" }),
            );
            component.insert("settings", Value::Array(settings));
            view.set_component(field, component);
        } else {
            view.set_component(field, options);
        }
        view.save(&self.conn).await.map_err(|e| db(e.to_string()))?;
        Ok(())
    }

    /// `prepareFormDisplay()`: the source field 5 below `name` (else at
    /// -50); oEmbed: the `oembed_textfield` widget and no `name`.
    fn prepare_form_display(
        &self,
        source: &SourcePlugin,
        display: &mut crud::EntityDisplay,
        field: &str,
    ) {
        let weight = display
            .component("name")
            .and_then(|c| c.get("weight").and_then(Value::as_int))
            .map_or(-50, |w| w + 5);
        display.set_component(field, arr(&[("weight", Value::Int(weight))]));
        if source.id.starts_with("oembed:") {
            display.set_component(
                field,
                arr(&[
                    ("type", Value::str("oembed_textfield")),
                    ("weight", Value::Int(weight)),
                ]),
            );
            display.remove_component("name");
        }
    }

    /// `MediaLibraryDisplayManager::configureFormDisplay()` and
    /// `configureViewDisplay()` of a new type, and the message.
    async fn media_library_displays(
        &self,
        source: &SourcePlugin,
        bundle: &str,
        field: &str,
        field_map: &PhpArray,
        label: &str,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let db = |e: String| rupal_form::FormError::Database(e);
        let fields = vec![(field.to_owned(), source.field_type.to_owned())];
        let mut created = false;
        let mut form = crud::EntityDisplay::load(
            &self.conn,
            self.display_spec(
                DisplayContext::Form,
                bundle,
                "media_library",
                fields.clone(),
            ),
        )
        .await
        .map_err(|e| db(e.to_string()))?;
        if form.is_new() {
            let names: Vec<String> = form
                .content()
                .iter()
                .map(|(k, _)| php::key_str(k))
                .collect();
            for name in names {
                form.remove_component(&name);
            }
            if !field_map.iter().any(|(_, v)| php::to_str(v) == "name") {
                form.set_component(
                    "name",
                    arr(&[
                        ("type", Value::str("string_textfield")),
                        ("settings", el(&[("size", Value::Int(60))])),
                    ]),
                );
            }
            if source.field_type == "image" {
                self.prepare_form_display(source, &mut form, field);
            }
            form.save(&self.conn).await.map_err(|e| db(e.to_string()))?;
            created = true;
        }
        let mut view = crud::EntityDisplay::load(
            &self.conn,
            self.display_spec(DisplayContext::View, bundle, "media_library", fields),
        )
        .await
        .map_err(|e| db(e.to_string()))?;
        if view.is_new() {
            let names: Vec<String> = view
                .content()
                .iter()
                .map(|(k, _)| php::key_str(k))
                .collect();
            for name in names {
                view.remove_component(&name);
            }
            view.set_component(
                "thumbnail",
                arr(&[
                    ("type", Value::str("image")),
                    ("label", Value::str("hidden")),
                    (
                        "settings",
                        el(&[
                            (
                                "image_style",
                                Value::str(if self.env.medium_style {
                                    "medium"
                                } else {
                                    "media_library"
                                }),
                            ),
                            ("image_link", Value::str("")),
                        ]),
                    ),
                ]),
            );
            view.save(&self.conn).await.map_err(|e| db(e.to_string()))?;
            created = true;
        }
        if created {
            ctx.messenger.add_message(
                t(
                    "Media Library form and view displays have been created for the %type media type.",
                    &[("%type", Value::str(label))],
                ),
                "status",
            );
        }
        Ok(())
    }

    /// `BaseFieldDefinition::getConfig($bundle)->setDefaultValue()->save()`
    /// of `status`.
    async fn save_status_override(
        &self,
        bundle: &str,
        existing: Option<PhpArray>,
        published: bool,
    ) -> rupal_form::Result<()> {
        let is_new = existing.is_none();
        let mut values = existing.unwrap_or_else(|| {
            arr(&[
                (
                    "dependencies",
                    el(&[("config", list_of(&[&format!("media.type.{bundle}")]))]),
                ),
                ("id", Value::str(&format!("media.{bundle}.status"))),
                ("field_name", Value::str("status")),
                ("entity_type", Value::str("media")),
                ("bundle", Value::str(bundle)),
                ("label", Value::str("Published")),
                ("description", Value::str("")),
                ("required", Value::Bool(false)),
                ("translatable", Value::Bool(true)),
                ("default_value", Value::Array(PhpArray::new())),
                ("default_value_callback", Value::str("")),
                (
                    "settings",
                    el(&[
                        ("on_label", Value::str("On")),
                        ("off_label", Value::str("Off")),
                    ]),
                ),
                ("field_type", Value::str("boolean")),
            ])
        });
        let mut item = PhpArray::new();
        item.insert("value", Value::Int(i64::from(published)));
        let mut default = PhpArray::new();
        default.push(Value::Array(item));
        values.insert("default_value", Value::Array(default));
        crud::save_config_entity(
            &self.conn,
            "base_field_override",
            values,
            &self.env.langcode,
            is_new,
        )
        .await
        .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
        Ok(())
    }

    /// `LanguageConfiguration::submit()` (`ContentLanguageSettings` of the
    /// bundle) and content_translation's `configElementSubmit()`.
    async fn save_language_settings(
        &self,
        bundle: &str,
        state: &FormState,
    ) -> rupal_form::Result<()> {
        let lang = state
            .get_value("language_configuration")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let is_new = self.env.content_settings.is_none();
        let mut values = self.env.content_settings.clone().unwrap_or_else(|| {
            arr(&[
                ("id", Value::str(&format!("media.{bundle}"))),
                ("target_entity_type_id", Value::str("media")),
                ("target_bundle", Value::str(bundle)),
            ])
        });
        values.insert("default_langcode", Value::str(&text(lang.get("langcode"))));
        values.insert(
            "language_alterable",
            Value::Bool(php::truthy(&lang, "language_alterable")),
        );
        if self.env.content_translation {
            let enabled = php::truthy(&lang, "content_translation");
            let stored = translation_enabled(&values);
            if enabled != stored {
                let mut third = php::arr(&values, "third_party_settings");
                let mut ct = php::arr(&third, "content_translation");
                ct.insert("enabled", Value::Bool(enabled));
                third.insert("content_translation", Value::Array(ct));
                values.insert("third_party_settings", Value::Array(third));
            }
        }
        // ContentLanguageSettings::calculateDependencies(): the bundle and
        // the modules of the third party settings.
        let mut deps = arr(&[("config", list_of(&[&format!("media.type.{bundle}")]))]);
        let third = php::arr(&values, "third_party_settings");
        let modules: Vec<String> = third.iter().map(|(k, _)| php::key_str(k)).collect();
        if !modules.is_empty() {
            let refs: Vec<&str> = modules.iter().map(String::as_str).collect();
            deps.insert("module", list_of(&refs));
        }
        values.insert("dependencies", Value::Array(deps));
        let langcode = if is_new {
            self.env.langcode.clone()
        } else {
            text(values.get("langcode"))
        };
        let name = format!("language.content_settings.media.{bundle}");
        let saved = values.clone();
        config_entity::save(
            &self.conn,
            "language_content_settings",
            values,
            &langcode,
            is_new,
        )
        .await
        .map_err(rupal_form::FormError::Database)?;
        // ContentTranslationHooks::languageContentSettingsInsert()/Update():
        // the metadata columns of media.
        rupal_field::content_translation::settings_saved(
            &self.conn,
            &name,
            self.env.content_settings.as_ref(),
            &saved,
        )
        .await
        .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
        Ok(())
    }
}

/// The site facts of the form.
async fn env_of(
    ctx: &PageContext,
    request: &ControllerRequest,
    bundle: Option<&str>,
) -> Result<MediaTypeEnv, PageError> {
    let conn = &request.services.conn;
    let mut storages = Vec::new();
    let mut bundle_fields = Vec::new();
    for (name, data) in ctx.config.objects.iter() {
        if name.starts_with("field.storage.media.") {
            storages.push((text(data.get("field_name")), text(data.get("type"))));
        } else if let Some(rest) = name
            .strip_prefix("field.field.media.")
            .or_else(|| name.strip_prefix("core.base_field_override.media."))
            && let Some((b, _)) = rest.split_once('.')
        {
            bundle_fields.push((
                b.to_owned(),
                text(data.get("field_name")),
                text(data.get("label")),
            ));
        }
    }
    storages.sort();
    let list = rupal_module_language_list(ctx);
    let language = ctx.module_exists("language");
    let content_settings = match bundle {
        Some(b) => {
            admin_list::config_object(conn, &format!("language.content_settings.media.{b}")).await?
        }
        None => None,
    };
    let iframe_domain = ctx
        .config
        .string("media.settings", &["iframe_domain"])
        .unwrap_or_default();
    let host = rupal_page::form::http_host(ctx);
    // IFrameUrlHelper::isSecure(): a domain whose host is not the site's.
    let insecure_iframe = url_host(&iframe_domain).is_none_or(|h| h.eq_ignore_ascii_case(host));
    let route = |name: &str, absolute: bool| -> String {
        let mut options = PhpArray::new();
        if absolute {
            options.insert("absolute", Value::Bool(true));
        }
        rupal_routing::UrlGenerator::new(
            &request.services.routes,
            ctx.request.language.url_context(host),
        )
        .to_string(&rupal_routing::Url::from_route(
            name,
            PhpArray::new(),
            options,
        ))
        .map(|g| g.url)
        .unwrap_or_default()
    };
    let settings = &request.services.settings;
    let mut schemes = vec!["public".to_owned(), "temporary".to_owned()];
    if settings
        .file_private_path
        .as_ref()
        .is_some_and(|p| !p.as_os_str().is_empty())
    {
        schemes.push("private".into());
    }
    if ctx.module_exists("locale") {
        schemes.push("translations".into());
    }
    schemes.push("assets".into());
    Ok(MediaTypeEnv {
        storages,
        bundle_fields,
        languages: list.0,
        default_language: list.1,
        language,
        content_translation: ctx.module_exists("content_translation")
            && ctx.account.has_permission("administer content translation"),
        media_library: ctx.module_exists("media_library"),
        content_settings,
        insecure_iframe,
        media_settings_url: route("media.settings", true),
        languages_url: route("entity.configurable_language.collection", false),
        medium_style: ctx.config.get("image.style.medium").is_some(),
        large_style: ctx.config.get("image.style.large").is_some(),
        schemes,
        field_prefix: ctx
            .config
            .string("field_ui.settings", &["field_prefix"])
            .unwrap_or_else(|| "field_".into()),
        langcode: ctx
            .config
            .string("system.site", &["default_langcode"])
            .unwrap_or_else(|| "en".into()),
    })
}

/// The host of an absolute URL.
fn url_host(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let end = rest.find(['/', '?', '#', ':']).unwrap_or(rest.len());
    Some(&rest[..end])
}

/// `getLanguages(STATE_ALL)`: (ID, name, locked) and the default
/// language's name.
fn rupal_module_language_list(ctx: &PageContext) -> (Vec<(String, String, bool)>, String) {
    let mut languages: Vec<(String, String, bool, i64)> = ctx
        .config
        .with_prefix("language.entity.")
        .map(|(_, v)| {
            (
                text(v.get("id")),
                text(v.get("label")),
                php::truthy(v, "locked"),
                v.get("weight").and_then(Value::as_int).unwrap_or(0),
            )
        })
        .collect();
    // LanguageManager::sort(): weight, then name.
    languages.sort_by(|a, b| a.3.cmp(&b.3).then_with(|| a.1.cmp(&b.1)));
    let default = ctx
        .config
        .string("system.site", &["default_langcode"])
        .unwrap_or_else(|| "en".into());
    let default_name = languages
        .iter()
        .find(|l| l.0 == default)
        .map_or_else(|| "English".to_owned(), |l| l.1.clone());
    (
        languages
            .into_iter()
            .map(|(i, n, l, _)| (i, n, l))
            .collect(),
        default_name,
    )
}

/// `ajaxHandlerData()`: the `#source-dependent` container of the rebuilt
/// form replaces the old one.
async fn ajax(form: &MediaTypeForm, fctx: FormContext) -> Result<ControllerResponse, PageError> {
    let mut builder = rupal_form::FormBuilder::new(fctx);
    let mut state = FormState::new();
    state
        .build_info
        .insert("args", Value::Array(PhpArray::new()));
    let built = builder
        .build_form_ajax(form, &mut state)
        .await
        .map_err(|e| match e {
            rupal_form::FormError::NotImplemented(m) => PageError::NotImplemented(m),
            other => PageError::Setup(format!("form: {other}")),
        })?;
    let built = match built {
        rupal_form::AjaxBuildResult::Ajax(b) => b,
        rupal_form::AjaxBuildResult::Build(rupal_form::BuildResult::Response(r)) => {
            return Ok(rupal_page::form::form_response(r));
        }
        rupal_form::AjaxBuildResult::Build(rupal_form::BuildResult::Form(_)) => {
            return Err(PageError::NotImplemented(
                "an ajax_form request that is not an AJAX submission of the media type form".into(),
            ));
        }
    };
    if rupal_form::ajax::triggering_callback(&state).as_deref() != Some(AJAX_CALLBACK) {
        return Err(PageError::NotImplemented(
            "an #ajax callback of the media type form other than ajaxHandlerData".into(),
        ));
    }
    let element = rupal_render::Element::from_php(&php::arr(&built, "source_dependent"))?;
    let mut response = rupal_render::ajax::AjaxResponse::new();
    let old = php::str_of(&built, "#build_id_old");
    let new = php::str_of(&built, "#build_id");
    if built.contains_key("#build_id_old") && old != new {
        response.add_command(
            rupal_render::ajax::AjaxCommand::UpdateBuildId { old, new },
            true,
        );
    }
    response.add_insert_element(
        rupal_render::ajax::InsertMethod::ReplaceWith,
        Some("#source-dependent"),
        element,
    );
    Ok(ControllerResponse::Ajax(Box::new(response)))
}

async fn form_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    is_new: bool,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let (values, bundle) = if is_new {
        (PhpArray::new(), None)
    } else {
        let id = ctx
            .request
            .raw_parameter("media_type")
            .ok_or(PageError::NotFound)?
            .to_owned();
        let values = admin_list::config_object(conn, &format!("media.type.{id}"))
            .await?
            .ok_or(PageError::NotFound)?;
        if source_plugin(&text(values.get("source"))).is_none() {
            return Err(PageError::NotImplemented(format!(
                "the media source plugin {}",
                text(values.get("source"))
            )));
        }
        (values, Some(id))
    };
    let env = env_of(ctx, request, bundle.as_deref()).await?;
    let form = MediaTypeForm {
        values,
        is_new,
        env,
        conn: Arc::clone(conn),
        log: LogContext::of(ctx, request),
    };
    let existing: Vec<String> = ctx
        .config
        .with_prefix("media.type.")
        .map(|(k, _)| k.trim_start_matches("media.type.").to_owned())
        .collect();
    let mut fctx = rupal_page::form::form_context(ctx, request);
    let mut callbacks = (*fctx.callbacks).clone();
    callbacks.exists(EXISTS, move |v| existing.iter().any(|e| e == v));
    fctx.callbacks = Arc::new(callbacks);
    // The form cache: a rebuilt form keeps the chosen source for its next
    // submission (`#ajax` forms are cached, `processAjaxForm()`).
    fctx.cache = Some(rupal_page::form::form_cache(&request.services));
    if rupal_form::ajax::is_ajax_form_request(&fctx.request) {
        return ajax(&form, fctx).await;
    }
    rupal_page::form::run_form(&form, fctx).await
}

rupal_page::request_controller!(
    /// `entity_form.media_type.add` (`entity.media_type.add_form`).
    MediaTypeAddController,
    "entity_form.media_type.add",
    |ctx, request| { form_page(ctx, request, true).await }
);

rupal_page::request_controller!(
    /// `entity_form.media_type.edit` (`entity.media_type.edit_form`).
    MediaTypeEditController,
    "entity_form.media_type.edit",
    |ctx, request| { form_page(ctx, request, false).await }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_field_names_like_php() {
        let storages = |names: &[&str]| -> Vec<(String, String)> {
            names
                .iter()
                .map(|s| ((*s).to_owned(), "image".to_owned()))
                .collect()
        };
        let image = source_plugin("image").unwrap();
        let video = source_plugin("oembed:video").unwrap();
        assert_eq!(
            source_field_name(image, "field_", &storages(&[])),
            "field_media_image"
        );
        assert_eq!(
            source_field_name(image, "field_", &storages(&["field_media_image"])),
            "field_media_image_1"
        );
        assert_eq!(
            source_field_name(
                image,
                "field_",
                &storages(&["field_media_image", "field_media_image_1"])
            ),
            "field_media_image_2"
        );
        assert_eq!(
            source_field_name(video, "field_", &storages(&["field_media_oembed_video"])),
            "field_media_oembed_video_1"
        );
    }

    #[test]
    fn sources_in_php_order() {
        let ids: Vec<&str> = SOURCES.iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            ["oembed:video", "video_file", "file", "image", "audio_file"]
        );
    }
}
