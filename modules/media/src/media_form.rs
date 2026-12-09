//! `MediaForm` (add and edit): a
//! `ContentEntityForm` with the media author details, the source field
//! widget (`image_image` with the alt field through
//! `rupal_entity_form::image_widget`), `Media::prepareSave()` (the name and
//! the thumbnail from the source, [`prepare_save`]) and `MediaForm::save()`
//! (messages, the `media` log row, the redirect to the collection).
//!
//! Source plugins: `image` (`image_image`) and `file` (`file_generic`, both with the form and the save.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Value as DbValue;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::{Item, SqlContentEntityStorage};
use rupal_entity_form::image_widget::{self, ImageWidgetField, ImageWidgetState};
use rupal_entity_form::{self as entity_form, ContentEntityForm, RevisionUi};
use rupal_field::definitions::{FieldConfigSet, FieldDefinition, field_definitions};
use rupal_field::entity_view::FieldDisplayDefault;
use rupal_field::widget::{WidgetEnv, collect_form_display};
use rupal_form::php::{self, set, t as tr};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::arr;
use crate::form::label_of;
use crate::oembed;

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

/// The `form` display options of the media base fields
/// (`Media::baseFieldDefinitions()`, `ContentEntityBase` (`langcode`),
/// `RevisionLogEntityTrait`, the `path` module's `entity_base_field_info`).
#[must_use]
pub fn base_field_form_options() -> Vec<FieldDisplayDefault> {
    let opt = |name: &str, configurable: bool, pairs: &[(&str, Value)]| FieldDisplayDefault {
        name: name.to_owned(),
        configurable,
        options: arr(pairs),
    };
    vec![
        opt(
            "langcode",
            false,
            &[
                ("type", Value::str("language_select")),
                ("weight", Value::Int(2)),
            ],
        ),
        opt(
            "revision_log_message",
            false,
            &[
                ("type", Value::str("string_textarea")),
                ("weight", Value::Int(25)),
                ("settings", Value::Array(arr(&[("rows", Value::Int(4))]))),
            ],
        ),
        opt(
            "name",
            true,
            &[
                ("type", Value::str("string_textfield")),
                ("weight", Value::Int(-5)),
            ],
        ),
        opt(
            "uid",
            true,
            &[
                ("type", Value::str("entity_reference_autocomplete")),
                ("weight", Value::Int(5)),
                (
                    "settings",
                    Value::Array(arr(&[
                        ("match_operator", Value::str("CONTAINS")),
                        ("size", Value::str("60")),
                        ("placeholder", Value::str("")),
                    ])),
                ),
            ],
        ),
        opt(
            "status",
            true,
            &[
                ("type", Value::str("boolean_checkbox")),
                (
                    "settings",
                    Value::Array(arr(&[("display_label", Value::Bool(true))])),
                ),
                ("weight", Value::Int(100)),
            ],
        ),
        opt(
            "created",
            true,
            &[
                ("type", Value::str("datetime_timestamp")),
                ("weight", Value::Int(10)),
            ],
        ),
        opt(
            "path",
            true,
            &[("type", Value::str("path")), ("weight", Value::Int(30))],
        ),
    ]
}

/// The field definitions of a media type from the page config.
///
/// # Errors
///
/// Config errors.
pub fn bundle_fields(
    config: &rupal_page::PageConfig,
    bundle: &str,
) -> Result<Vec<FieldDefinition>, PageError> {
    let set = FieldConfigSet::from_config(
        config
            .objects
            .iter()
            .filter(|(n, _)| {
                n.starts_with("field.field.")
                    || n.starts_with("field.storage.")
                    || n.starts_with("core.base_field_override.")
            })
            .map(|(n, a)| (n.as_str(), a)),
    )
    .map_err(setup)?;
    field_definitions("media", bundle, &set).map_err(setup)
}

/// The media source of a media type (`media.type.<id>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaSource {
    /// The source plugin ID (`image`, `file`).
    pub plugin: String,
    /// `source_configuration.source_field`.
    pub source_field: String,
    /// `field_map`: metadata attribute => entity field.
    pub field_map: Vec<(String, String)>,
    /// `source_configuration.thumbnails_directory` (oEmbed).
    pub thumbnails_directory: String,
    /// `source_configuration.providers` (oEmbed).
    pub providers: Vec<String>,
}

impl MediaSource {
    /// The source of a media type.
    ///
    /// # Errors
    ///
    /// `NotImplemented` for source plugins other than `image`, `file`,
    /// `audio_file`, `video_file` and `oembed:video`.
    pub fn of_type(ctx: &PageContext, bundle: &str) -> Result<Self, PageError> {
        let name = format!("media.type.{bundle}");
        let plugin = ctx.config.string(&name, &["source"]).unwrap_or_default();
        if !matches!(
            plugin.as_str(),
            "image" | "file" | "audio_file" | "video_file" | "oembed:video"
        ) {
            return Err(PageError::NotImplemented(format!(
                "media source plugin {plugin}"
            )));
        }
        let source_field = ctx
            .config
            .string(&name, &["source_configuration", "source_field"])
            .unwrap_or_default();
        let field_map = match ctx.config.value(&name, &["field_map"]) {
            Some(Value::Array(m)) => m
                .iter()
                .map(|(k, v)| (php::key_str(k), php::to_str(v)))
                .collect(),
            _ => Vec::new(),
        };
        let thumbnails_directory = ctx
            .config
            .string(&name, &["source_configuration", "thumbnails_directory"])
            .unwrap_or_else(|| "public://oembed_thumbnails/[date:custom:Y-m]".into());
        let providers = match ctx
            .config
            .value(&name, &["source_configuration", "providers"])
        {
            Some(Value::Array(a)) => a
                .iter()
                .map(|(_, v)| php::to_str(v))
                .filter(|s| !s.is_empty())
                .collect(),
            _ => Vec::new(),
        };
        Ok(Self {
            plugin,
            source_field,
            field_map,
            thumbnails_directory,
            providers,
        })
    }

    /// An `oembed:*` source.
    #[must_use]
    pub fn is_oembed(&self) -> bool {
        self.plugin.starts_with("oembed:")
    }

    /// `OEmbed::getProviders()`: the configured providers, else the
    /// providers of the plugin definition (`OEmbedDeriver`).
    #[must_use]
    pub fn oembed_providers(&self) -> Vec<String> {
        if !self.providers.is_empty() {
            return self.providers.clone();
        }
        match self.plugin.as_str() {
            "oembed:video" => vec!["YouTube".into(), "Vimeo".into()],
            _ => Vec::new(),
        }
    }
}

/// What `Media::prepareSave()` of an oEmbed source reads: the fetched
/// resource (`None` when the fetch failed: PHP's metadata is then NULL),
/// the HTTP client for the thumbnail and the time zone of the date token
/// of `thumbnails_directory`.
#[derive(Debug)]
pub struct OEmbedSave<'a> {
    /// The resource of the source URL.
    pub resource: Option<oembed::Resource>,
    /// The fetcher (its HTTP client downloads the thumbnail).
    pub fetcher: &'a oembed::Fetcher,
    /// The current user's time zone.
    pub timezone: &'a str,
}

