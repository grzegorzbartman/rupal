//! Render element types (`#type`): `ElementInfoManager::getInfo()` and the
//! core render elements of `Drupal\Core\Render\Element` that do not belong
//! to the Form API: `html_tag`, `container`, `link`, `status_messages`,
//! `page`, `html`, `inline_template`.
//!
//! Element info is PHP-shaped ([`PhpArray`]) because `$element += $info`
//! and `hook_element_info_alter()` work on that shape. Callbacks in the info
//! are names in the [`CallbackRegistry`].

use crate::markup::{RenderString, php_empty, scalar_to_string};
use crate::php_json::array_from_json;
use crate::placeholder::{BIG_PIPE_STRATEGY, create_placeholder};
use crate::{CallbackRegistry, Element, RenderError};
use indexmap::IndexMap;
use rupal_php_compat::{PhpArray, Value};
use serde_json::json;

/// `HtmlTag::preRenderHtmlTag`
pub const HTML_TAG_PRE_RENDER: &str = "Drupal\\Core\\Render\\Element\\HtmlTag::preRenderHtmlTag";
/// `Container::preRenderGroup`
pub const CONTAINER_PRE_RENDER_GROUP: &str =
    "Drupal\\Core\\Render\\Element\\Container::preRenderGroup";
/// `Container::preRenderContainer`
pub const CONTAINER_PRE_RENDER: &str =
    "Drupal\\Core\\Render\\Element\\Container::preRenderContainer";
/// `Link::preRenderLink`
pub const LINK_PRE_RENDER: &str = "Drupal\\Core\\Render\\Element\\Link::preRenderLink";
/// `StatusMessages::generatePlaceholder`
pub const STATUS_MESSAGES_PRE_RENDER: &str =
    "Drupal\\Core\\Render\\Element\\StatusMessages::generatePlaceholder";
/// `StatusMessages::renderMessages` (lazy builder)
pub const STATUS_MESSAGES_RENDER: &str =
    "Drupal\\Core\\Render\\Element\\StatusMessages::renderMessages";
/// `InlineTemplate::preRenderInlineTemplate`
pub const INLINE_TEMPLATE_PRE_RENDER: &str =
    "Drupal\\Core\\Render\\Element\\InlineTemplate::preRenderInlineTemplate";
/// `Pager::preRenderPager`
pub const PAGER_PRE_RENDER: &str = "Drupal\\Core\\Render\\Element\\Pager::preRenderPager";

/// `ComponentElement::preRenderComponent` (registered by rupal-theme).
pub const COMPONENT_PRE_RENDER: &str =
    "Drupal\\Core\\Render\\Element\\ComponentElement::preRenderComponent";
/// `Icon::preRenderIcon` (registered by rupal-theme).
pub const ICON_PRE_RENDER: &str = "Drupal\\Core\\Render\\Element\\Icon::preRenderIcon";

/// `HtmlTag::$voidElements`.
const VOID_ELEMENTS: [&str; 22] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "keygen", "link", "meta", "param",
    "source", "track", "wbr", "rect", "circle", "polygon", "ellipse", "stop", "use", "path",
];

/// `plugin.manager.element_info`: element info per `#type`.
#[derive(Debug, Clone, Default)]
pub struct ElementInfoManager {
    info: IndexMap<String, PhpArray>,
}

impl ElementInfoManager {
    /// No element types.
    pub fn empty() -> Self {
        Self::default()
    }

