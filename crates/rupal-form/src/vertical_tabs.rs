//! The `vertical_tabs` element (`Drupal\Core\Render\Element\VerticalTabs`)
//! and default_admin's `ThemeHooks::verticalTabs()` pre-render.
//!
//! `processVerticalTabs()` injects a `details` child `group` with the same
//! `#parents`: its `processGroup()` marks the group as existing, and its
//! `preRenderGroup()` pulls the members (`#group` = the tabs' key) in as
//! children. The members' own `preRenderGroup()` marks them printed at
//! their original place.

use rupal_php_compat::{PhpArray, Value};
use rupal_render::ElementInfoManager;

use crate::builder::{BuildContext, FormCallbacks};
use crate::php::{self, children, get, set, t, to_str};
use crate::state::FormState;

/// `VerticalTabs::processVerticalTabs`.
pub const PROCESS: &str = "Drupal\\Core\\Render\\Element\\VerticalTabs::processVerticalTabs";
/// `VerticalTabs::preRenderVerticalTabs`.
pub const PRE_RENDER: &str = "Drupal\\Core\\Render\\Element\\VerticalTabs::preRenderVerticalTabs";
/// default_admin's `ThemeHooks::verticalTabs`.
pub const DEFAULT_ADMIN_PRE_RENDER: &str = "Drupal\\default_admin\\Hook\\ThemeHooks::verticalTabs";

/// `VerticalTabs::getInfo()`.
pub fn register_info(info: &mut ElementInfoManager) {
    let mut el = PhpArray::new();
    el.insert("#default_tab", Value::str(""));
    el.insert("#process", php::list(&[PROCESS]));
    el.insert("#pre_render", php::list(&[PRE_RENDER]));
    el.insert(
        "#theme_wrappers",
        php::list(&["vertical_tabs", "form_element"]),
    );
    info.register("vertical_tabs", el);
}

/// default_admin's `hook_element_info_alter()` for `vertical_tabs`: its
/// pre-render after the core one.
pub fn default_admin_alter(info: &mut ElementInfoManager) {
    info.alter(|types| {
        if let Some(vt) = types.get_mut("vertical_tabs") {
            php::push(vt, "#pre_render", Value::str(DEFAULT_ADMIN_PRE_RENDER));
        }
    });
}

/// Registers the `#process` callback.
pub fn register(c: &mut FormCallbacks) {
    c.process("core::processVerticalTabs", process);
}

/// `VerticalTabs::processVerticalTabs()`.
fn process(
    mut el: PhpArray,
    state: &mut FormState,
    _build: &mut BuildContext,
) -> crate::Result<PhpArray> {
    if matches!(get(&el, "#access"), Some(v) if rupal_render::markup::php_empty(v)) {
        return Ok(el);
    }
    let parents = php::arr(&el, "#parents");
    let mut group = PhpArray::new();
    group.insert("#type", Value::str("details"));
    group.insert("#theme_wrappers", Value::Array(PhpArray::new()));
    group.insert("#parents", Value::Array(parents.clone()));
    set(&mut el, "group", Value::Array(group));
    if !php::isset(&el, "#title") {
        set(&mut el, "#title", t("Vertical Tabs", &[]));
        set(&mut el, "#title_display", Value::str("invisible"));
    }
    php::push(
        php::arr_mut(&mut el, "#attached"),
        "library",
        Value::str(rupal_template::library_map::core::DRUPAL_VERTICAL_TABS),
    );
    let name = parents
        .iter()
        .map(|(_, v)| to_str(v))
        .collect::<Vec<_>>()
        .join("__");
    let key = format!("{name}__active_tab");
    if let Some(v) = state.get_value(&key).cloned() {
        set(&mut el, "#default_tab", v);
    }
    let default_tab = get(&el, "#default_tab").cloned().unwrap_or(Value::str(""));
    let mut hidden = PhpArray::new();
    hidden.insert("#type", Value::str("hidden"));
    hidden.insert("#default_value", default_tab);
    let mut attrs = PhpArray::new();
    attrs.insert("class", php::list(&["vertical-tabs__active-tab"]));
    hidden.insert("#attributes", Value::Array(attrs));
    set(&mut el, &key, Value::Array(hidden));
    if !state.clean_value_keys.contains(&key) {
        state.clean_value_keys.push(key);
    }
    Ok(el)
}

/// `Element::isVisibleElement()`.
fn is_visible(el: &PhpArray) -> bool {
    let hidden_type = matches!(
        get(el, "#type").map(to_str).as_deref(),
        Some("value" | "hidden" | "token")
    );
    !hidden_type && get(el, "#access").is_none_or(|v| !rupal_render::markup::php_empty(v))
}

/// `VerticalTabs::preRenderVerticalTabs()`: an empty group is not printed.
pub fn pre_render(mut el: PhpArray) -> PhpArray {
    let group = php::implode_parents(&php::parents(&el));
    let members = php::arr(&php::arr(&php::arr(&el, "group"), "#groups"), &group);
    let visible = children(&members, false)
        .into_iter()
        .any(|k| match members.get(k) {
            Some(Value::Array(c)) => is_visible(c),
            _ => false,
        });
    if !visible {
        set(&mut el, "#printed", Value::Bool(true));
    }
    el
}

/// default_admin's `ThemeHooks::verticalTabs()`: the member details get
/// the `vertical-tabs__item` classes (first, last) and
/// `#vertical_tab_item` (theme suggestion `details__vertical_tabs`).
pub fn default_admin_pre_render(mut el: PhpArray) -> PhpArray {
    let Some(Value::Array(group)) = el.get("group") else {
        return el;
    };
    let is_details = php::str_of(group, "#type") == "details";
    let Some(Value::Array(groups)) = group.get("#groups") else {
        return el;
    };
    if !is_details {
        return el;
    }
    let mut groups = groups.clone();
    let key = php::implode_parents(&php::parents(&el));
    let mut last: Option<rupal_php_compat::ArrayKey> = None;
    if let Some(Value::Array(members)) = groups.get_mut(key.as_str()) {
        let mut first = true;
        for child in children(members, true) {
            let Some(Value::Array(m)) = members.get_mut(child.clone()) else {
                continue;
            };
            if php::str_of(m, "#type") == "details" {
                let attrs = php::arr_mut(m, "#attributes");
                php::push(attrs, "class", Value::str("vertical-tabs__item"));
                if first {
                    php::push(attrs, "class", Value::str("vertical-tabs__item--first"));
                    first = false;
                }
                set(m, "#vertical_tab_item", Value::Bool(true));
                last = Some(child);
            }
        }
        if let Some(l) = &last
            && let Some(Value::Array(m)) = members.get_mut(l.clone())
        {
            php::push(
                php::arr_mut(m, "#attributes"),
                "class",
                Value::str("vertical-tabs__item--last"),
            );
        }
    }
    if let Some(Value::Array(g)) = el.get_mut("group") {
        g.insert("#groups", Value::Array(groups));
    }
    php::push(
        php::arr_mut(&mut el, "#attributes"),
        "class",
        Value::str("vertical-tabs__items"),
    );
    el
}
