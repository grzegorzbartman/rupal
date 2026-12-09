//! The user view: `EntityViewController::view()` with `UserViewBuilder`
//! (`full` view mode, falling back to the `default` display), the user
//! title callback and `UserThemeHooks::preprocessUser()`.

use std::sync::Arc;

use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::Element;
use rupal_theme::PreprocessRegistry;
use rupal_theme::values::{attribute_array, attribute_value};

/// The user fields that the view reads.
#[derive(Debug, Clone)]
pub struct UserView {
    /// `uid`.
    pub uid: u64,
    /// `name` (the display name: no `hook_user_format_name_alter()`).
    pub name: String,
    /// `changed`.
    pub changed: i64,
}

fn db(e: &rupal_database::Error) -> PageError {
    PageError::Setup(format!("database: {e}"))
}

/// Loads a user (`users_field_data`, default translation).
///
/// # Errors
///
/// Database errors.
pub async fn load(
    conn: &rupal_database::Connection,
    uid: u64,
) -> Result<Option<UserView>, PageError> {
    let rows = conn
        .fetch_all(
            "SELECT [uid], [name], [changed] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
            &rupal_database::args![":uid" => i64::try_from(uid).unwrap_or(i64::MAX)],
        )
        .await
        .map_err(|e| db(&e))?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    let text = |c: &str| {
        row.get(c)
            .and_then(rupal_database::Value::to_php_string)
            .unwrap_or_default()
    };
    Ok(Some(UserView {
        uid,
        name: text("name"),
        changed: text("changed").parse().unwrap_or(0),
    }))
}

/// The components of the user display for `view_mode` (`full` falls back
/// to `default`): name and options. Only displays whose visible components
/// the port can build are supported: `user_picture` and nothing else.
async fn display_components(
    conn: &rupal_database::Connection,
    view_mode: &str,
) -> Result<Vec<(String, PhpArray)>, PageError> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let mut data = None;
    for name in [
        format!("core.entity_view_display.user.user.{view_mode}"),
        "core.entity_view_display.user.user.default".to_owned(),
    ] {
        if let Some(Value::Array(d)) = storage
            .read("", &name)
            .await
            .map_err(|e| PageError::Setup(e.to_string()))?
            && d.get("status")
                .is_none_or(|v| !rupal_render::markup::php_empty(v))
        {
            data = Some(d);
            break;
        }
    }
    Ok(match data.as_ref().and_then(|d| d.get("content")) {
        Some(Value::Array(c)) => c
            .iter()
            .map(|(k, v)| {
                (
                    String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                    match v {
                        Value::Array(o) => o.clone(),
                        _ => PhpArray::new(),
                    },
                )
            })
            .collect(),
        _ => Vec::new(),
    })
}

/// What the `image` formatter of the user picture reads from the site.
#[derive(Debug)]
struct PictureEnvironment {
    uid: i64,
    files: Vec<(String, String)>,
    styles: Vec<String>,
}

impl rupal_field::formatter::FormatterEnvironment for PictureEnvironment {
    fn referenced_entity(
        &self,
        _: &str,
        _: &str,
    ) -> Option<rupal_field::formatter::ReferencedEntity> {
        None
    }

    fn referenced_file(&self, fid: &str) -> Option<rupal_field::formatter::ReferencedFile> {
        let uri = self.files.iter().find(|(f, _)| f == fid)?.1.clone();
        Some(rupal_field::formatter::ReferencedFile {
            uri,
            cache_tags: vec![format!("file:{fid}")],
            ..Default::default()
        })
    }

    fn image_style_cache_tags(&self, style: &str) -> Vec<String> {
        if self.styles.iter().any(|s| s == style) {
            vec![format!("config:image.style.{style}")]
        } else {
            Vec::new()
        }
    }

    fn host_entity_uri(&self) -> Option<(String, String)> {
        Some((
            format!("route:entity.user.canonical;user={}", self.uid),
            "user".to_owned(),
        ))
    }