    /// The core render elements (before `hook_element_info_alter()`).
    pub fn with_core() -> Self {
        let mut m = Self::default();
        let core = [
            (
                "html_tag",
                json!({"#pre_render": [HTML_TAG_PRE_RENDER], "#attributes": [], "#value": null}),
            ),
            (
                "container",
                json!({
                    "#optional": false,
                    "#process": [
                        "Drupal\\Core\\Render\\Element\\Container::processGroup",
                        "Drupal\\Core\\Render\\Element\\Container::processContainer"
                    ],
                    "#pre_render": [CONTAINER_PRE_RENDER_GROUP, CONTAINER_PRE_RENDER],
                    "#theme_wrappers": ["container"]
                }),
            ),
            ("link", json!({"#pre_render": [LINK_PRE_RENDER]})),
            (
                "status_messages",
                json!({"#display": null, "#pre_render": [STATUS_MESSAGES_PRE_RENDER], "#include_fallback": false}),
            ),
            ("page", json!({"#theme": "page", "#title": ""})),
            ("html", json!({"#theme": "html"})),
            (
                "inline_template",
                json!({"#pre_render": [INLINE_TEMPLATE_PRE_RENDER], "#template": "", "#context": []}),
            ),
            (
                "pager",
                json!({
                    "#pre_render": [PAGER_PRE_RENDER],
                    "#theme": "pager",
                    "#element": 0,
                    "#pagination_heading_level": "h4",
                    "#parameters": [],
                    "#quantity": 9,
                    "#tags": [],
                    "#route_name": "<none>"
                }),
            ),
            (
                "component",
                json!({
                    "#pre_render": [COMPONENT_PRE_RENDER],
                    "#component": "",
                    "#variant": "",
                    "#props": [],
                    "#slots": [],
                    "#propsAlter": [],
                    "#slotsAlter": []
                }),
            ),
            (
                "icon",
                json!({"#pre_render": [ICON_PRE_RENDER], "#pack_id": "", "#icon_id": "", "#settings": []}),
            ),
        ];
        for (name, info) in core {
            m.register(name, array_from_json(&info).unwrap_or_default());
        }
        m
    }

    /// Registers an element type (an `#[RenderElement]` plugin's
    /// `getInfo()`); `#type` is added as in `buildInfo()`.
    pub fn register(&mut self, type_: &str, mut info: PhpArray) {
        info.insert("#type", Value::str(type_));
        self.info.insert(type_.to_owned(), info);
    }

    /// `hook_element_info_alter(&$info)`.
    pub fn alter(&mut self, f: impl FnOnce(&mut IndexMap<String, PhpArray>)) {
        f(&mut self.info);
    }

    /// `getInfo($type)`: the defaults plus `#defaults_loaded`.
    pub fn get_info(&self, type_: &str) -> PhpArray {
        let mut info = self.info.get(type_).cloned().unwrap_or_default();
        info.insert("#defaults_loaded", Value::Bool(true));
        info
    }

    /// The registered types.
    pub fn types(&self) -> impl Iterator<Item = &str> {
        self.info.keys().map(String::as_str)
    }
}

/// `new Attribute($attributes)` rendered (`Drupal\Core\Template\Attribute`).
pub fn render_attributes(attributes: &PhpArray) -> String {
    let json = crate::php_json::array_to_json(attributes);
    let value = rupal_twig::value_from_json(&json);
    rupal_twig::Attribute::from_value(&value).render_html()
}

fn pre_render_html_tag(
    mut el: Element,
    protocols: &rupal_component::url_helper::AllowedProtocols,
) -> Result<Element, RenderError> {
    let tag = el
        .props
        .get("#tag")
        .and_then(scalar_to_string)
        .unwrap_or_default();
    let attributes = el
        .attributes
        .as_ref()
        .map(render_attributes)
        .unwrap_or_default();
    let escaped = rupal_component::html::escape(&tag);
    let mut open = format!("<{escaped}{attributes}");
    let mut close = format!("</{escaped}>\n");
    if VOID_ELEMENTS.contains(&tag.as_str()) {
        open.push_str(" />");
        close = "\n".into();
    } else {
        open.push('>');
        let value = el.props.get("#value").cloned().unwrap_or(Value::Null);
        el.markup = Some(match &value {
            Value::Null => RenderString::plain(""),
            v => match RenderString::from_value(v) {
                Some(RenderString::Markup(s)) => RenderString::Markup(s),
                Some(RenderString::Plain(s)) => {
                    RenderString::markup(rupal_component::xss::filter_admin(&s, protocols))
                }
                None => RenderString::plain(""),
            },
        });
    }
    let prefix = match &el.prefix {
        Some(p) => format!("{}{open}", p.as_str()),
        None => open,
    };
    let mut suffix = match &el.suffix {
        Some(s) => format!("{close}{}", s.as_str()),
        None => close,
    };
    let mut prefix = prefix;
    if el.props.get("#noscript").is_some_and(|v| !php_empty(v)) {
        prefix = format!("<noscript>{prefix}");
        suffix.push_str("</noscript>");
    }
    el.prefix = Some(RenderString::markup(prefix));
    el.suffix = Some(RenderString::markup(suffix));
    Ok(el)
}

