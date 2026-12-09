//! The umami theme of the demo_umami profile (`core/profiles/demo_umami/
//! themes/umami`): its theme registry data (no
//! `hook_theme()`; the preprocess hooks of `UmamiHooks`), the preprocess
//! callbacks and the theme suggestion alters.
//!
//! Ported: `preprocessHtml()`, `preprocessField()`,
//! `themeSuggestionsFieldAlter()`, `preprocessBlock()`,
//! `themeSuggestionsBlockAlter()`, `preprocessBlockBundleBannerBlock()`,
//! `preprocessBlockBundleFooterPromoBlock()`, `preprocessBreadcrumb()`,
//! `preprocessMenuLocalTask()`, `preprocessLinks()`. The recipe's
//! `related_recipes` view (`preprocessNodeRecipeFull()`) is registered by
//! the views module (it builds a view). Not ported (admin forms of the
//! media library and the image widget, which umami does not show to
//! anonymous users): `preprocessLinksMediaLibraryMenu()`,
//! `preprocessImageWidget()`, `formAlter()`; their names are listed, so a
//! call is recorded as a missing preprocess callback.

use std::sync::Arc;

use rupal_component::html::get_class;
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_render::markup::php_empty;
use rupal_theme::PreprocessRegistry;
use rupal_theme::hook_theme::ExtensionTheme;
use rupal_theme::values::{attribute_array, attribute_value};

use crate::context::PageContext;
use crate::themes::{attrs_of, element_of, is_numeric, push_class, push_link_class};

rupal_theme::register_extension_theme!(theme "umami", registration);

/// The theme name.
pub const THEME: &str = "umami";

/// The views that umami's preprocess embeds (`preprocessNodeRecipeFull()`:
/// `related_recipes`): rupal-http loads their config for umami pages.
pub const EMBEDDED_VIEWS: &[&str] = &["related_recipes"];

/// The umami theme: no `hook_theme()`, the preprocess hooks of
/// `UmamiHooks`.
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: Vec::new(),
        preprocess: [
            "preprocess_html",
            "preprocess_field",
            "preprocess_node__recipe__full",
            "preprocess_block",
            "preprocess_block__bundle__banner_block",
            "preprocess_block__bundle__footer_promo_block",
            "preprocess_breadcrumb",
            "preprocess_menu_local_task",
            "preprocess_links__media_library_menu",
            "preprocess_image_widget",
            "preprocess_links",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        registry_alter: None,
    }
}

/// `$variables[$key]['class'][] = $class` on an `Attribute` variable.
pub(crate) fn add_attribute_class(v: &mut PhpArray, key: &str, class: &str) {
    let mut attrs = attrs_of(v, key);
    push_class(&mut attrs, class);
    v.insert(key, attribute_value(attrs));
}

/// The bundle of `$variables['elements']['content']['#block_content']`.
fn block_content_bundle(v: &PhpArray) -> Option<String> {
    let elements = element_of(v, "elements");
    let content = element_of(&elements, "content");
    match content.get("#block_content") {
        Some(Value::Object(o)) => o
            .prop("type")
            .map(crate::context::php_text)
            .or_else(|| Some(String::new())),
        _ => None,
    }
}

/// `$variables['content']['field_content_link'][$key]['#attributes']
/// ['class'][] = $class` for each child.
fn add_content_link_classes(v: &mut PhpArray, classes: &[&str]) {
    let Some(Value::Array(content)) = v.get_mut("content") else {
        return;
    };
    let Some(Value::Array(field)) = content.get_mut("field_content_link") else {
        return;
    };
    for (k, child) in field.iter_mut() {
        if matches!(k, ArrayKey::Str(s) if s.starts_with(b"#")) {
            continue;
        }
        let Value::Array(item) = child else {
            continue;
        };
        let attrs = item.entry("#attributes");
        if !matches!(attrs, Value::Array(_)) {
            *attrs = Value::Array(PhpArray::new());
        }
        if let Value::Array(a) = attrs {
            for class in classes {
                push_class(a, class);
            }
        }
    }
}

