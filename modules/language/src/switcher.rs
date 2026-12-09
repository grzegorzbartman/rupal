//! The language switcher: `LanguageBlock` (`language_block:<type>`) and
//! `LanguageNegotiationUrl::getLanguageSwitchLinks()`.

use std::borrow::Cow;

use rupal_page::PageError;
use rupal_page::blocks::{Block, BlockBuildContext, BlockDefinition, BlockKind, BlockPlugin};
use rupal_page::context::PageContext;
use rupal_page::hooks::{RequestCallbacks, RequestCallbacksArgs};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, Derivative, DeriveArgs, PluginError, plugin};
use rupal_render::Element;
use rupal_routing::Url;

use crate::language::LanguageList;

/// `Drupal\language\Plugin\Derivative\LanguageBlock`: one block per
/// configurable language type (`language_interface`; the content type when
/// it is configurable). The block label of a single configurable type is
/// "Language switcher".
fn derivatives(args: DeriveArgs<'_, Block>) -> Result<Vec<Derivative<Block>>, PluginError> {
    Ok([
        ("language_interface", "Language switcher"),
        ("language_content", "Language switcher (Content)"),
    ]
    .into_iter()
    .map(|(id, label)| Derivative {
        id: id.to_owned(),
        definition: BlockDefinition {
            admin_label: Cow::Borrowed(label),
            ..args.base.clone()
        },
    })
    .collect())
}

/// `LanguageBlock` (`language_block`).
#[plugin(Block, id = "language_block", deriver = derivatives, definition = BlockDefinition {
    admin_label: Cow::Borrowed("Language switcher"),
    provider: Cow::Borrowed("language"),
    kind: BlockKind::Normal,
})]
#[derive(Debug)]
pub struct LanguageBlock {
    language_type: String,
}

impl CreatePlugin<Block> for LanguageBlock {
    fn create(args: CreateArgs<'_, Block>) -> Result<Self, PluginError> {
        let id = args.plugin_id.to_string();
        Ok(Self {
            language_type: id
                .split_once(':')
                .map_or_else(|| "language_interface".to_owned(), |(_, d)| d.to_owned()),
        })
    }
}

/// The URL of the switcher links: `<front>` on the front page and on
/// pages without a route match, else `Url::fromRouteMatch()`.
fn switch_url(page: &PageContext) -> Url {
    let route = page.request.main_route.as_deref();
    if page.request.is_front {
        return Url::from_route("<front>", PhpArray::new(), PhpArray::new());
    }
    match route {
        Some(name) if page.request.status == 200 => {
            let mut params = PhpArray::new();
            for (k, v) in &page.request.raw_parameters {
                params.insert(ArrayKey::php(k.as_bytes()), Value::str(v));
            }
            Url::from_route(name, params, PhpArray::new())
        }
        // An exception sub-request: the route match is the error route.
        _ => Url::from_route(&page.request.route, PhpArray::new(), PhpArray::new()),
    }
}

/// `LanguageNegotiationUrl::getLanguageSwitchLinks()`: one link per
/// language of `getNativeLanguages()` with the current query.
pub fn switch_links(page: &PageContext, languages: &LanguageList, url: &Url) -> PhpArray {
    let mut query = PhpArray::new();
    for (k, v) in &page.request.query {
        query.insert(ArrayKey::php(k.as_bytes()), Value::str(v));
    }
    let mut links = PhpArray::new();
    for language in languages.configurable() {
        let mut link = PhpArray::new();
        link.insert("url", rupal_theme::values::url_value(url));
        link.insert("title", Value::str(&language.name));
        link.insert("language", Value::str(&language.id));
        let mut class = PhpArray::new();
        class.push(Value::str("language-link"));
        let mut attributes = PhpArray::new();
        attributes.insert("class", Value::Array(class));
        link.insert("attributes", Value::Array(attributes));
        link.insert("query", Value::Array(query.clone()));
        links.insert(language.id.as_str(), Value::Array(link));
    }
    links
}

impl BlockPlugin for LanguageBlock {
    fn create_placeholder(&self) -> bool {
        true
    }

    /// The contexts that `build()` adds (`url.path`, `url.query_args`,
    /// `url.site`, `languages:<type>`): Rupal's render cache keys a lazy
    /// block by the plugin's contexts, it has no cache redirect for the
    /// contexts that the build bubbles.
    fn cache_contexts(&self) -> Vec<String> {
        vec![
            "url.path".into(),
            "url.query_args".into(),
            "url.site".into(),
            format!("languages:{}", self.language_type),
        ]
    }

    /// The links depend on the request (path, query): Rupal's dynamic page
    /// cache stores lazy block builds, so the links are a request-bound
    /// `#lazy_builder` child ([`links_element`]); the wrapper class stays
    /// on the build for `BlockViewBuilder`.
    fn build(&self, ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        let page = ctx.page;
        let mut build = Element::new();
        // The URL method is the only language switcher ported (the session
        // method is one too).
        if page.request.language.multilingual {
            let mut class = PhpArray::new();
            class.push(Value::str("language-switcher-language-url"));
            let mut wrapper = PhpArray::new();
            wrapper.insert("class", Value::Array(class));
            build.set_prop("#wrapper_attributes", &Value::Array(wrapper))?;
            let mut lb = PhpArray::new();
            lb.push(Value::str(LINKS_CALLBACK));
            let mut args = PhpArray::new();
            args.push(Value::str(&self.language_type));
            lb.push(Value::Array(args));
            let mut links = PhpArray::new();
            links.insert("#lazy_builder", Value::Array(lb));
            build.set_child(ArrayKey::from("links"), Element::from_php(&links)?);
        }
        build.cache_mut().contexts = Some(self.cache_contexts());
        Ok(build)
    }
}

/// The request-bound lazy builder of the switcher links.
pub const LINKS_CALLBACK: &str = "rupal:language_block:links";

/// `LanguageBlock::build()`: the `links__language_block` element of the
/// current request.
///
/// # Errors
///
/// A render array error.
pub fn links_element(page: &PageContext) -> Result<Element, PageError> {
    let languages = LanguageList::from_config(&page.config.objects);
    let url = switch_url(page);
    let links = switch_links(page, &languages, &url);
    let mut build = Element::new();
    build.theme = Some("links__language_block".into());
    build.set_prop("#links", &Value::Array(links))?;
    build.set_prop("#set_active_class", &Value::Bool(true))?;
    Ok(build)
}

/// Registers [`LINKS_CALLBACK`] for this request.
#[rupal_hook::hook(RequestCallbacks)]
pub fn request_callbacks(args: &mut RequestCallbacksArgs<'_>) {
    let page = std::sync::Arc::clone(args.ctx);
    args.callbacks.lazy_builder_sync(LINKS_CALLBACK, move |_| {
        links_element(&page).map_err(|e| rupal_render::RenderError::Callback {
            name: LINKS_CALLBACK.into(),
            message: e.to_string(),
        })
    });
}