/// `getSupportedExtensions()` of the GD toolkit.
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpeg", "jpg", "jpe", "gif", "webp", "avif"];

/// `OEmbed::getLocalThumbnailUri()`: the stored thumbnail of the resource
/// (`<thumbnails_directory>/<hashBase64(url)>.<ext>`), downloaded when it
/// is not there yet; `None` when the resource has no thumbnail or the
/// download fails (PHP logs a warning: not written). `created` is the media
/// item's creation time (the date tokens of the directory). The media
/// library's add form calls it before the media item is saved (`getMetadata('thumbnail_uri')` of the preview).
pub async fn oembed_local_thumbnail(
    fs: &rupal_file::file_system::FileSystem,
    source: &MediaSource,
    created: i64,
    oembed: &OEmbedSave<'_>,
) -> Option<String> {
    let remote = oembed.resource.as_ref()?.thumbnail_url.clone()?;
    let directory = rupal_module_file::replace_date_tokens(
        &source.thumbnails_directory,
        created,
        oembed.timezone,
    )
    .ok()?;
    let mut dir = directory.clone();
    use rupal_file::file_system::PrepareDirectory;
    if !fs.prepare_directory(
        &mut dir,
        PrepareDirectory::CREATE_DIRECTORY | PrepareDirectory::MODIFY_PERMISSIONS,
    ) {
        return None;
    }
    let hash = rupal_component::crypt::hash_base64(remote.as_bytes());
    let prefix = format!("{hash}.");
    if let Some(path) = fs.realpath(&dir)
        && let Ok(entries) = std::fs::read_dir(path)
    {
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.starts_with(&prefix))
            .collect();
        names.sort();
        if let Some(n) = names.first() {
            return Some(format!("{dir}/{n}"));
        }
    }
    let response = oembed.fetcher.client().get(&remote).send().await.ok()?;
    if response.status().as_u16() != 200 {
        return None;
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let ext = oembed::thumbnail_extension(&remote, content_type.as_deref())?;
    if !IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        return None;
    }
    let body = response.bytes().await.ok()?;
    let uri = format!("{dir}/{hash}.{ext}");
    fs.save_data(&body, &uri, rupal_file::file_system::FileExists::Replace)
        .ok()?;
    if rupal_module_file::toolkit::image_info(&body).is_none() {
        let _ = fs.delete(&uri);
        return None;
    }
    Some(uri)
}

/// The source field value that `hasSourceFieldChanged()` compares: the
/// target ID of a file source, the URL of an oEmbed source.
fn source_value(source: &MediaSource, items: &[Item]) -> Option<String> {
    if source.is_oembed() {
        return items.first().and_then(|i| {
            i.iter()
                .find(|(k, _)| k == "value")
                .and_then(|(_, v)| v.to_php_string())
                .filter(|s| !s.is_empty())
        });
    }
    target_id(items).map(|t| t.to_string())
}

/// What `Media::prepareSave()` reads from the outside: the source file and
/// the icon directory.
#[derive(Debug, Clone, Default)]
pub struct SourceFacts {
    /// The source file (`$media->get($source_field)->entity`).
    pub file: Option<rupal_module_file::FileRecord>,
    /// `media.settings:icon_base_uri`.
    pub icon_base_uri: String,
}

fn target_id(items: &[Item]) -> Option<i64> {
    items.first().and_then(|i| {
        i.iter()
            .find(|(k, _)| k == "target_id")
            .and_then(|(_, v)| v.as_i64())
    })
}

fn is_empty_field(items: &[Item]) -> bool {
    items.iter().all(|i| {
        i.iter()
            .all(|(_, v)| v.to_php_string().is_none_or(|t| t.is_empty()))
    })
}

/// The oEmbed fetcher of a request (`http_client` with the site's client
/// options).
///
/// # Errors
///
/// A client that cannot be built.
pub fn oembed_fetcher(req: &ControllerRequest) -> Result<oembed::Fetcher, PageError> {
    let client =
        rupal_http_client::ClientFactory::new(req.services.settings.http_client_config.clone())
            .from_options(&Default::default())
            .map_err(setup)?;
    Ok(oembed::Fetcher::new(client))
}

/// `UrlResolver::getResourceUrl()` + `ResourceFetcher::fetchResource()` of
/// `url`: the provider list (the `media`/`oembed_providers` key/value row,
/// refreshed from `media.settings:oembed_providers_url` when it expired),
/// the provider of the URL, its resource.
///
/// # Errors
///
/// The oEmbed errors (unknown provider, fetch or parse errors).
pub async fn fetch_resource(
    ctx: &PageContext,
    services: &RequestServices,
    fetcher: &oembed::Fetcher,
    url: &str,
) -> Result<oembed::Resource, oembed::OEmbedError> {
    let conn = Arc::clone(&services.conn);
    let stored = read_providers_row(&conn).await;
    let now = services.time.current_time();
    let providers_url = ctx
        .config
        .string("media.settings", &["oembed_providers_url"])
        .unwrap_or_default();
    let providers = fetcher
        .providers(stored, now, &providers_url, move |row| async move {
            write_providers_row(&conn, &row).await;
        })
        .await?;
    let provider = oembed::provider_by_url(&providers, url)?;
    fetcher.resource(&oembed::resource_url(provider, url)).await
}

/// The thumbnail URI of a file based source (`Media::updateThumbnail()`
/// without oEmbed): the image itself for the `image` source, else the MIME
/// icon of `media.settings:icon_base_uri` (`<major>--<minor>.png`,
/// `<minor>.png`, `<major>.png`), else the source's
/// `default_thumbnail_filename`. The media library add form shows it before
/// the media item is saved.
#[must_use]
pub fn file_thumbnail_uri(
    ctx: &PageContext,
    fs: &rupal_file::file_system::FileSystem,
    plugin: &str,
    file: Option<&rupal_module_file::FileRecord>,
) -> String {
    let icon_base = ctx
        .config
        .string("media.settings", &["icon_base_uri"])
        .unwrap_or_else(|| "public://media-icons/generic".into());
    let exists = |uri: &str| fs.realpath(uri).is_some_and(|p| p.is_file());
    let default_thumbnail = |plugin: &str| {
        // The source plugins' `default_thumbnail_filename`.
        let name = match plugin {
            "image" => "no-thumbnail.png",
            "audio_file" => "audio.png",
            "video_file" => "video.png",
            _ => "generic.png",
        };
        format!("{icon_base}/{name}")
    };
    match (file, plugin) {
        (Some(f), "image") => f.uri.clone(),
        (Some(f), _) => {
            let (major, minor) = f.filemime.split_once('/').unwrap_or((&f.filemime, ""));
            [
                format!("{major}--{minor}"),
                minor.to_owned(),
                major.to_owned(),
            ]
            .iter()
            .map(|n| format!("{icon_base}/{n}.png"))
            .find(|u| exists(u))
            .unwrap_or_else(|| default_thumbnail(plugin))
        }
        (None, p) => default_thumbnail(p),
    }
}