/// Registers the umami preprocess callbacks (`umami_preprocess_*`).
pub fn register_preprocess(registry: &mut PreprocessRegistry, ctx: &Arc<PageContext>) {
    // preprocessHtml(): a sidebar class when the sidebar has content.
    registry.register("umami_preprocess_html", |v, _| {
        let page = element_of(v, "page");
        let sidebar = page.get("sidebar").is_some_and(|s| !php_empty(s));
        if sidebar {
            add_attribute_class(v, "attributes", "two-columns");
            let attached = v.entry("#attached");
            if !matches!(attached, Value::Array(_)) {
                *attached = Value::Array(PhpArray::new());
            }
            if let Value::Array(a) = attached {
                let library = a.entry("library");
                if !matches!(library, Value::Array(_)) {
                    *library = Value::Array(PhpArray::new());
                }
                if let Value::Array(l) = library {
                    l.push(Value::str("umami/two-columns"));
                }
            }
        } else {
            add_attribute_class(v, "attributes", "one-column");
        }
    });
    // preprocessField(): the meta style classes of three fields.
    registry.register("umami_preprocess_field", |v, _| {
        let element = element_of(v, "element");
        let text = |k: &str| {
            element
                .get(k)
                .map(crate::context::php_text)
                .unwrap_or_default()
        };
        if element.get("#field_name").is_none() {
            return;
        }
        let name = text("#field_name");
        if matches!(
            name.as_str(),
            "field_recipe_category" | "field_tags" | "field_difficulty"
        ) {
            add_attribute_class(v, "attributes", "label-items");
            if text("#view_mode") == "card" && name == "field_difficulty" {
                add_attribute_class(v, "attributes", "umami-card__label-items");
            }
        }
    });
    // preprocessBlock(): the title class and the content block bundle.
    registry.register("umami_preprocess_block", |v, _| {
        add_attribute_class(v, "title_attributes", "block__title");
        if let Some(bundle) = block_content_bundle(v) {
            add_attribute_class(v, "attributes", &get_class(&format!("block-type-{bundle}")));
        }
    });
    registry.register("umami_preprocess_block__bundle__banner_block", |v, _| {
        add_content_link_classes(v, &["button", "button--primary", "banner__button"]);
    });
    registry.register(
        "umami_preprocess_block__bundle__footer_promo_block",
        |v, _| {
            add_content_link_classes(v, &["footer-block__link"]);
        },
    );
    // preprocessBreadcrumb(): the title of the current page, and the `url`
    // cache context.
    let c = Arc::clone(ctx);
    registry.register("umami_preprocess_breadcrumb", move |v, _| {
        v.insert(
            "current_page_title",
            c.request.title.clone().unwrap_or(Value::Null),
        );
        let cache = v.entry("#cache");
        if !matches!(cache, Value::Array(_)) {
            *cache = Value::Array(PhpArray::new());
        }
        if let Value::Array(a) = cache {
            let contexts = a.entry("contexts");
            if !matches!(contexts, Value::Array(_)) {
                *contexts = Value::Array(PhpArray::new());
            }
            if let Value::Array(l) = contexts {
                l.push(Value::str("url"));
            }
        }
    });
    registry.register("umami_preprocess_menu_local_task", |v, _| {
        push_link_class(v, "tabs__link");
    });
    // preprocessLinks(): the keys of `#links` as classes.
    registry.register("umami_preprocess_links", |v, _| {
        let Some(Value::Array(links)) = v.get_mut("links") else {
            return;
        };
        for (k, item) in links.iter_mut() {
            let ArrayKey::Str(key) = k else {
                continue;
            };
            let key = String::from_utf8_lossy(key).into_owned();
            if is_numeric(&key) {
                continue;
            }
            let Value::Array(item) = item else {
                continue;
            };
            let mut attrs = item
                .get("attributes")
                .and_then(attribute_array)
                .unwrap_or_default();
            let class = get_class(&key);
            let present = matches!(attrs.get("class"), Some(Value::Array(c))
                if c.iter().any(|(_, x)| crate::context::php_text(x) == class));
            if !present {
                push_class(&mut attrs, &class);
            }
            item.insert("attributes", attribute_value(attrs));
        }
    });
}

/// The theme suggestion alters of umami.
pub fn suggestions(r: &mut rupal_theme::SuggestionsRegistry) {
    // themeSuggestionsFieldAlter(): a view mode suggestion.
    r.theme_alter("theme_suggestions_field", THEME, |s, v, _| {
        let element = element_of(v, "element");
        if element
            .get("#view_mode")
            .is_none_or(|x| matches!(x, Value::Null))
        {
            return;
        }
        let text = |k: &str| {
            element
                .get(k)
                .map(crate::context::php_text)
                .unwrap_or_default()
        };
        s.push(format!(
            "field__{}__{}__{}__{}",
            text("#entity_type"),
            text("#field_name"),
            text("#bundle"),
            text("#view_mode")
        ));
    });
    // themeSuggestionsBlockAlter(): `block__bundle__<bundle>` at index 1.
    r.theme_alter("theme_suggestions_block", THEME, |s, v, _| {
        if let Some(bundle) = block_content_bundle(v) {
            let at = s.len().min(1);
            s.insert(at, format!("block__bundle__{bundle}"));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_bundle_suggestion_goes_second() {
        let mut r = rupal_theme::SuggestionsRegistry::new();
        suggestions(&mut r);
        let mut object = PhpArray::new();
        object.insert("type", Value::str("banner_block"));
        let mut content = PhpArray::new();
        content.insert(
            "#block_content",
            Value::Object(rupal_php_compat::PhpObject {
                class: rupal_php_compat::ClassName::new(
                    "Drupal\\block_content\\Entity\\BlockContent",
                ),
                props: object,
            }),
        );
        let mut elements = PhpArray::new();
        elements.insert("content", Value::Array(content));
        let mut v = PhpArray::new();
        v.insert("elements", Value::Array(elements));
        let s = r.build("block", None, &v, &[], THEME);
        assert_eq!(s, vec!["block__bundle__banner_block".to_owned()]);
    }
}