    fn file_link_uri(&self, uri: &str) -> Option<String> {
        rupal_file::url::public_base_uri(uri)
    }
}

/// `Url` objects for the `__url` arrays of the formatter (`route:` URIs;
/// an entity URL has the entity language, `hreflang`).
fn resolve_urls(a: &mut PhpArray) {
    for (k, v) in a.iter_mut() {
        let Value::Array(inner) = v else { continue };
        let is_url = matches!(k, rupal_php_compat::ArrayKey::Str(s) if s.as_slice() == b"#url");
        if is_url
            && let Some(route) = inner
                .get("__url")
                .and_then(Value::as_str)
                .and_then(|u| u.strip_prefix("route:"))
                .map(str::to_owned)
        {
            let mut options = match inner.get("options") {
                Some(Value::Array(o)) => o.clone(),
                _ => PhpArray::new(),
            };
            let mut parts = route.split(';');
            let name = parts.next().unwrap_or_default().to_owned();
            let mut params = PhpArray::new();
            for p in parts {
                if let Some((pk, pv)) = p.split_once('=') {
                    params.insert(pk, Value::str(pv));
                }
            }
            if options.get("entity_type").is_some() {
                options.remove("entity_type");
                options.insert("language", Value::str("en"));
            }
            *v = rupal_theme::values::url_value(&rupal_routing::Url::from_route(
                &name, params, options,
            ));
            continue;
        }
        // The file link of `image_link: file` (`FileUrlGenerator::generate()`).
        if is_url
            && let Some(uri) = inner
                .get("__url")
                .and_then(Value::as_str)
                .filter(|u| u.starts_with("base:"))
                .map(str::to_owned)
        {
            *v = rupal_theme::values::url_value(&rupal_routing::Url {
                target: rupal_routing::UrlTarget::Unrouted {
                    uri,
                    external: false,
                },
                options: PhpArray::new(),
            });
            continue;
        }
        resolve_urls(inner);
    }
}