/// `Media::prepareSave()` and `Media::preSave()` for the `image` and `file`
/// sources: the mapped metadata fields (`name` => `name` in core's types),
/// the default name (the file name), the thumbnail (`updateThumbnail()`:
/// the image itself, or the MIME icon of `icon_base_uri`, else the
/// source's `default_thumbnail_filename`) with `ImageItem::preSave()`'s
/// size. `original` is the stored entity of an update. For an `oembed:*`
/// source, `oembed` has the resource: the metadata (`title`, ...), the
/// default name (the title, else the resource URL) and the local thumbnail
/// with the resource's thumbnail size.
///
/// # Errors
///
/// Database or file errors.
pub async fn prepare_save(
    services: &RequestServices,
    ctx: &PageContext,
    source: &MediaSource,
    fields: &[FieldDefinition],
    media: &mut ContentEntity,
    original: Option<&ContentEntity>,
    oembed: Option<&OEmbedSave<'_>>,
) -> Result<(), String> {
    let conn = &services.conn;
    let fid = if source.is_oembed() {
        None
    } else {
        target_id(media.get(&source.source_field))
    };
    let file = match fid {
        Some(fid) => rupal_module_file::load(conn, fid)
            .await
            .map_err(|e| e.to_string())?,
        None => None,
    };
    let value = source_value(source, media.get(&source.source_field));
    let source_changed =
        original.is_some_and(|o| source_value(source, o.get(&source.source_field)) != value);
    let original_value = original.and_then(|o| source_value(source, o.get(&source.source_field)));
    let resource = oembed.and_then(|o| o.resource.as_ref());
    let metadata = |attribute: &str| -> Option<String> {
        if source.is_oembed() {
            let r = resource?;
            let int = |n: Option<i64>| n.map(|n| n.to_string());
            return match attribute {
                "default_name" => r
                    .title
                    .clone()
                    .filter(|t| !t.is_empty())
                    .or_else(|| r.url.clone()),
                "type" => Some(r.kind.clone()),
                "title" => r.title.clone(),
                "author_name" => r.author_name.clone(),
                "author_url" => r.author_url.clone(),
                "provider_name" => Some(r.provider_name.clone().unwrap_or_default()),
                "cache_age" => int(r.cache_age),
                "thumbnail_width" => int(r.thumbnail_width),
                "thumbnail_height" => int(r.thumbnail_height),
                "url" => r.url.clone(),
                "width" => int(r.width),
                "height" => int(r.height),
                "html" => r.html.clone(),
                _ => None,
            };
        }
        let f = file.as_ref()?;
        match attribute {
            "name" | "default_name" => Some(f.filename.clone()),
            "mimetype" => Some(f.filemime.clone()),
            "filesize" => Some(f.filesize.to_string()),
            _ => None,
        }
    };
    for (attribute, field) in &source.field_map {
        if !fields.iter().any(|f| f.name == *field) {
            continue;
        }
        let set_metadata = is_empty_field(media.get(field))
            || (original_value.is_some() && value.is_some() && source_changed);
        if set_metadata {
            let value = metadata(attribute);
            media.set(
                field,
                value
                    .map(|v| vec![vec![("value".to_owned(), DbValue::Str(v))]])
                    .unwrap_or_default(),
            );
        }
    }
    // The default name.
    if is_empty_field(media.get("name")) {
        let name = metadata("default_name").unwrap_or_else(|| {
            format!(
                "media:{}:{}",
                media.bundle(),
                media
                    .get_value("uuid", "value")
                    .and_then(DbValue::to_php_string)
                    .unwrap_or_default()
            )
        });
        media.set("name", vec![vec![("value".to_owned(), DbValue::Str(name))]]);
    }
    // shouldUpdateThumbnail(): no thumbnail yet, new, or the source changed.
    let has_thumbnail = target_id(media.get("thumbnail")).is_some();
    if !(has_thumbnail && !media.is_new() && !source_changed) {
        let wrappers = rupal_file::stream_wrapper::StreamWrapperManager::from_settings(
            &services.settings,
            ctx.site_root.clone(),
        );
        let fs = rupal_file::file_system::FileSystem::new(Arc::new(wrappers), &services.settings);
        let local = match oembed {
            Some(o) if source.is_oembed() => {
                let created = media
                    .get_value("created", "value")
                    .and_then(DbValue::as_i64)
                    .unwrap_or_default();
                oembed_local_thumbnail(&fs, source, created, o).await
            }
            _ => None,
        };
        let uri = match local {
            Some(local) => local,
            None => file_thumbnail_uri(ctx, &fs, &source.plugin, file.as_ref()),
        };
        // loadThumbnail(): the file entity of the URI, or a new permanent
        // one.
        let mut args = rupal_database::Args::new();
        args.add(":uri", uri.as_str());
        let existing = conn
            .fetch_all(
                "SELECT [fid] FROM {file_managed} WHERE [uri] = :uri ORDER BY [fid]",
                &args,
            )
            .await
            .map_err(|e| e.to_string())?
            .first()
            .and_then(|r| r.get("fid").and_then(DbValue::as_i64));
        let thumb_fid = match existing {
            Some(fid) => fid,
            None => create_thumbnail_file(services, media, &fs, &uri).await?,
        };
        // ImageItem::preSave(): the size of the thumbnail file.
        let info = fs
            .realpath(&uri)
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| rupal_module_file::toolkit::image_info(&b));
        let dim = |n: Option<u32>| n.map_or(DbValue::Null, |n| DbValue::Int(i64::from(n)));
        // The oEmbed source's `thumbnail_width`/`thumbnail_height`
        // metadata; ImageItem::preSave() reads the file when they are
        // empty.
        let meta_dim = |attribute: &str, file: Option<u32>| {
            metadata(attribute)
                .and_then(|v| v.parse::<i64>().ok())
                .map_or_else(|| dim(file), DbValue::Int)
        };
        // The alt: `thumbnail_alt_metadata_attribute` of the source (the
        // image's alt), else empty.
        let alt = if source.plugin == "image" {
            media
                .get_value(&source.source_field, "alt")
                .and_then(DbValue::to_php_string)
                .unwrap_or_default()
        } else {
            String::new()
        };
        media.set(
            "thumbnail",
            vec![vec![
                ("target_id".to_owned(), DbValue::Int(thumb_fid)),
                ("alt".to_owned(), DbValue::Str(alt)),
                ("title".to_owned(), DbValue::Null),
                (
                    "width".to_owned(),
                    meta_dim("thumbnail_width", info.map(|i| i.width)),
                ),
                (
                    "height".to_owned(),
                    meta_dim("thumbnail_height", info.map(|i| i.height)),
                ),
            ]],
        );
    }
    Ok(())
}