fn pre_render_group(el: Element) -> Result<Element, RenderError> {
    // Groups need the Form API (#parents, #groups from processGroup()).
    // Without them PHP returns the element unchanged.
    Ok(el)
}

fn pre_render_container(mut el: Element) -> Result<Element, RenderError> {
    let printed = el.printed.unwrap_or(false);
    let optional = el.props.get("#optional").is_some_and(|v| !php_empty(v));
    if !printed && optional && el.visible_children().is_empty() {
        el.set_prop("#printed", &Value::Bool(true))?;
    }
    Ok(el)
}

fn pre_render_link(el: Element) -> Result<Element, RenderError> {
    // `#url` objects (Url, link generator) and `#ajax` are not ported yet.
    if el.props.get("#url").is_some_and(|v| !php_empty(v)) {
        return Err(RenderError::Callback {
            name: LINK_PRE_RENDER.into(),
            message: "#url needs the Url and link generator ports".into(),
        });
    }
    Ok(el)
}

fn generate_status_messages_placeholder(el: Element) -> Result<Element, RenderError> {
    let display = el.props.get("#display").cloned().unwrap_or(Value::Null);
    let mut build = Element::new();
    let mut lb = PhpArray::new();
    lb.push(Value::str(STATUS_MESSAGES_RENDER));
    let mut args = PhpArray::new();
    args.push(display);
    lb.push(Value::Array(args));
    build.set_prop("#lazy_builder", &Value::Array(lb))?;
    build.set_prop("#create_placeholder", &Value::Bool(true))?;
    let mut deny = PhpArray::new();
    deny.insert(BIG_PIPE_STRATEGY, Value::Bool(true));
    build.set_prop("#placeholder_strategy_denylist", &Value::Array(deny))?;
    let placeholder = create_placeholder(&build);
    if el
        .props
        .get("#include_fallback")
        .is_some_and(|v| !php_empty(v))
    {
        let mut out = Element::new();
        out.set_child(
            "fallback",
            Element {
                markup: Some(RenderString::plain(
                    "<div data-drupal-messages-fallback class=\"hidden\"></div>",
                )),
                ..Element::default()
            },
        );
        out.set_child("messages", placeholder);
        return Ok(out);
    }
    Ok(placeholder)
}

/// Registers the callbacks of the core render elements.
pub fn register_core_callbacks(r: &mut CallbackRegistry) {
    r.pre_render(HTML_TAG_PRE_RENDER, |el, renderer| {
        pre_render_html_tag(el, renderer.protocols())
    });
    r.pre_render(CONTAINER_PRE_RENDER_GROUP, |el, _| pre_render_group(el));
    r.pre_render(CONTAINER_PRE_RENDER, |el, _| pre_render_container(el));
    r.pre_render(LINK_PRE_RENDER, |el, _| pre_render_link(el));
    r.pre_render(STATUS_MESSAGES_PRE_RENDER, |el, _| {
        generate_status_messages_placeholder(el)
    });
    // The messenger is not ported: no messages, an empty render array.
    r.lazy_builder_sync(STATUS_MESSAGES_RENDER, |_| Ok(Element::new()));
    // Pager::preRenderPager(): the page of this pager varies the output.
    r.pre_render(PAGER_PRE_RENDER, |mut el, _| {
        let element = el
            .props
            .get("#element")
            .and_then(scalar_to_string)
            .unwrap_or_else(|| "0".to_owned());
        let mut cache = el.cache.take().unwrap_or_default();
        cache
            .contexts
            .get_or_insert_with(Vec::new)
            .push(format!("url.query_args.pagers:{element}"));
        if !cache.order.iter().any(|k| k == "contexts") {
            cache.order.push("contexts".to_owned());
        }
        el.cache = Some(cache);
        Ok(el)
    });
    r.pre_render(INLINE_TEMPLATE_PRE_RENDER, |mut el, renderer| {
        let template = el
            .props
            .get("#template")
            .and_then(scalar_to_string)
            .unwrap_or_default();
        let context = el
            .props
            .get("#context")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let markup = renderer.theme().render_inline(&template, &context)?;
        el.markup = Some(RenderString::markup(markup));
        Ok(el)
    });
}