/// The `user_picture` component: `FormatterBase::view()` of its formatter
/// with `UserHooks::userViewAlter()` (the default alt text). `None` when
/// the user has no picture.
async fn picture_component(
    conn: &rupal_database::Connection,
    user: &UserView,
    options: &PhpArray,
    view_mode: &str,
) -> Result<Option<PhpArray>, PageError> {
    let uid = i64::try_from(user.uid).unwrap_or(i64::MAX);
    let rows = conn
        .fetch_all(
            "SELECT [user_picture_target_id], [user_picture_alt], [user_picture_title], [user_picture_width], [user_picture_height] FROM {user__user_picture} WHERE [entity_id] = :uid AND [deleted] = 0 ORDER BY [delta]",
            &rupal_database::args![":uid" => uid],
        )
        .await
        .map_err(|e| db(&e))?;
    if rows.is_empty() {
        return Ok(None);
    }
    let col = |row: &rupal_database::Row, c: &str| {
        row.get(c).and_then(rupal_database::Value::to_php_string)
    };
    let mut items = Vec::new();
    let mut files = Vec::new();
    for row in &rows {
        let fid = col(row, "user_picture_target_id").unwrap_or_default();
        let uri = conn
            .fetch_all(
                "SELECT [uri] FROM {file_managed} WHERE [fid] = :fid",
                &rupal_database::args![":fid" => fid.parse::<i64>().unwrap_or(0)],
            )
            .await
            .map_err(|e| db(&e))?
            .first()
            .and_then(|r| col(r, "uri"));
        if let Some(uri) = uri {
            files.push((fid.clone(), uri));
        }
        let mut item = PhpArray::new();
        item.insert("target_id", Value::str(&fid));
        // UserHooks::userViewAlter(): the default alt text.
        let alt = col(row, "user_picture_alt")
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| format!("Profile picture for user {}", user.name));
        item.insert("alt", Value::str(&alt));
        item.insert(
            "title",
            col(row, "user_picture_title").map_or(Value::Null, |t| Value::str(&t)),
        );
        for k in ["width", "height"] {
            item.insert(
                k,
                col(row, &format!("user_picture_{k}"))
                    .and_then(|v| v.parse::<i64>().ok())
                    .map_or(Value::Null, Value::Int),
            );
        }
        items.push(item);
    }
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let mut read = Vec::new();
    for name in [
        "field.field.user.user.user_picture".to_owned(),
        "field.storage.user.user_picture".to_owned(),
    ] {
        read.push(match storage.read("", &name).await {
            Ok(Some(Value::Array(d))) => d,
            _ => PhpArray::new(),
        });
    }
    let field_storage = read.pop().unwrap_or_default();
    let field = read.pop().unwrap_or_default();
    let settings = match options.get("settings") {
        Some(Value::Array(s)) => s.clone(),
        _ => PhpArray::new(),
    };
    let style = settings
        .get("image_style")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let mut styles = Vec::new();
    if !style.is_empty()
        && matches!(
            storage.read("", &format!("image.style.{style}")).await,
            Ok(Some(Value::Array(_)))
        )
    {
        styles.push(style);
    }
    let text = |a: &PhpArray, k: &str| {
        a.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let component = rupal_field::entity_view::DisplayComponent {
        name: "user_picture".into(),
        formatter: Some(text(options, "type")),
        label: text(options, "label"),
        settings,
        third_party_settings: match options.get("third_party_settings") {
            Some(Value::Array(t)) => t.clone(),
            _ => PhpArray::new(),
        },
        weight: options.get("weight").cloned().unwrap_or(Value::Int(0)),
        region: text(options, "region"),
    };
    let mut field_settings = match field_storage.get("settings") {
        Some(Value::Array(s)) => s.clone(),
        _ => PhpArray::new(),
    };
    if let Some(Value::Array(s)) = field.get("settings") {
        for (k, v) in s.iter() {
            field_settings.insert(k.clone(), v.clone());
        }
    }
    let label = text(&field, "label");
    let truthy = |v: Option<&Value>| v.is_some_and(|v| !rupal_render::markup::php_empty(v));
    let info = rupal_field::entity_view::FieldViewInfo {
        label: &label,
        field_type: "image",
        translatable: truthy(field.get("translatable"))
            && truthy(field_storage.get("translatable")),
        multiple: field_storage
            .get("cardinality")
            .is_none_or(|c| !matches!(c, Value::Int(1)) && c.as_str() != Some("1")),
        entity_type: "user",
        bundle: "user",
        object: &Value::Null,
        langcode: "en",
        view_mode,
    };
    let env = PictureEnvironment { uid, files, styles };
    let fctx = rupal_field::formatter::FormatterContext {
        field_type: "image",
        field_settings: &field_settings,
        item_langcode: "en",
        entity_is_new: false,
        env: &env,
    };
    let mut element = rupal_field::entity_view::field_view(&component, &info, fctx, &items)
        .map_err(|e| PageError::NotImplemented(format!("user view: {e}")))?;
    resolve_urls(&mut element);
    if element.is_empty() {
        return Ok(None);
    }
    element.insert("#weight", component.weight.clone());
    Ok(Some(element))
}