/// `Media::loadThumbnail()` for a URI without a file entity: a new
/// permanent file owned by the media item's owner.
async fn create_thumbnail_file(
    services: &RequestServices,
    media: &ContentEntity,
    fs: &rupal_file::file_system::FileSystem,
    uri: &str,
) -> Result<i64, String> {
    let t = rupal_entity::entity_type::entity_type("file").ok_or("no file entity type")?;
    let storage = SqlContentEntityStorage::new(&services.conn, t)
        .await
        .map_err(|e| e.to_string())?;
    let owner = media
        .get_value("uid", "target_id")
        .and_then(DbValue::as_i64)
        .unwrap_or(0);
    let save_ctx = SaveContext {
        time: services.time.as_ref(),
        current_user: i64::try_from(services.session.uid()).unwrap_or(0),
        default_langcode: "en",
    };
    // File::preCreate(): the file name from the URI, the MIME type from the
    // name; File::preSave(): the size from the file.
    let filename = uri.rsplit('/').next().unwrap_or(uri).to_owned();
    let size = fs
        .realpath(uri)
        .and_then(|p| std::fs::metadata(p).ok())
        .map_or(0, |m| i64::try_from(m.len()).unwrap_or(0));
    let values = vec![
        ("uri".to_owned(), Value::str(uri)),
        ("uid".to_owned(), Value::Int(owner)),
        ("filename".to_owned(), Value::str(&filename)),
        (
            "filemime".to_owned(),
            Value::str(rupal_module_file::mime_type(&filename)),
        ),
        ("filesize".to_owned(), Value::Int(size)),
        ("status".to_owned(), Value::Int(1)),
    ];
    let mut entity = storage
        .create(&values, &save_ctx)
        .await
        .map_err(|e| e.to_string())?;
    storage
        .save(&mut entity, &save_ctx)
        .await
        .map_err(|e| e.to_string())
}

/// The form operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// `entity.media.add_form` (`add`).
    Add,
    /// `entity.media.edit_form` (`edit`).
    Edit,
}

/// `MediaForm` with what it reads before the build.
#[derive(Clone)]
pub struct MediaForm {
    /// The operation.
    pub op: Operation,
    /// The shared content entity form.
    pub base: ContentEntityForm,
    /// The media type label.
    pub type_label: String,
    /// `media.type.<bundle>:new_revision`.
    pub new_revision_default: bool,
    /// The media source.
    pub source: MediaSource,
    /// The `image_image` or `file_generic` widget of the source field and
    /// its value.
    pub image: Option<(ImageWidgetField, ImageWidgetState)>,
    /// The stored entity of an edit form.
    pub original: Option<ContentEntity>,
    /// The oEmbed fetcher of an `oembed:*` source.
    pub oembed: Option<Arc<oembed::Fetcher>>,
    /// `access media overview`.
    pub access_overview: bool,
    /// The page context (config, site_root) for `prepareSave()`.
    pub ctx: Arc<PageContext>,
    /// `http://<host><request uri>` of the request (watchdog `location`).
    pub location: String,
    /// The client IP.
    pub ip: String,
    /// content_moderation: the workflow and state of a moderated media
    /// type.
    pub moderation: Option<entity_form::moderation::ModerationFormParts>,
    /// The current user (moderation transition permissions).
    pub account: rupal_page::PageAccount,
    /// content_translation: the facts of a media item with translations.
    pub translation: Option<entity_form::translation::TranslationFacts>,
    /// The configurable languages (langcode, name).
    pub languages: Vec<(String, String)>,
    /// `/media/{id}/edit` in the media item's language (of a new item:
    /// with the language prefix and the ID 0, replaced on insert).
    pub edit_path: String,
}

impl std::fmt::Debug for MediaForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaForm")
            .field("op", &self.op)
            .finish_non_exhaustive()
    }
}

impl MediaForm {
    fn bundle(&self) -> String {
        self.base.entity.bundle()
    }