/// `UserViewBuilder::view($user, $view_mode)` + `EntityViewController::view()`.
///
/// # Errors
///
/// [`PageError::NotImplemented`] for components that are not ported
/// (a user picture, `member_for`, other fields).
/// `layout_builder`: the module is enabled (its
/// `hook_entity_build_defaults_alter()` adds `route.name.is_layout_builder_ui`).
pub async fn view_user(
    conn: &rupal_database::Connection,
    user: &UserView,
    view_mode: &str,
    layout_builder: bool,
) -> Result<Element, PageError> {
    let uid = i64::try_from(user.uid).unwrap_or(i64::MAX);
    let mut components = Vec::new();
    for (component, options) in display_components(conn, view_mode).await? {
        match component.as_str() {
            "user_picture" => {
                if let Some(e) = picture_component(conn, user, &options, view_mode).await? {
                    components.push(("user_picture", e));
                }
            }
            other => {
                return Err(PageError::NotImplemented(format!(
                    "user view: component {other}"
                )));
            }
        }
    }
    // EntityViewBuilder::getBuildDefaults().
    let mut build = PhpArray::new();
    build.insert("#user", Value::Int(uid));
    build.insert("#view_mode", Value::str(view_mode));
    let mut cache = PhpArray::new();
    let mut tags = PhpArray::new();
    tags.push(Value::str("user_view"));
    tags.push(Value::str(&format!("user:{uid}")));
    cache.insert("tags", Value::Array(tags));
    let mut contexts = PhpArray::new();
    if layout_builder {
        contexts.push(Value::str("route.name.is_layout_builder_ui"));
    }
    cache.insert("contexts", Value::Array(contexts));
    cache.insert("max-age", Value::Int(-1));
    // The render cache keys (golden: `entity_view:user:1:full:…` in
    // `cache_render` of the reference site).
    let mut keys = PhpArray::new();
    for k in ["entity_view", "user", &uid.to_string(), view_mode] {
        keys.push(Value::str(k));
    }
    cache.insert("keys", Value::Array(keys));
    cache.insert("bin", Value::str("render"));
    build.insert("#cache", Value::Array(cache));
    build.insert("#theme", Value::str("user"));
    let mut params = PhpArray::new();
    params.insert("user", Value::Int(uid));
    let mut metadata = PhpArray::new();
    metadata.insert("changed", Value::Int(user.changed));
    let mut link = PhpArray::new();
    link.insert("route_parameters", Value::Array(params));
    link.insert("metadata", Value::Array(metadata));
    let mut contextual = PhpArray::new();
    contextual.insert("user", Value::Array(link));
    build.insert("#contextual_links", Value::Array(contextual));
    build.insert("#entity_type", Value::str("user"));
    for (name, e) in components {
        build.insert(name, Value::Array(e));
    }
    Ok(Element::from_php(&build)?)
}

/// `UserThemeHooks::preprocessUser()` (initial preprocess of `user`), and
/// the `user` part of `ContextualThemeHooks::preprocess()` (the
/// `contextual-region` class; the placeholder in `title_suffix` is not
/// printed by the templates of the user page).
pub fn register_preprocess(registry: &mut PreprocessRegistry, ctx: &Arc<PageContext>) {
    let contextual =
        ctx.module_exists("contextual") && ctx.account.has_permission("access contextual links");
    registry.register(
        "Drupal\\user\\Hook\\UserThemeHooks:preprocessUser",
        move |v, _| {
            let elements = match v.get("elements") {
                Some(Value::Array(e)) => e.clone(),
                _ => PhpArray::new(),
            };
            v.insert(
                "user",
                elements.get("#user").cloned().unwrap_or(Value::Null),
            );
            let mut content = match v.get("content") {
                Some(Value::Array(c)) => c.clone(),
                _ => PhpArray::new(),
            };
            for (k, child) in elements.iter() {
                if !k.to_php_string().starts_with(b"#") {
                    content.insert(k.clone(), child.clone());
                }
            }
            if !content.is_empty() {
                v.insert("content", Value::Array(content));
            }
            if contextual
                && elements
                    .get("#contextual_links")
                    .is_some_and(|l| !rupal_render::markup::php_empty(l))
            {
                let mut attrs = match v.get("attributes") {
                    Some(a @ Value::Object(_)) => attribute_array(a).unwrap_or_default(),
                    Some(Value::Array(a)) => a.clone(),
                    _ => PhpArray::new(),
                };
                match attrs.get_mut("class") {
                    Some(Value::Array(c)) => {
                        c.push(Value::str("contextual-region"));
                    }
                    _ => {
                        let mut c = PhpArray::new();
                        c.push(Value::str("contextual-region"));
                        attrs.insert("class", Value::Array(c));
                    }
                }
                v.insert("attributes", attribute_value(attrs));
            }
        },
    );
}