    /// `ContentEntityForm::form()` + `MediaForm::form()`.
    fn form(&self, form: PhpArray, state: &mut FormState) -> rupal_form::Result<PhpArray> {
        let mut own: Vec<&str> = self.image.iter().map(|(f, _)| f.name.as_str()).collect();
        if self.source.is_oembed() {
            own.push(self.source.source_field.as_str());
        }
        let mut form = self.base.form(
            form,
            RevisionUi::Shown {
                new_revision_default: self.new_revision_default,
            },
            &own,
        )?;
        if let Some((field, widget_state)) = &self.image {
            set(
                &mut form,
                &field.name,
                Value::Array(image_widget::element(
                    field,
                    widget_state,
                    self.base.may_edit(&field.name),
                )),
            );
            let _ = image_widget::set_upload_error(field, widget_state, state);
        }
        if self.source.is_oembed() {
            self.oembed_widget(&mut form);
        }
        // content_moderation: EntityTypeInfo::formAlter() of the `edit`
        // operation (the add form has the `add` operation: no alter).
        if self.op == Operation::Edit
            && let Some(parts) = &self.moderation
        {
            entity_form::moderation::form_alter(
                &mut form,
                parts,
                entity_form::moderation::RevisionEnforcement::of("media"),
            );
        }
        if self.op == Operation::Edit {
            set(
                &mut form,
                "#title",
                tr(
                    "Edit %type_label @label",
                    &[
                        ("%type_label", Value::str(&self.type_label)),
                        ("@label", Value::str(&label_of(&self.base.entity))),
                    ],
                ),
            );
        }
        if form.contains_key("uid") || form.contains_key("created") {
            set(
                &mut form,
                "author",
                Value::Array(arr(&[
                    ("#type", Value::str("details")),
                    ("#title", tr("Authoring information", &[])),
                    ("#group", Value::str("advanced")),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", php::list(&["media-form-author"]))])),
                    ),
                    ("#weight", Value::Int(90)),
                    ("#optional", Value::Bool(true)),
                ])),
            );
        }
        for key in ["uid", "created"] {
            if let Some(Value::Array(el)) = form.get_mut(key) {
                el.insert("#group", Value::str("author"));
            }
        }
        php::push(
            php::arr_mut(&mut form, "#attached"),
            "library",
            Value::str("media/form"),
        );
        Ok(form)
    }

    /// `OEmbedWidget::formElement()`: the `string_textfield` widget of the
    /// source field with the list of providers as description.
    fn oembed_widget(&self, form: &mut PhpArray) {
        let name = &self.source.source_field;
        let (Some(c), Some(field)) = (self.base.display.component(name), self.base.field(name))
        else {
            return;
        };
        let mut text = c.clone();
        text.widget = "string_textfield".into();
        let mut values = entity_form::items(&self.base.entity, name);
        values.retain(|i| !i.is_empty());
        let Some(mut w) =
            rupal_field::widget::widget_form(&text, field, &values, &[], &self.base.env)
        else {
            return;
        };
        if let Some(Value::Array(attrs)) = w.get_mut("#attributes")
            && let Some(Value::Array(classes)) = attrs.get_mut("class")
        {
            for (_, v) in classes.iter_mut() {
                if v.as_str() == Some("field--widget-string-textfield") {
                    *v = Value::str("field--widget-oembed-textfield");
                }
            }
        }
        let message = tr(
            "You can link to media from the following services: @providers",
            &[(
                "@providers",
                Value::str(&self.source.oembed_providers().join(", ")),
            )],
        );
        let element = php::arr_mut(php::arr_mut(php::arr_mut(&mut w, "widget"), "0"), "value");
        let description = element.get("#description").cloned();
        let new = match description {
            Some(d) if !rupal_render::markup::php_empty(&d) => Value::Array(arr(&[
                ("#theme", Value::str("item_list")),
                ("#items", {
                    let mut items = PhpArray::new();
                    items.push(d);
                    items.push(message);
                    Value::Array(items)
                }),
            ])),
            _ => message,
        };
        element.insert("#description", new);
        w.insert("#access", Value::Bool(self.base.may_edit(name)));
        w.insert("#weight", c.weight.clone());
        set(form, name, Value::Array(w));
    }

    /// `ProviderRepository::getAll()` with the `media` key/value row.
    async fn oembed_provider_list(
        &self,
        fetcher: &oembed::Fetcher,
    ) -> Result<Vec<oembed::Provider>, oembed::OEmbedError> {
        let conn = Arc::clone(&self.base.services.conn);
        let stored = read_providers_row(&conn).await;
        let now = self.base.services.time.current_time();
        let url = self
            .ctx
            .config
            .string("media.settings", &["oembed_providers_url"])
            .unwrap_or_default();
        fetcher
            .providers(stored, now, &url, move |row| async move {
                write_providers_row(&conn, &row).await;
            })
            .await
    }

    /// `getResourceUrl()` + `fetchResource()` of the source URL.
    /// `Err(NotImplemented)` is a form error; other errors are the
    /// result.
    async fn oembed_resource(
        &self,
        media: &ContentEntity,
    ) -> rupal_form::Result<Result<oembed::Resource, oembed::OEmbedError>> {
        let Some(fetcher) = &self.oembed else {
            return Ok(Err(oembed::OEmbedError::Resource(String::new())));
        };
        let url =
            source_value(&self.source, media.get(&self.source.source_field)).unwrap_or_default();
        let result = async {
            let providers = self.oembed_provider_list(fetcher).await?;
            let provider = oembed::provider_by_url(&providers, &url)?;
            fetcher
                .resource(&oembed::resource_url(provider, &url))
                .await
        }
        .await;
        match result {
            Err(oembed::OEmbedError::NotImplemented(what)) => {
                Err(rupal_form::FormError::NotImplemented(what))
            }
            other => Ok(other),
        }
    }

    /// `OEmbedResourceConstraintValidator::validate()`: the message of
    /// the violation, if any (the logged exception chain is not written).
    async fn oembed_violation(&self, media: &ContentEntity) -> rupal_form::Result<Option<String>> {
        const UNKNOWN: &str = "The given URL does not match any known oEmbed providers.";
        const INVALID: &str = "The provided URL does not represent a valid oEmbed resource.";
        const PROVIDER_ERROR: &str =
            "An error occurred while trying to retrieve the oEmbed provider database.";
        let Some(fetcher) = &self.oembed else {
            return Ok(None);
        };
        let url =
            source_value(&self.source, media.get(&self.source.source_field)).unwrap_or_default();
        if url.is_empty() {
            return Ok(Some(INVALID.into()));
        }
        let providers = match self.oembed_provider_list(fetcher).await {
            Ok(p) => p,
            Err(oembed::OEmbedError::NotImplemented(w)) => {
                return Err(rupal_form::FormError::NotImplemented(w));
            }
            Err(_) => return Ok(Some(PROVIDER_ERROR.into())),
        };
        let Ok(provider) = oembed::provider_by_url(&providers, &url) else {
            return Ok(Some(UNKNOWN.into()));
        };
        if !self.source.oembed_providers().contains(&provider.name) {
            return Ok(Some(php::format(
                "The @name provider is not allowed.",
                &[("@name", Value::str(&provider.name))],
            )));
        }
        match fetcher
            .resource(&oembed::resource_url(provider, &url))
            .await
        {
            Ok(_) => Ok(None),
            Err(oembed::OEmbedError::NotImplemented(w)) => {
                Err(rupal_form::FormError::NotImplemented(w))
            }
            Err(_) => Ok(Some(INVALID.into())),
        }
    }

    /// `EntityForm::actionsElement()`.
    fn actions(&self) -> PhpArray {
        let mut actions = PhpArray::new();
        actions.insert("submit", entity_form::submit_button());
        if let (false, Some(id)) = (self.base.entity.is_new(), self.base.entity.id()) {
            actions.insert(
                "delete",
                entity_form::delete_link(
                    "entity.media.delete_form",
                    "media",
                    id,
                    &self.base.default_langcode,
                ),
            );
        }
        entity_form::actions_element(actions)
    }

    /// `ContentEntityForm::buildEntity()`: the widget values, the source
    /// field from the image widget, the new revision.
    fn build_entity(&self, state: &FormState) -> ContentEntity {
        let mut media = self.base.copy_form_values(state);
        if let Some((field, widget_state)) = &self.image
            && self.base.may_edit(&field.name)
        {
            media.set(&field.name, image_widget::items(field, widget_state, state));
        }
        let field = &self.source.source_field;
        if self.source.is_oembed()
            && self.base.may_edit(field)
            && self.base.display.component(field).is_some()
        {
            // StringTextfieldWidget: `[<field>][0][value]`.
            let value = php::str_of(&php::arr(&php::arr(&state.values, field), "0"), "value");
            media.set(
                field,
                if value.is_empty() {
                    Vec::new()
                } else {
                    vec![vec![("value".to_owned(), DbValue::Str(value))]]
                },
            );
        }
        self.base.set_new_revision(&mut media, state);
        // content_moderation: the `moderation_state` widget's value.
        if self.moderation.is_some()
            && let Some(s) = entity_form::moderation::submitted_state(state)
        {
            media.set_moderation_state(Some(s));
        }
        // content_translation: entityFormEntityBuild().
        if let Some(facts) = &self.translation {
            entity_form::translation::entity_build(
                &mut media,
                state,
                facts,
                self.base.services.time.request_time(),
            );
        }
        media
    }

    /// `MediaForm::save()`.
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let mut media = self.build_entity(state);
        self.base.update_changed_time(&mut media);
        let oembed = match &self.oembed {
            Some(fetcher) => Some(OEmbedSave {
                resource: self.oembed_resource(&media).await?.ok(),
                fetcher,
                timezone: &self.base.env.timezone,
            }),
            None => None,
        };
        prepare_save(
            &self.base.services,
            &self.ctx,
            &self.source,
            &self.base.fields,
            &mut media,
            self.original.as_ref(),
            oembed.as_ref(),
        )
        .await
        .map_err(form_err)?;
        let insert = media.is_new();
        let id = self.base.save(&mut media).await?;
        let services = &self.base.services;
        let langcode = media.langcode();
        entity_form::save_entity_path_alias(
            services,
            state,
            &format!("/media/{id}/edit"),
            &langcode,
        )
        .await
        .map_err(form_err)?;
        let bundle = self.bundle();
        let mut tags = vec!["media_list".to_owned(), format!("media_list:{bundle}")];
        if !insert {
            tags.insert(0, format!("media:{id}"));
        }
        entity_form::invalidate_tags(services, &tags).await;
        let label = label_of(&media);
        // $this->entity->toLink(): the canonical route (`/media/{id}/edit`
        // while `standalone_url` is off) in the item's language.
        let url = rupal_component::html::escape(
            &self
                .edit_path
                .replace("/media/0/edit", &format!("/media/{id}/edit")),
        );
        let link = |text: &str| {
            format!(
                "<a href=\"{url}\" hreflang=\"{langcode}\">{}</a>",
                rupal_component::html::escape(text)
            )
        };
        let message = if insert {
            "@type %label has been created."
        } else {
            "@type %label has been updated."
        };
        ctx.messenger.add_message(
            tr(
                message,
                &[
                    ("@type", Value::str(&self.type_label)),
                    ("%label", rupal_render::markup::markup_value(&link(&label))),
                ],
            ),
            "status",
        );
        self.log(
            if insert {
                "@type: added %label."
            } else {
                "@type: updated %label."
            },
            &[("@type", bundle), ("%label", label)],
            &link("View"),
        )
        .await;
        state.set_value("mid", Value::Int(id));
        state.set("mid", Value::Int(id));
        if self.access_overview {
            state.set_redirect("entity.media.collection", PhpArray::new());
        } else {
            state.set_redirect("entity.media.canonical", arr(&[("media", Value::Int(id))]));
        }
        // content_moderation: EntityTypeInfo::bundleFormRedirect() of the
        // edit form.
        if self.op == Operation::Edit && self.moderation.is_some() {
            entity_form::moderation::bundle_form_redirect(
                &self.base.services.conn,
                "media",
                id,
                state,
            )
            .await?;
        }
        Ok(())
    }

    /// `$this->logger('media')->info(...)`.
    async fn log(&self, message: &str, placeholders: &[(&str, String)], link: &str) {
        let vars: Vec<(&str, rupal_logger::LogValue)> = placeholders
            .iter()
            .map(|(k, v)| (*k, rupal_logger::LogValue::Str(v.clone())))
            .collect();
        log_media(
            &self.base.services,
            &self.location,
            &self.ip,
            message,
            &vars,
            link,
        )
        .await;
    }
}

/// An info row of the `media` log channel (dblog `watchdog`).
pub(crate) async fn log_media(
    services: &RequestServices,
    location: &str,
    ip: &str,
    message: &str,
    placeholders: &[(&str, rupal_logger::LogValue)],
    link: &str,
) {
    let log = rupal_logger::DbLog::new(Arc::clone(&services.conn));
    let vars: Vec<(String, rupal_logger::LogValue)> = placeholders
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    let meta = rupal_logger::LogMeta {
        channel: "media".into(),
        link: link.to_owned(),
        uid: i64::try_from(services.session.uid()).unwrap_or(0),
        request_uri: location.to_owned(),
        referer: String::new(),
        ip: ip.to_owned(),
        timestamp: services.time.request_time(),
    };
    let _ = log
        .log(rupal_logger::RfcLogLevel::Info, message, &vars, &meta)
        .await;
}

#[async_trait]
impl FormInterface for MediaForm {
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn form_id(&self) -> String {
        match self.op {
            Operation::Add => format!("media_{}_add_form", self.bundle()),
            Operation::Edit => format!("media_{}_edit_form", self.bundle()),
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("media_form".into())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        // The upload's status messages (FileImageDimensions' resize).
        if let Some((_, widget_state)) = &self.image {
            image_widget::add_upload_statuses(widget_state, ctx.messenger.as_ref());
        }
        // The widget state of unlimited fields ("Add another item", the
        // deltas posted back: `ContentEntityForm::rebuilt()`).
        let rebuilt = self.base.rebuilt(state).map(|base| Self {
            base,
            ..self.clone()
        });
        let this = rebuilt.as_ref().unwrap_or(self);
        let mut form = this.form(form, state)?;
        set(&mut form, "actions", Value::Array(self.actions()));
        // content_translation: ContentTranslationHandler::entityFormAlter()
        // (a form alter: after the actions).
        if let Some(facts) = &self.translation {
            let label = label_of(&self.base.entity);
            entity_form::translation::form_alter(
                &mut form,
                facts,
                &self.base.entity,
                &self.languages,
                Value::str(&label),
                &label,
            );
        }
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let media = self.build_entity(state);
        let mut violations = self.base.violations(&media).await?;
        if self.source.is_oembed()
            && let Some(message) = self.oembed_violation(&media).await?
        {
            violations.push(rupal_typed_data::Violation {
                property_path: self.source.source_field.clone(),
                message,
                constraint: "oembed_resource".into(),
            });
        }
        self.base.flag_violations(state, violations)?;
        if let Some(parts) = &self.moderation {
            entity_form::moderation::validate(
                &self.base.services.conn,
                &self.account,
                &media,
                &parts.workflow,
                state,
            )
            .await?;
        }
        Ok(())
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
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

fn default_langcode(ctx: &PageContext) -> String {
    ctx.config
        .string("system.site", &["default_langcode"])
        .unwrap_or_else(|| "en".into())
}

/// Loads everything the form needs and builds it.
async fn form_page(
    ctx: &PageContext,
    req: &ControllerRequest,
    media: ContentEntity,
    op: Operation,
) -> Result<ControllerResponse, PageError> {
    form_page_in(ctx, req, media, op, false).await
}

/// [`form_page`] with `content_translation.translation_form` (the form of
/// `ContentTranslationController::edit()`).
async fn form_page_in(
    ctx: &PageContext,
    req: &ControllerRequest,
    media: ContentEntity,
    op: Operation,
    translation_form: bool,
) -> Result<ControllerResponse, PageError> {
    // The managed_file AJAX upload and remove (`?ajax_form=1`): only the `drupal_ajax` wrapper format of ajax.js.
    let ajax_form = req.query.contains_key("ajax_form");
    if ajax_form
        && (req.method != "POST"
            || req.query.get("_wrapper_format").map(php::to_str).as_deref() != Some("drupal_ajax"))
    {
        return Err(PageError::NotImplemented(
            "ajax_form without _wrapper_format=drupal_ajax".into(),
        ));
    }
    let conn = &req.services.conn;
    let bundle = media.bundle();
    let source = MediaSource::of_type(ctx, &bundle)?;
    let mut media = media;
    let mut fields = bundle_fields(&ctx.config, &bundle)?;
    let mut defaults = base_field_form_options();
    let workflow =
        entity_form::moderation::add_field(conn, &media, &mut fields, &mut defaults).await?;
    let mut display = collect_form_display(
        |n| ctx.config.get(n),
        "media",
        &bundle,
        "default",
        &defaults,
    );
    let moderation = match workflow {
        Some(w) => Some(
            entity_form::moderation::prepare_form(conn, &ctx.account, &mut media, w, &mut display)
                .await?,
        ),
        None => None,
    };
    let type_name = format!("media.type.{bundle}");
    let type_label = ctx
        .config
        .string(&type_name, &["label"])
        .unwrap_or_else(|| bundle.clone());
    let new_revision_default = ctx
        .config
        .value(&type_name, &["new_revision"])
        .is_some_and(|v| !rupal_render::markup::php_empty(v));
    // Labels of referenced users (uid widget).
    let mut labels = Vec::new();
    let mut timezone = String::new();
    for row in conn
        .fetch_all(
            "SELECT [uid], [name], [timezone] FROM {users_field_data} WHERE [default_langcode] = 1",
            &rupal_database::Args::default(),
        )
        .await
        .map_err(setup)?
    {
        let uid = row.get("uid").and_then(DbValue::as_i64).unwrap_or(-1);
        let text = |k: &str| {
            row.get(k)
                .and_then(DbValue::to_php_string)
                .unwrap_or_default()
        };
        if u64::try_from(uid).ok() == Some(ctx.account.uid) {
            timezone = text("timezone");
        }
        labels.push((format!("user:{uid}"), text("name")));
    }
    if timezone.is_empty() {
        timezone = ctx
            .config
            .string("system.date", &["timezone", "default"])
            .unwrap_or_else(|| "UTC".into());
    }
    let id = media.id();
    // The source field widget.
    let mut image = None;
    for c in &display.components {
        let Some(field) = fields.iter().find(|f| f.name == c.name) else {
            continue;
        };
        match c.widget.as_str() {
            "image_image" | "file_generic" => {
                let wf = if c.widget == "image_image" {
                    ImageWidgetField::new(field, c)?
                } else {
                    ImageWidgetField::file_generic(field, c)?
                };
                if wf.is_multiple() {
                    return Err(PageError::NotImplemented(format!(
                        "the media form's {} widget of {} with more than one value",
                        c.widget, c.name
                    )));
                }
                let default = media
                    .get(&c.name)
                    .first()
                    .and_then(|i| image_widget::StoredItem::from_item(i));
                let form_id = match op {
                    Operation::Add => format!("media_{bundle}_add_form"),
                    Operation::Edit => format!("media_{bundle}_edit_form"),
                };
                let state =
                    image_widget::resolve(ctx, req, &wf, default, &form_id, &timezone).await?;
                if image.is_some() {
                    return Err(PageError::NotImplemented(
                        "a media form with two file widgets".into(),
                    ));
                }
                image = Some((wf, state));
            }
            "oembed_textfield" if source.is_oembed() && c.name == source.source_field => {}
            w if rupal_field::widget::widget_behavior(w).is_none() => {
                return Err(PageError::NotImplemented(format!(
                    "media form widget {w} of {}",
                    c.name
                )));
            }
            _ => {}
        }
    }
    let env = WidgetEnv {
        entity_bundle: bundle.clone(),
        entity_langcode: media.langcode(),
        ckeditor5: ctx.modules.iter().any(|m| m == "ckeditor5"),
        media: ctx.module_exists("media"),
        layout_builder: ctx.module_exists("layout_builder"),
        text_formats: entity_form::text_formats(ctx),
        current_uid: i64::try_from(ctx.account.uid).unwrap_or(0),
        candidates: Vec::new(),
        entity_is_new: media.is_new(),
        entity_type: "media".into(),
        entity_id: id,
        internal_path: id.map(|i| format!("media/{i}/edit")),
        labels,
        timezone,
        hash_salt: ctx.config.hash_salt.clone(),
        has_advanced: true,
        comment_counts: Vec::new(),
        ..WidgetEnv::default()
    };
    let edit_denied = entity_form::edit_denied_fields(conn, &ctx.account, &media, &display).await?;
    let mut translation =
        translation_facts(ctx, conn, &media, &display, moderation.is_some()).await?;
    if let Some(facts) = &mut translation {
        facts.translation_form = translation_form;
    }
    let edit_path = ctx.request.language.path_in_language(
        &format!("/media/{}/edit", id.unwrap_or(0)),
        &media.langcode(),
    );
    // The stored item (a translation add edits a stored item too).
    let original = (!media.is_new()).then(|| media.clone());
    let oembed = if source.is_oembed() {
        let client =
            rupal_http_client::ClientFactory::new(req.services.settings.http_client_config.clone())
                .from_options(&Default::default())
                .map_err(setup)?;
        Some(Arc::new(oembed::Fetcher::new(client)))
    } else {
        None
    };
    let form = MediaForm {
        op,
        base: ContentEntityForm {
            entity: media,
            fields,
            display,
            env,
            edit_denied,
            services: req.services.clone(),
            default_langcode: default_langcode(ctx),
        },
        type_label,
        new_revision_default,
        source,
        image,
        original,
        oembed,
        access_overview: ctx.account.has_permission("access media overview"),
        ctx: Arc::new(media_settings_context(ctx, conn).await),
        location: format!(
            "http://{}{}",
            rupal_page::form::http_host(ctx),
            req.request_uri
        ),
        ip: req.client_ip.clone(),
        moderation,
        account: ctx.account.clone(),
        translation,
        languages: entity_form::translation::language_names(ctx),
        edit_path,
    };
    let mut fctx = rupal_page::form::form_context(ctx, req);
    entity_form::register_selection_settings_key(&mut fctx, form.base.env.hash_salt.clone());
    let mut callbacks = (*fctx.callbacks).clone();
    entity_form::register_path_widget_validate(&mut callbacks);
    entity_form::translation::register_callbacks(&mut callbacks);
    if let Some((field, state)) = &form.image {
        image_widget::register_callbacks(&mut callbacks, field, state);
    }
    fctx.callbacks = Arc::new(callbacks);
    if ajax_form {
        let Some((field, state)) = &form.image else {
            return Err(PageError::NotImplemented(
                "AJAX submissions of a media form without a file widget".into(),
            ));
        };
        return image_widget::ajax_response(&form, fctx, field, state).await;
    }
    rupal_page::form::run_form(&form, fctx).await
}

fn needs_request() -> PageError {
    PageError::NotImplemented("media forms need the request".into())
}

/// `entity_form.media.add` (`entity.media.add_form`).
#[plugin(Controller, id = "entity_form.media.add", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.media.add"),
})]
#[derive(Debug)]
pub struct MediaAddController;

impl CreatePlugin<Controller> for MediaAddController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for MediaAddController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let bundle = ctx
                .request
                .raw_parameter("media_type")
                .ok_or_else(|| setup("no media_type parameter"))?
                .to_owned();
            let t = rupal_entity::entity_type::entity_type("media")
                .ok_or_else(|| setup("no media entity type"))?;
            let storage = SqlContentEntityStorage::new(&request.services.conn, t)
                .await
                .map_err(setup)?;
            let langcode = default_langcode(ctx);
            let save_ctx = SaveContext {
                time: request.services.time.as_ref(),
                current_user: i64::try_from(ctx.account.uid).unwrap_or(0),
                default_langcode: &langcode,
            };
            let media = storage
                .create(&[("bundle".into(), Value::str(&bundle))], &save_ctx)
                .await
                .map_err(setup)?;
            let mut response = form_page(ctx, request, media, Operation::Add).await?;
            // EntityController::addBundleTitle(): "Add @bundle".
            if let ControllerResponse::Page(c) = &mut response {
                let label = ctx
                    .config
                    .string(&format!("media.type.{bundle}"), &["label"])
                    .unwrap_or_else(|| bundle.clone());
                c.title = Some(tr("Add @bundle", &[("@bundle", Value::str(&label))]));
            }
            Ok(response)
        })
    }
}

/// `entity_form.media.edit` (`entity.media.canonical`,
/// `entity.media.edit_form`).
#[plugin(Controller, id = "entity_form.media.edit", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.media.edit"),
})]
#[derive(Debug)]
pub struct MediaEditController;

impl CreatePlugin<Controller> for MediaEditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for MediaEditController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            // ContentModerationRouteSubscriber: the latest revision of a
            // moderated media item.
            let media = entity_form::moderation::active_revision(
                &request.services.conn,
                crate::form::load_media(request, ctx).await?,
                &ctx.request.language.content,
            )
            .await?;
            let mut media = media;
            // EntityConverter: getTranslationFromContext().
            media.switch_translation(&ctx.request.language.content);
            form_page(ctx, request, media, Operation::Edit).await
        })
    }
}

/// `MediaAccessControlHandler` for `update`/`delete`: `administer media`,
/// `<op> any media`, `<op> any <bundle> media`, or the owner's `<op> own
/// media` / `<op> own <bundle> media` (`edit` for `update`).
fn media_access(ctx: &PageContext, media: &ContentEntity, op: &str) -> bool {
    let account = &ctx.account;
    let bundle = media.bundle();
    let own = media
        .get_value("uid", "target_id")
        .and_then(DbValue::as_i64)
        .and_then(|u| u64::try_from(u).ok())
        == Some(account.uid);
    let verb = if op == "update" { "edit" } else { "delete" };
    let generic = if op == "update" { "update" } else { "delete" };
    account.has_permission("administer media")
        || account.has_permission(&format!("{generic} any media"))
        || account.has_permission(&format!("{verb} any {bundle} media"))
        || (own
            && (account.has_permission(&format!("{generic} media"))
                || account.has_permission(&format!("{verb} own {bundle} media"))))
}

/// content_translation's facts of a media form (the permission granularity of media is the bundle).
async fn translation_facts(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
    media: &ContentEntity,
    display: &rupal_field::widget::FormDisplay,
    moderated: bool,
) -> Result<Option<entity_form::translation::TranslationFacts>, PageError> {
    let mut facts = entity_form::translation::facts(
        ctx,
        conn,
        media,
        (
            media_access(ctx, media, "update"),
            media_access(ctx, media, "delete"),
        ),
        &format!("translate {} media", media.bundle()),
        entity_form::translation::Handler::Generic,
    )
    .await
    .map_err(setup)?;
    if let Some(facts) = &mut facts {
        facts.moderated = moderated;
        facts.affected_only |= moderated;
        if let Some(id) = media.id() {
            facts.original_edit_url = ctx.request.language.path_in_language(
                &format!("/media/{id}/edit"),
                &media.default_translation_langcode(),
            );
        }
        let untranslatable = media.untranslatable_fields();
        facts.hidden_fields = display
            .components
            .iter()
            .map(|c| c.name.clone())
            .filter(|n| untranslatable.contains(n))
            .collect();
    }
    Ok(facts)
}

/// `ContentTranslationController::edit()` for media: the `edit` form of the translation `langcode` with
/// `content_translation.translation_form` set.
///
/// # Errors
///
/// Database and form errors.
pub async fn translation_edit_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    langcode: &str,
) -> Result<ControllerResponse, PageError> {
    let mut media = crate::form::load_media(request, ctx).await?;
    media.switch_translation(langcode);
    form_page_in(ctx, request, media, Operation::Edit, true).await
}

/// `ContentTranslationController::add()` for media: `prepareTranslation()` and the `add` form, or a redirect
/// to the edit form of an existing translation.
///
/// # Errors
///
/// Database and form errors.
pub async fn translation_add_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    source: &str,
    target: &str,
) -> Result<ControllerResponse, PageError> {
    let mut media = crate::form::load_media(request, ctx).await?;
    let id = media.id().unwrap_or(0);
    if media.has_translation(target) {
        return Ok(entity_form::translation::existing_translation_redirect(
            ctx,
            request,
            &format!("/media/{id}/edit"),
            target,
        ));
    }
    media.switch_translation(source);
    media.add_translation(target);
    media.set("revision_translation_affected", Vec::new());
    media.set(
        "content_translation_source",
        vec![vec![("value".to_owned(), DbValue::Str(source.to_owned()))]],
    );
    media.set("revision_log_message", Vec::new());
    form_page_in(ctx, request, media, Operation::Add, false).await
}

/// The `media`/`oembed_providers` key/value row (PHP serialized `Provider`
/// and `Endpoint` objects), `None` when it is missing or unreadable.
pub(crate) async fn read_providers_row(conn: &rupal_database::Connection) -> Option<Value> {
    let mut args = rupal_database::Args::new();
    args.add(":c", oembed::PROVIDERS_COLLECTION);
    args.add(":n", oembed::PROVIDERS_KEY);
    let bytes = match conn
        .fetch_field(
            "SELECT [value] FROM {key_value} WHERE [collection] = :c AND [name] = :n",
            &args,
        )
        .await
        .ok()??
    {
        DbValue::Bytes(b) => b,
        DbValue::Str(s) => s.into_bytes(),
        _ => return None,
    };
    let options = rupal_php_compat::UnserializeOptions {
        allowlist: rupal_php_compat::ClassAllowlist::new([
            "Drupal\\media\\OEmbed\\Provider",
            "Drupal\\media\\OEmbed\\Endpoint",
        ]),
        ..Default::default()
    };
    rupal_php_compat::unserialize_with(&bytes, &options).ok()
}

/// Writes the provider row in PHP format (`KeyValue::set()`).
pub(crate) async fn write_providers_row(conn: &rupal_database::Connection, row: &Value) {
    let mut q = conn.merge("key_value");
    q.keys([
        ("collection", DbValue::from(oembed::PROVIDERS_COLLECTION)),
        ("name", DbValue::from(oembed::PROVIDERS_KEY)),
    ])
    .fields([("value", DbValue::Bytes(rupal_php_compat::serialize(row)))]);
    let _ = conn.execute_merge(&q).await;
}

/// The page context with `media.settings` (not one of the config objects
/// every page loads): `icon_base_uri`, `oembed_providers_url`.
pub(crate) async fn media_settings_context(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
) -> PageContext {
    let mut out = ctx.clone();
    if !out.config.objects.contains_key("media.settings")
        && let Ok(Some(Value::Array(data))) = rupal_config::DatabaseStorage::cached(conn)
            .read("", "media.settings")
            .await
    {
        out.config.objects.insert("media.settings".into(), data);
    }
    out
}
