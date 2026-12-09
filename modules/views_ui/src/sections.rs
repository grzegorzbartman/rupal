//! The display sections of `views_ui.form_display` beyond the simple
//! options of [`crate::display_form`]:
//! `DisplayPluginBase::buildOptionsForm()`/`validateOptionsForm()`/
//! `submitOptionsForm()` for the plugin sections (`access`, `cache`,
//! `exposed_form`, `pager`, `style`, `row`) and their `*_options` forms,
//! `link_display`, `exposed_block`, `rendering_language`, `query`, and
//! `PathPluginBase`/`Page` (`path`, `use_admin_theme`).
//!
//! The plugin lists and option defaults are PHP's, dumped for the standard
//! profile (drafted from `tests/fixtures/plugin_info.php` into `src/data/plugin_info.rs`).

use std::collections::HashMap;
use std::sync::OnceLock;

use rupal_form::FormState;
use rupal_form::php::{list, str_of, t, to_str};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_render::markup::markup_value;

use crate::arr;
use crate::edit::EditSite;
use crate::summary::Display;

/// A views plugin of `src/data/plugin_info.rs`.
#[derive(Debug, Clone, Default)]
pub struct PluginDef {
    /// The plugin ID.
    pub id: String,
    /// The title.
    pub title: String,
    /// `display_types` (`None`: every type).
    pub display_types: Option<Vec<String>>,
    /// `base` tables (empty: every base).
    pub base: Vec<String>,
    /// `no_ui`.
    pub no_ui: bool,
    /// `usesOptions()`.
    pub uses_options: bool,
    /// `$plugin->options` after `init()` with no options.
    pub options: PhpArray,
    /// `defineOptions()`: key → `contains` tree (array) or `true`.
    pub definition: PhpArray,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().map(|(_, v)| to_str(v)).collect(),
        _ => Vec::new(),
    }
}

/// The dumped `defineOptions()` (`{key: {default}}` or `{key: {contains}}`)
/// as the definition tree of [`unpack_options`].
fn definition_tree(dump: &PhpArray) -> PhpArray {
    let mut out = PhpArray::new();
    for (k, v) in dump.iter() {
        match v.as_array().and_then(|a| a.get("contains")) {
            Some(Value::Array(c)) => {
                out.insert(k.clone(), Value::Array(definition_tree(c)));
            }
            _ => {
                out.insert(k.clone(), Value::Bool(true));
            }
        }
    }
    out
}

fn plugin_info() -> &'static HashMap<String, Vec<PluginDef>> {
    static INFO: OnceLock<HashMap<String, Vec<PluginDef>>> = OnceLock::new();
    INFO.get_or_init(|| {
        let mut out = HashMap::new();
        let types = crate::data::plugin_info::PLUGIN_INFO.to_array();
        for (kind, defs) in types.iter() {
            let mut list = Vec::new();
            for (_, d) in defs.as_array().map(PhpArray::iter).into_iter().flatten() {
                let Value::Array(d) = d else { continue };
                list.push(PluginDef {
                    id: str_of(d, "id"),
                    title: str_of(d, "title"),
                    display_types: match d.get("display_types") {
                        Some(Value::Array(_)) => Some(strings(d.get("display_types"))),
                        _ => None,
                    },
                    base: strings(d.get("base")),
                    no_ui: d.get("no_ui").is_some_and(rupal_typed_data::php::to_bool),
                    uses_options: d
                        .get("uses_options")
                        .is_some_and(rupal_typed_data::php::to_bool),
                    options: d
                        .get("options")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default(),
                    definition: d
                        .get("definition")
                        .and_then(Value::as_array)
                        .map(definition_tree)
                        .unwrap_or_default(),
                });
            }
            out.insert(rupal_form::php::key_str(kind), list);
        }
        out
    })
}

/// The plugin `id` of a plugin type (`pager`, `style`, ...).
#[must_use]
pub fn plugin_def(kind: &str, id: &str) -> Option<&'static PluginDef> {
    plugin_info().get(kind)?.iter().find(|p| p.id == id)
}

/// `Views::fetchPluginNames($type, $key, $base)`: id → title, `asort()`ed
/// (stable: ties keep the definitions order).
#[must_use]
pub fn fetch_plugin_names(kind: &str, key: Option<&str>, base: &[String]) -> PhpArray {
    let mut plugins: Vec<(&str, String)> = Vec::new();
    for p in plugin_info()
        .get(kind)
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        if let (Some(key), Some(types)) = (key, &p.display_types)
            && !types.iter().any(|t| t == key)
        {
            continue;
        }
        if !p.no_ui
            && (base.is_empty() || p.base.is_empty() || p.base.iter().any(|b| base.contains(b)))
        {
            plugins.push((&p.id, rupal_form::php::to_str(&t(&p.title, &[]))));
        }
    }
    plugins.sort_by(|a, b| a.1.cmp(&b.1));
    let mut out = PhpArray::new();
    for (id, title) in plugins {
        out.insert(id, Value::str(&title));
    }
    out
}

/// `PluginBase::unpackOptions($storage, $options, $definition, $all)`:
/// `definition` holds the defined keys (nested: their `contains`).
pub(crate) fn unpack_options(
    storage: &mut PhpArray,
    options: &PhpArray,
    definition: &PhpArray,
    all: bool,
) {
    for (key, value) in options.iter() {
        let defined = definition.get(key.clone());
        if let Value::Array(value) = value {
            // Arrays with no definition are ignored.
            if !all && defined.is_none() {
                continue;
            }
            if !matches!(storage.get(key.clone()), Some(Value::Array(_))) {
                storage.insert(key.clone(), Value::Array(PhpArray::new()));
            }
            let contains = match defined {
                Some(Value::Array(c)) => c.clone(),
                // A defined option without `contains`: the array as it is.
                Some(_) if !all => {
                    storage.insert(key.clone(), Value::Array(value.clone()));
                    continue;
                }
                _ => PhpArray::new(),
            };
            if let Some(Value::Array(child)) = storage.get_mut(key.clone()) {
                unpack_options(child, value, &contains, all);
            }
            continue;
        }
        if !all && defined.is_none() {
            continue;
        }
        storage.insert(key.clone(), value.clone());
    }
}

/// `PluginBase::doFilterByDefinedOptions()`.
fn filter_by_defined_options(storage: &mut PhpArray, definition: &PhpArray) {
    let keys: Vec<ArrayKey> = storage.iter().map(|(k, _)| k.clone()).collect();
    for k in keys {
        match definition.get(k.clone()) {
            None => {
                storage.remove(k);
            }
            Some(Value::Array(contains)) => {
                if let Some(Value::Array(child)) = storage.get_mut(k) {
                    filter_by_defined_options(child, contains);
                }
            }
            Some(_) => {}
        }
    }
}

/// `$display->getPlugin($kind)`: the plugin ID and `$plugin->options`
/// (the defaults with the stored options, `init()`).
#[must_use]
pub fn display_plugin(d: &Display<'_>, kind: &str) -> (String, PhpArray) {
    let (id, stored) = d.plugin_of(kind);
    let (id, stored) = if kind == "query" {
        let q = d
            .option("query")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let id = match str_of(&q, "type") {
            s if s.is_empty() => "views_query".to_owned(),
            s => s,
        };
        (
            id,
            q.get("options")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
        )
    } else {
        (id, stored)
    };
    let mut options = plugin_def(kind, &id)
        .map(|p| p.options.clone())
        .unwrap_or_default();
    let definition = plugin_def(kind, &id)
        .map(|p| p.definition.clone())
        .unwrap_or_default();
    unpack_options(&mut options, &stored, &definition, true);
    (id, options)
}

/// `DisplayPluginBase::getType()`.
#[must_use]
pub fn display_type(plugin: &str) -> &'static str {
    match plugin {
        "feed" => "feed",
        "entity_reference" => "entity_reference",
        _ => "normal",
    }
}

/// The sections of [`build_section`].
pub const SECTIONS: &[&str] = &[
    "path",
    "menu",
    "tab_options",
    "use_admin_theme",
    "block_description",
    "block_category",
    "block_hide_empty",
    "allow",
    "displays",
    "access",
    "access_options",
    "cache",
    "cache_options",
    "exposed_form",
    "exposed_form_options",
    "pager",
    "pager_options",
    "style",
    "style_options",
    "row",
    "row_options",
    "link_display",
    "exposed_block",
    "rendering_language",
    "query",
    // the machine name and the attachment sections.
    "display_id",
    "attachment_position",
    "inherit_arguments",
    "inherit_exposed_filters",
    "inherit_pager",
    "render_pager",
];

fn el(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

fn states(kind: &str, selector: &str, cond: &str, value: Value) -> Value {
    el(&[(kind, el(&[(selector, el(&[(cond, value)]))]))])
}

/// `Html::getUniqueId()` of an element outside the form builder: random
/// suffixes in an AJAX request.
fn unique_id(id: &str, ajax: bool) -> String {
    let id = rupal_component::html::get_id(id);
    if ajax {
        format!("{id}--{}", rupal_component::crypt::random_bytes_base64(8))
    } else {
        id
    }
}

/// The facts a section form reads.
pub struct SectionCtx<'a> {
    /// The display.
    pub d: &'a Display<'a>,
    /// The view's values.
    pub storage: &'a PhpArray,
    /// Site facts.
    pub site: &'a EditSite,
    /// An AJAX request.
    pub ajax: bool,
}

impl std::fmt::Debug for SectionCtx<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SectionCtx")
            .field("display", &self.d.id)
            .finish_non_exhaustive()
    }
}

impl SectionCtx<'_> {
    fn base_tables(&self) -> Vec<String> {
        vec![str_of(self.storage, "base_table")]
    }

    /// `DisplayPluginBase::optionLink()` as markup.
    fn option_link(&self, text: &str, section: &str) -> Value {
        let view_id = str_of(self.storage, "id");
        let display_id = &self.d.id;
        let href = format!(
            "{}admin/structure/views/nojs/display/{view_id}/{display_id}/{section}",
            self.site.base_path
        );
        let id = unique_id(&format!("views-{display_id}-{section}"), self.ajax);
        let esc = rupal_component::html::escape;
        markup_value(&format!(
            "<a href=\"{}\" class=\"views-ajax-link\" title=\"{}\" id=\"{}\">{}</a>",
            esc(&href),
            esc(text),
            esc(&id),
            esc(text)
        ))
    }

    fn get_option(&self, option: &str) -> Value {
        self.d
            .option(option)
            .cloned()
            .unwrap_or_else(|| match option {
                "link_display" | "link_url" | "path" => Value::str(""),
                "exposed_block" | "block_hide_empty" => Value::Bool(false),
                "block_description" => Value::str(""),
                "block_category" => Value::str(&to_str(&t("Lists (Views)", &[]))),
                "allow" => el(&[("items_per_page", Value::str("items_per_page"))]),
                "displays" => Value::Array(PhpArray::new()),
                // Attachment::defineOptions().
                "attachment_position" => Value::str("before"),
                "inherit_arguments" => Value::Bool(true),
                "inherit_exposed_filters" | "inherit_pager" | "render_pager" => Value::Bool(false),
                "rendering_language" => Value::str("***LANGUAGE_entity_translation***"),
                _ => Value::Null,
            })
    }

    /// The radios of a plugin section (`access`, `cache`, `pager`, ...) and
    /// the settings link of a plugin that uses options.
    fn plugin_section(
        &self,
        options: &mut PhpArray,
        kind: &str,
        radios_title: &str,
        description: Option<&str>,
        settings_text: &str,
    ) {
        let (current, _) = display_plugin(self.d, kind);
        let key = if kind == "pager" {
            (!self.d.uses_pager()).then_some("basic")
        } else {
            Some(display_type(&self.d.plugin))
        };
        let mut radios = arr(&[
            ("#title", t(radios_title, &[])),
            ("#title_display", Value::str("invisible")),
            ("#type", Value::str("radios")),
            (
                "#options",
                Value::Array(fetch_plugin_names(kind, key, &self.base_tables())),
            ),
            ("#default_value", Value::str(&current)),
        ]);
        if let Some(desc) = description {
            radios.insert("#description", t(desc, &[]));
        }
        options.insert(
            kind,
            el(&[
                ("#prefix", Value::str("<div class=\"clearfix\">")),
                ("#suffix", Value::str("</div>")),
                ("#tree", Value::Bool(true)),
                ("type", Value::Array(radios)),
            ]),
        );
        if plugin_def(kind, &current).is_some_and(|p| p.uses_options) {
            let link = self.option_link(&to_str(&t("settings", &[])), &format!("{kind}_options"));
            options.insert(
                "markup",
                el(&[
                    (
                        "#prefix",
                        Value::str("<div class=\"js-form-item form-item description\">"),
                    ),
                    ("#suffix", Value::str("</div>")),
                    ("#markup", t(settings_text, &[("@settings", link)])),
                ]),
            );
        }
    }
}

/// Builds a section into `options` and returns the title suffix; `None`
/// for a section this module does not build.
///
/// # Errors
///
/// A plugin whose options form is not ported (`NotImplemented`).
pub fn build_section(
    section: &str,
    cx: &SectionCtx<'_>,
    options: &mut PhpArray,
) -> rupal_form::Result<Option<&'static str>> {
    let not_ported = |what: String| Err(rupal_form::FormError::NotImplemented(what));
    let suffix = match section {
        "path" if cx.d.has_path() => {
            options.insert(
                "path",
                el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Path", &[])),
                    (
                        "#description",
                        if cx.d.plugin == "feed" {
                            // Feed::buildOptionsForm().
                            t("This view will be displayed by visiting this path on your site. It is recommended that the path be something like \"path/%/%/feed\" or \"path/%/%/rss.xml\", putting one % in the path for each contextual filter you have defined in the view.", &[])
                        } else {
                            t("This view will be displayed by visiting this path on your site. You may use \"%\" or named route parameters like \"%node\" in your URL to represent values that will be used for contextual filters: For example, \"node/%node/feed\" or \"view_path/%\". Named route parameters are required when this path matches an existing path. For example, paths such as \"taxonomy/term/%taxonomy_term\" or \"user/%user/custom-view\".", &[])
                        },
                    ),
                    ("#default_value", cx.get_option("path")),
                    // Url::fromRoute('<none>', [], ['absolute' => TRUE]) is ''.
                    ("#field_prefix", Value::str("<span dir=\"ltr\"></span>&lrm;")),
                    ("#attributes", el(&[("dir", Value::str("ltr"))])),
                    ("#maxlength", Value::Int(254)),
                ]),
            );
            "The menu path or URL of this view"
        }
        "menu" if cx.d.plugin == "page" => {
            menu_form(cx, options);
            "Menu link entry"
        }
        "tab_options" if cx.d.plugin == "page" => {
            tab_options_form(cx, options);
            "Default tab options"
        }
        "block_description" if cx.d.plugin == "block" => {
            options.insert(
                "block_description",
                el(&[
                    ("#type", Value::str("textfield")),
                    (
                        "#description",
                        t("This will appear as the name of this block in administer >> structure >> blocks.", &[]),
                    ),
                    ("#default_value", cx.get_option("block_description")),
                ]),
            );
            "Block admin description"
        }
        "block_category" if cx.d.plugin == "block" => {
            let mut field = arr(&[
                ("#type", Value::str("textfield")),
                (
                    "#autocomplete_route_name",
                    Value::str("block.category_autocomplete"),
                ),
                (
                    "#description",
                    t(
                        "The category this block will appear under on the <a href=\":href\">blocks placement page</a>.",
                        &[(
                            ":href",
                            Value::str(&format!("{}admin/structure/block", cx.site.base_path)),
                        )],
                    ),
                ),
                ("#default_value", cx.get_option("block_category")),
            ]);
            // The route access of FormElementBase::processAutocomplete()
            // (`administer blocks`).
            if !cx.site.administer_blocks {
                field.insert("#rupal_autocomplete_access", Value::Bool(false));
            }
            options.insert("block_category", Value::Array(field));
            "Block category"
        }
        "block_hide_empty" if cx.d.plugin == "block" => {
            options.insert(
                "block_hide_empty",
                el(&[
                    ("#title", t("Hide block if no result/empty text", &[])),
                    ("#type", Value::str("checkbox")),
                    (
                        "#description",
                        t("Hide the block if there is no result and no empty text and no header/footer which is shown on empty result", &[]),
                    ),
                    ("#default_value", cx.get_option("block_hide_empty")),
                ]),
            );
            "Block empty settings"
        }
        "allow" if cx.d.plugin == "block" => {
            let mut allow = PhpArray::new();
            if let Value::Array(a) = cx.get_option("allow") {
                for (k, v) in a.iter() {
                    if rupal_typed_data::php::to_bool(v) {
                        allow.push(match k {
                            ArrayKey::Int(n) => Value::Int(*n),
                            ArrayKey::Str(_) => Value::str(&rupal_form::php::key_str(k)),
                        });
                    }
                }
            }
            options.insert(
                "allow",
                el(&[
                    ("#type", Value::str("checkboxes")),
                    ("#default_value", Value::Array(allow)),
                    (
                        "#options",
                        el(&[("items_per_page", t("Items per page", &[]))]),
                    ),
                ]),
            );
            "Allow settings in the block configuration"
        }
        "displays" if cx.d.plugin == "feed" => {
            // The displays whose plugin acceptAttachments() (page, block,
            // default, embed).
            let mut displays = PhpArray::new();
            if let Some(Value::Array(all)) = cx.storage.get("display") {
                for (k, display) in all.iter() {
                    let Value::Array(display) = display else {
                        continue;
                    };
                    if matches!(
                        str_of(display, "display_plugin").as_str(),
                        "page" | "block" | "default" | "embed"
                    ) {
                        displays.insert(
                            k.clone(),
                            Value::str(&rupal_component::html::escape(&str_of(
                                display,
                                "display_title",
                            ))),
                        );
                    }
                }
            }
            options.insert(
                "displays",
                el(&[
                    ("#title", t("Displays", &[])),
                    ("#type", Value::str("checkboxes")),
                    (
                        "#description",
                        t(
                            "The feed icon will be available only to the selected displays.",
                            &[],
                        ),
                    ),
                    ("#options", Value::Array(displays)),
                    ("#default_value", cx.get_option("displays")),
                ]),
            );
            "Attach to"
        }
        // DisplayPluginBase::buildOptionsForm().
        "display_id" => {
            let display = cx.d.display();
            let new_id = str_of(&display, "new_id");
            options.insert(
                "display_id",
                el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Machine name of the display", &[])),
                    (
                        "#default_value",
                        Value::str(if new_id.is_empty() { &cx.d.id } else { &new_id }),
                    ),
                    ("#required", Value::Bool(true)),
                    ("#size", Value::Int(64)),
                ]),
            );
            "The machine name of this display"
        }
        // Attachment::buildOptionsForm().
        "displays" if cx.d.plugin == "attachment" => {
            // The displays whose plugin acceptAttachments() (page, block,
            // default, embed).
            let mut displays = PhpArray::new();
            if let Some(Value::Array(all)) = cx.storage.get("display") {
                for (k, display) in all.iter() {
                    let Value::Array(display) = display else {
                        continue;
                    };
                    if matches!(
                        str_of(display, "display_plugin").as_str(),
                        "page" | "block" | "default" | "embed"
                    ) {
                        displays.insert(
                            k.clone(),
                            Value::str(&rupal_component::html::escape(&str_of(
                                display,
                                "display_title",
                            ))),
                        );
                    }
                }
            }
            options.insert(
                "displays",
                el(&[
                    ("#title", t("Displays", &[])),
                    ("#type", Value::str("checkboxes")),
                    (
                        "#description",
                        t(
                            "Select which display or displays this should attach to.",
                            &[],
                        ),
                    ),
                    ("#options", Value::Array(displays)),
                    ("#default_value", cx.get_option("displays")),
                ]),
            );
            "Attach to"
        }
        "attachment_position" if cx.d.plugin == "attachment" => {
            options.insert(
                "attachment_position",
                el(&[
                    ("#title", t("Position", &[])),
                    ("#type", Value::str("radios")),
                    (
                        "#description",
                        t("Attach before or after the parent display?", &[]),
                    ),
                    (
                        "#options",
                        el(&[
                            ("before", t("Before", &[])),
                            ("after", t("After", &[])),
                            ("both", t("Both", &[])),
                        ]),
                    ),
                    ("#default_value", cx.get_option("attachment_position")),
                ]),
            );
            "Position"
        }
        "inherit_arguments" | "inherit_exposed_filters" | "inherit_pager" | "render_pager"
            if cx.d.plugin == "attachment" =>
        {
            let (suffix, title, description) = match section {
                "inherit_arguments" => (
                    "Inherit contextual filters",
                    "Inherit",
                    "Should this display inherit its contextual filter values from the parent display to which it is attached?",
                ),
                "inherit_exposed_filters" => (
                    "Inherit exposed filters",
                    "Inherit",
                    "Should this display inherit its exposed filter values from the parent display to which it is attached?",
                ),
                "inherit_pager" => (
                    "Inherit pager",
                    "Inherit",
                    "Should this display inherit its paging values from the parent display to which it is attached?",
                ),
                _ => (
                    "Render pager",
                    "Render",
                    "Should this display render the pager values? This is only meaningful if inheriting a pager.",
                ),
            };
            options.insert(
                section,
                el(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t(title, &[])),
                    ("#description", t(description, &[])),
                    ("#default_value", cx.get_option(section)),
                ]),
            );
            suffix
        }
        "use_admin_theme" if cx.d.plugin == "page" => {
            let mut el_ = arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Use the administration theme", &[])),
                ("#default_value", cx.get_option("use_admin_theme")),
            ]);
            if to_str(&cx.get_option("path")).starts_with("admin/") {
                el_.insert(
                    "#description",
                    t(
                        "Paths starting with \"@admin\" always use the administration theme.",
                        &[("@admin", Value::str("admin/"))],
                    ),
                );
                el_.insert("#default_value", Value::Bool(true));
                el_.insert("#attributes", el(&[("disabled", Value::str("disabled"))]));
            }
            options.insert("use_admin_theme", Value::Array(el_));
            "Administration theme"
        }
        "access" => {
            cx.plugin_section(
                options,
                "access",
                "Access",
                None,
                "You may also adjust the @settings for the currently selected access restriction.",
            );
            "Access restrictions"
        }
        "cache" => {
            cx.plugin_section(
                options,
                "cache",
                "Caching",
                None,
                "You may also adjust the @settings for the currently selected cache mechanism.",
            );
            "Caching"
        }
        "exposed_form" => {
            cx.plugin_section(
                options,
                "exposed_form",
                "Exposed form",
                None,
                "You may also adjust the @settings for the currently selected style.",
            );
            "Exposed Form"
        }
        "pager" => {
            cx.plugin_section(
                options,
                "pager",
                "Pager",
                None,
                "You may also adjust the @settings for the currently selected pager.",
            );
            "Select pager"
        }
        "style" => {
            cx.plugin_section(
                options,
                "style",
                "Style",
                Some("If the style you choose has settings, be sure to click the settings button that will appear next to it in the View summary."),
                "You may also adjust the @settings for the currently selected style.",
            );
            "How should this view be styled"
        }
        "row" => {
            cx.plugin_section(
                options,
                "row",
                "Row",
                None,
                "You may also adjust the @settings for the currently selected row style.",
            );
            "How should each row in this view be output"
        }
        "access_options" | "cache_options" | "exposed_form_options" | "pager_options" => {
            let kind = section.trim_end_matches("_options");
            let (id, plugin_options) = display_plugin(cx.d, kind);
            let mut form = arr(&[("#tree", Value::Bool(true))]);
            plugin_options_form(kind, &id, &plugin_options, cx, &mut form)?;
            options.insert(section, Value::Array(form));
            match kind {
                "access" => "Access options",
                "cache" => "Caching options",
                "exposed_form" => "Exposed form options",
                _ => "Pager options",
            }
        }
        "style_options" | "row_options" => {
            let kind = section.trim_end_matches("_options");
            let (id, plugin_options) = display_plugin(cx.d, kind);
            // PluginBase::buildOptionsForm(): the fieldset pre-render.
            let mut form = arr(&[
                ("#tree", Value::Bool(true)),
                (
                    "#pre_render",
                    list(&[crate::handler_options::PRE_RENDER_ADD_FIELDSET_MARKUP]),
                ),
            ]);
            plugin_options_form(kind, &id, &plugin_options, cx, &mut form)?;
            options.insert(section, Value::Array(form));
            if kind == "style" {
                "Style options"
            } else {
                "Row style options"
            }
        }
        "link_display" => {
            link_display_form(cx, options);
            "Which display to use for path"
        }
        "exposed_block" => {
            options.insert(
                "description",
                el(&[(
                    "#markup",
                    Value::str(&format!(
                        "<div class=\"js-form-item form-item description\">{}</div>",
                        to_str(&t("If set, any exposed widgets will not appear with this view. Instead, a block will be made available to the Drupal block administration system, and the exposed form will appear there. Note that this block must be enabled manually, Views will not enable it for you.", &[]))
                    )),
                )]),
            );
            let mut radios = PhpArray::new();
            radios.insert(1, t("Yes", &[]));
            radios.insert(0, t("No", &[]));
            let on = rupal_typed_data::php::to_bool(&cx.get_option("exposed_block"));
            options.insert(
                "exposed_block",
                el(&[
                    ("#type", Value::str("radios")),
                    ("#options", Value::Array(radios)),
                    ("#default_value", Value::Int(i64::from(on))),
                ]),
            );
            "Put the exposed form in a block"
        }
        "rendering_language" => {
            if cx.site.multilingual {
                return not_ported(
                    "views_ui display form: rendering language of a multilingual site".into(),
                );
            }
            options.insert(
                "rendering_language",
                el(&[(
                    "#markup",
                    t("The view is not based on a translatable entity type or the site is not multilingual.", &[]),
                )]),
            );
            "Rendering language"
        }
        "query" => {
            let (id, plugin_options) = display_plugin(cx.d, "query");
            if id != "views_query" {
                return not_ported(format!("views_ui display form: query plugin {id}"));
            }
            let mut form = arr(&[("#tree", Value::Bool(true))]);
            sql_options_form(&plugin_options, &mut form);
            options.insert(
                "query",
                el(&[
                    ("#tree", Value::Bool(true)),
                    (
                        "type",
                        el(&[("#type", Value::str("value")), ("#value", Value::str(&id))]),
                    ),
                    ("options", Value::Array(form)),
                ]),
            );
            "Query options"
        }
        _ => return Ok(None),
    };
    Ok(Some(suffix))
}

/// `Page::defineOptions()` of `menu` and `tab_options`, completed with
/// the stored values (`getOption()`).
fn page_option(cx: &SectionCtx<'_>, option: &str) -> PhpArray {
    let mut out = if option == "menu" {
        arr(&[
            ("type", Value::str("none")),
            ("title", Value::str("")),
            ("description", Value::str("")),
            ("weight", Value::Int(0)),
            ("enabled", Value::Bool(true)),
            ("menu_name", Value::str("main")),
            ("parent", Value::str("")),
            ("context", Value::str("")),
            ("expanded", Value::Bool(false)),
        ])
    } else {
        arr(&[
            ("type", Value::str("none")),
            ("title", Value::str("")),
            ("description", Value::str("")),
            ("weight", Value::Int(0)),
        ])
    };
    if let Some(Value::Array(stored)) = cx.d.option(option) {
        for (k, v) in stored.iter() {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// `#states` with one condition per `menu[type]` value (`visible`, OR).
fn type_states(name: &str, values: &[&str]) -> Value {
    let selector = format!(":input[name=\"{name}[type]\"]");
    if let [one] = values {
        return states("visible", &selector, "value", Value::str(one));
    }
    let mut any = PhpArray::new();
    for v in values {
        any.push(el(&[(selector.as_str(), el(&[("value", Value::str(v))]))]));
    }
    el(&[("visible", Value::Array(any))])
}

/// `Page::buildOptionsForm()`, section `menu`.
fn menu_form(cx: &SectionCtx<'_>, options: &mut PhpArray) {
    let menu = page_option(cx, "menu");
    let get = |k: &str| menu.get(k).cloned().unwrap_or(Value::Null);
    let all = ["normal", "tab", "default tab"];
    let mut types = PhpArray::new();
    types.insert("none", t("No menu entry", &[]));
    types.insert("normal", t("Normal menu entry", &[]));
    types.insert("tab", t("Menu tab", &[]));
    types.insert("default tab", t("Default menu tab", &[]));
    let mut form = arr(&[
        ("#prefix", Value::str("<div class=\"clearfix\">")),
        ("#suffix", Value::str("</div>")),
        ("#tree", Value::Bool(true)),
    ]);
    form.insert(
        "type",
        el(&[
            ("#prefix", Value::str("<div class=\"views-left-30\">")),
            ("#suffix", Value::str("</div>")),
            ("#title", t("Type", &[])),
            ("#type", Value::str("radios")),
            ("#options", Value::Array(types)),
            ("#default_value", get("type")),
        ]),
    );
    form.insert(
        "title",
        el(&[
            ("#prefix", Value::str("<div class=\"views-left-50\">")),
            ("#title", t("Menu link title", &[])),
            ("#type", Value::str("textfield")),
            ("#default_value", get("title")),
            ("#states", type_states("menu", &all)),
        ]),
    );
    form.insert(
        "description",
        el(&[
            ("#title", t("Description", &[])),
            ("#type", Value::str("textfield")),
            ("#default_value", get("description")),
            (
                "#description",
                t("Shown when hovering over the menu link.", &[]),
            ),
            ("#states", type_states("menu", &all)),
        ]),
    );
    form.insert(
        "expanded",
        el(&[
            ("#title", t("Show as expanded", &[])),
            ("#type", Value::str("checkbox")),
            ("#default_value", Value::Bool(rupal_typed_data::php::to_bool(&get("expanded")))),
            (
                "#description",
                t("If selected and this menu link has children, the menu will always appear expanded.", &[]),
            ),
            ("#states", type_states("menu", &["normal"])),
        ]),
    );
    // MenuParentFormSelector::parentSelectElement().
    let parents = &cx.site.menu_parents;
    if !parents.is_empty() {
        let mut menu_parent = format!("{}:{}", to_str(&get("menu_name")), to_str(&get("parent")));
        let has = |p: &str| parents.iter().any(|(k, _)| k == p);
        if !has(&menu_parent) {
            let name = menu_parent.split(':').next().unwrap_or_default().to_owned();
            menu_parent = format!("{name}:");
        }
        let mut opts = PhpArray::new();
        for (k, v) in parents {
            opts.insert(k.as_str(), Value::str(v));
        }
        let mut parent = arr(&[
            ("#type", Value::str("select")),
            ("#options", Value::Array(opts)),
        ]);
        if has(&menu_parent) {
            parent.insert("#default_value", Value::str(&menu_parent));
        }
        parent.insert("#title", t("Parent", &[]));
        parent.insert(
            "#description",
            t("The maximum depth for a link and all its children is fixed. Some menu links may not be available as parents if selecting them would exceed this limit.", &[]),
        );
        parent.insert(
            "#attributes",
            el(&[("class", list(&["menu-title-select"]))]),
        );
        parent.insert("#states", type_states("menu", &["normal", "tab"]));
        form.insert("parent", Value::Array(parent));
    }
    form.insert(
        "weight",
        el(&[
            ("#title", t("Weight", &[])),
            ("#type", Value::str("textfield")),
            ("#default_value", menu.get("weight").cloned().unwrap_or(Value::Int(0))),
            (
                "#description",
                t("In the menu, the heavier links will sink and the lighter links will be positioned nearer the top.", &[]),
            ),
            ("#states", type_states("menu", &all)),
        ]),
    );
    form.insert(
        "context",
        el(&[
            ("#title", t("Context", &[])),
            ("#suffix", Value::str("</div>")),
            ("#type", Value::str("checkbox")),
            (
                "#default_value",
                Value::Bool(rupal_typed_data::php::to_bool(&get("context"))),
            ),
            (
                "#description",
                t("Displays the link in contextual links", &[]),
            ),
            ("#states", type_states("menu", &["tab"])),
        ]),
    );
    options.insert("menu", Value::Array(form));
}

/// `Page::buildOptionsForm()`, section `tab_options`.
fn tab_options_form(cx: &SectionCtx<'_>, options: &mut PhpArray) {
    let tab = page_option(cx, "tab_options");
    let get = |k: &str| tab.get(k).cloned().unwrap_or(Value::Null);
    options.insert(
        "tab_markup",
        el(&[(
            "#markup",
            Value::str(&format!(
                "<div class=\"js-form-item form-item description\">{}</div>",
                to_str(&t("When providing a menu link as a tab, Drupal needs to know what the parent menu link of that tab will be. Sometimes the parent will already exist, but other times you will need to have one created. The path of a parent link will always be the same path with the last part left off. i.e, if the path to this view is <em>foo/bar/baz</em>, the parent path would be <em>foo/bar</em>.", &[]))
            )),
        )]),
    );
    let mut types = PhpArray::new();
    types.insert("none", t("Already exists", &[]));
    types.insert("normal", t("Normal menu link", &[]));
    types.insert("tab", t("Menu tab", &[]));
    let mut form = arr(&[
        ("#prefix", Value::str("<div class=\"clearfix\">")),
        ("#suffix", Value::str("</div>")),
        ("#tree", Value::Bool(true)),
    ]);
    form.insert(
        "type",
        el(&[
            ("#prefix", Value::str("<div class=\"views-left-25\">")),
            ("#suffix", Value::str("</div>")),
            ("#title", t("Parent menu link", &[])),
            ("#type", Value::str("radios")),
            ("#options", Value::Array(types)),
            ("#default_value", get("type")),
        ]),
    );
    form.insert(
        "title",
        el(&[
            ("#prefix", Value::str("<div class=\"views-left-75\">")),
            ("#title", t("Title", &[])),
            ("#type", Value::str("textfield")),
            ("#default_value", get("title")),
            (
                "#description",
                t(
                    "If creating a parent menu link, enter the title of the link.",
                    &[],
                ),
            ),
            ("#states", type_states("tab_options", &["normal", "tab"])),
        ]),
    );
    form.insert(
        "description",
        el(&[
            ("#title", t("Description", &[])),
            ("#type", Value::str("textfield")),
            ("#default_value", get("description")),
            (
                "#description",
                t(
                    "If creating a parent menu link, enter the description of the link.",
                    &[],
                ),
            ),
            ("#states", type_states("tab_options", &["normal", "tab"])),
        ]),
    );
    form.insert(
        "weight",
        el(&[
            ("#suffix", Value::str("</div>")),
            ("#title", t("Tab weight", &[])),
            ("#type", Value::str("textfield")),
            ("#default_value", get("weight")),
            ("#size", Value::Int(5)),
            (
                "#description",
                t("If the parent menu link is a tab, enter the weight of the tab. Heavier tabs will sink and the lighter tabs will be positioned nearer to the first menu link.", &[]),
            ),
            ("#states", type_states("tab_options", &["tab"])),
        ]),
    );
    options.insert("tab_options", Value::Array(form));
}

fn link_display_form(cx: &SectionCtx<'_>, options: &mut PhpArray) {
    let mut radios = PhpArray::new();
    radios.insert(0, t("None", &[]));
    radios.insert("custom_url", t("Custom URL", &[]));
    if let Some(Value::Array(displays)) = cx.storage.get("display") {
        for (k, display) in displays.iter() {
            let id = rupal_form::php::key_str(k);
            if Display::new(cx.storage, &id).is_some_and(|d| d.has_path())
                && let Value::Array(display) = display
            {
                radios.insert(id.as_str(), Value::str(&str_of(display, "display_title")));
            }
        }
    }
    options.insert(
        "link_display",
        el(&[
            ("#type", Value::str("radios")),
            ("#options", Value::Array(radios)),
            (
                "#description",
                t("Which display to use to get this display's path for things like summary links, rss feed links, more links, etc.", &[]),
            ),
            ("#default_value", cx.get_option("link_display")),
        ]),
    );
    let labels: Vec<String> =
        cx.d.handlers("argument")
            .iter()
            .filter_map(|(k, v)| {
                let Value::Array(item) = v else { return None };
                Some((rupal_form::php::key_str(k), item.clone()))
            })
            .flat_map(|(arg, item)| {
                let label = crate::summary::handler_labels(cx.d, "argument", &item, false).label;
                vec![
                    format!(
                        "{{{{ arguments.{arg} }}}} == {}",
                        to_str(&t("@argument title", &[("@argument", Value::str(&label))]))
                    ),
                    format!(
                        "{{{{ raw_arguments.{arg} }}}} == {}",
                        to_str(&t("@argument input", &[("@argument", Value::str(&label))]))
                    ),
                ]
            })
            .collect();
    let mut description = PhpArray::new();
    description.push(el(&[(
        "#markup",
        t("A Drupal path or external URL the more link will point to. Note that this will override the link display setting above.", &[]),
    )]));
    if !labels.is_empty() {
        description.push(el(&[
            ("#prefix", Value::str("<p>")),
            (
                "#markup",
                t("The following tokens are available for this link. You may use Twig syntax in this field.", &[]),
            ),
            ("#suffix", Value::str("</p>")),
        ]));
        description.push(el(&[
            ("#theme", Value::str("item_list")),
            ("#items", list(&labels)),
        ]));
    }
    options.insert(
        "link_url",
        el(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Custom URL", &[])),
            ("#default_value", cx.get_option("link_url")),
            ("#description", Value::Array(description)),
            (
                "#states",
                states(
                    "visible",
                    ":input[name=\"link_display\"]",
                    "value",
                    Value::str("custom_url"),
                ),
            ),
        ]),
    );
}

/// `Sql::buildOptionsForm()`.
fn sql_options_form(o: &PhpArray, form: &mut PhpArray) {
    let flag = |k: &str| Value::Bool(o.get(k).is_some_and(rupal_typed_data::php::to_bool));
    form.insert(
        "disable_sql_rewrite",
        el(&[
            ("#title", t("Disable SQL rewriting", &[])),
            (
                "#description",
                t("Disabling SQL rewriting will omit all query tags, i. e. disable node access checks as well as override hook_query_alter() implementations in other modules.", &[]),
            ),
            ("#type", Value::str("checkbox")),
            ("#default_value", flag("disable_sql_rewrite")),
            (
                "#suffix",
                Value::str(&format!(
                    "<div class=\"messages messages--warning sql-rewrite-warning js-hide\">{}</div>",
                    to_str(&t("WARNING: Disabling SQL rewriting means that node access security is disabled. This may allow users to see data they should not be able to see if your view is misconfigured. Use this option only if you understand and accept this security risk.", &[]))
                )),
            ),
        ]),
    );
    form.insert(
        "distinct",
        el(&[
            ("#type", Value::str("checkbox")),
            ("#title", t("Distinct", &[])),
            (
                "#description",
                t("This will make the view display only distinct items. If there are multiple identical items, each will be displayed only once. You can use this to try and remove duplicates from a view, though it does not always work. Note that this can slow queries down, so use it with caution.", &[]),
            ),
            ("#default_value", flag("distinct")),
        ]),
    );
    form.insert(
        "replica",
        el(&[
            ("#type", Value::str("checkbox")),
            ("#title", t("Use Secondary Server", &[])),
            (
                "#description",
                t("This will make the query attempt to connect to a replica server if available.  If no replica server is defined or available, it will fall back to the default server.", &[]),
            ),
            ("#default_value", flag("replica")),
        ]),
    );
    form.insert(
        "query_comment",
        el(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Query Comment", &[])),
            (
                "#description",
                t("If set, this comment will be embedded in the query and passed to the SQL server. This can be helpful for logging or debugging.", &[]),
            ),
            ("#default_value", o.get("query_comment").cloned().unwrap_or(Value::str(""))),
        ]),
    );
    let tags = strings(o.get("query_tags")).join(", ");
    form.insert(
        "query_tags",
        el(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Query Tags", &[])),
            (
                "#description",
                t("If set, these tags will be appended to the query and can be used to identify the query in a module. This can be helpful for altering queries.", &[]),
            ),
            ("#default_value", Value::str(&tags)),
        ]),
    );
}

/// The options form of a plugin (`$plugin->buildOptionsForm()`).
fn plugin_options_form(
    kind: &str,
    id: &str,
    o: &PhpArray,
    cx: &SectionCtx<'_>,
    form: &mut PhpArray,
) -> rupal_form::Result<()> {
    let opt = |k: &str| o.get(k).cloned().unwrap_or(Value::Null);
    let sub = |k: &str, s: &str| {
        o.get(k)
            .and_then(Value::as_array)
            .and_then(|a| a.get(s))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let number = |title: &str, desc: &str, v: Value| {
        el(&[
            ("#type", Value::str("number")),
            ("#min", Value::Int(0)),
            ("#title", t(title, &[])),
            ("#description", t(desc, &[])),
            ("#default_value", v),
        ])
    };
    match (kind, id) {
        ("access", "perm") => {
            let mut groups = PhpArray::new();
            for (module, name, title) in &cx.site.permission_list {
                rupal_form::php::arr_mut(&mut groups, module)
                    .insert(name.as_str(), Value::str(title));
            }
            form.insert(
                "perm",
                el(&[
                    ("#type", Value::str("select")),
                    ("#options", Value::Array(groups)),
                    ("#title", t("Permission", &[])),
                    ("#default_value", opt("perm")),
                    (
                        "#description",
                        t("Only users with the selected permission flag will be able to access this display.", &[]),
                    ),
                ]),
            );
        }
        ("access", "role") => {
            let mut roles = PhpArray::new();
            for (rid, label) in &cx.site.roles {
                roles.insert(
                    rid.as_str(),
                    Value::str(&rupal_component::html::escape(label)),
                );
            }
            form.insert(
                "role",
                el(&[
                    ("#type", Value::str("checkboxes")),
                    ("#title", t("Role", &[])),
                    ("#default_value", opt("role")),
                    ("#options", Value::Array(roles)),
                    (
                        "#description",
                        t(
                            "Only the checked roles will be able to access this display.",
                            &[],
                        ),
                    ),
                ]),
            );
        }
        ("exposed_form", "basic") => {
            exposed_form_basic(o, form);
        }
        ("cache", "time") => {
            // array_map(formatInterval) of the lifespans.
            let mut lifespans = PhpArray::new();
            lifespans.insert(0, t("Never cache", &[]));
            for seconds in [60, 300, 1800, 3600, 21600, 518_400] {
                lifespans.insert(
                    seconds,
                    Value::str(&crate::summary::format_interval(seconds, 2)),
                );
            }
            lifespans.insert("custom", t("Custom", &[]));
            for (key, title, desc, custom_desc) in [
                (
                    "results_lifespan",
                    "Query results",
                    "The length of time raw query results should be cached.",
                    "Length of time in seconds raw query results should be cached.",
                ),
                (
                    "output_lifespan",
                    "Rendered output",
                    "The length of time rendered HTML output should be cached.",
                    "Length of time in seconds rendered HTML output should be cached.",
                ),
            ] {
                form.insert(
                    key,
                    el(&[
                        ("#type", Value::str("select")),
                        ("#title", t(title, &[])),
                        ("#description", t(desc, &[])),
                        ("#options", Value::Array(lifespans.clone())),
                        ("#default_value", opt(key)),
                    ]),
                );
                let custom = format!("{key}_custom");
                form.insert(
                    custom.as_str(),
                    el(&[
                        ("#type", Value::str("textfield")),
                        ("#title", t("Seconds", &[])),
                        ("#size", Value::str("25")),
                        ("#maxlength", Value::str("30")),
                        ("#description", t(custom_desc, &[])),
                        ("#default_value", opt(&custom)),
                        (
                            "#states",
                            states(
                                "visible",
                                &format!(":input[name=\"cache_options[{key}]\"]"),
                                "value",
                                Value::str("custom"),
                            ),
                        ),
                    ]),
                );
            }
        }
        ("style", "rss") => {
            style_base_form(id, o, cx, form);
            form.insert(
                "description",
                el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("RSS description", &[])),
                    ("#default_value", opt("description")),
                    (
                        "#description",
                        t("This will appear in the RSS feed itself.", &[]),
                    ),
                    ("#maxlength", Value::Int(1024)),
                ]),
            );
        }
        ("row", "node_rss") => {
            row_relationship(id, o, cx, form);
            // RssPluginBase::buildOptionsForm_summary_options(): the view
            // modes of nodes, then `title`.
            let mut modes = view_mode_options(cx.site, "node");
            modes.remove("default");
            modes.insert("_views.rss.title", t("Title only", &[]));
            form.insert(
                "view_mode",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", t("Display type", &[])),
                    ("#options", Value::Array(modes)),
                    ("#default_value", opt("view_mode")),
                ]),
            );
        }
        ("pager", "none" | "some" | "full" | "mini") => {
            if matches!(id, "some" | "full" | "mini") {
                if id != "some" {
                    let mut headings = PhpArray::new();
                    for h in 1..=6 {
                        headings.insert(format!("h{h}").as_str(), Value::str(&format!("H{h}")));
                    }
                    form.insert(
                        "pagination_heading_level",
                        el(&[
                            ("#title", t("Heading Level", &[])),
                            ("#type", Value::str("select")),
                            ("#options", Value::Array(headings)),
                            ("#default_value", opt("pagination_heading_level")),
                            (
                                "#description",
                                t("Choose a heading level equal to or one lower than the preceding header.", &[]),
                            ),
                            ("#fieldset", Value::str("style_settings")),
                        ]),
                    );
                }
                let (title, desc) = if cx.d.plugin == "page" {
                    ("Items per page", "Enter 0 for no limit.")
                } else {
                    ("Items to display", "Enter 0 for no limit.")
                };
                form.insert("items_per_page", number(title, desc, opt("items_per_page")));
            }
            form.insert(
                "offset",
                number(
                    "Offset (number of items to skip)",
                    "For example, set this to 3 and the first 3 items will not be displayed.",
                    opt("offset"),
                ),
            );
            if matches!(id, "full" | "mini") {
                sql_pager_form(id, o, form, &sub);
            }
        }
        ("style", "default" | "html_list" | "grid" | "grid_responsive") => {
            style_base_form(id, o, cx, form);
            if id == "html_list" {
                let mut types = PhpArray::new();
                types.insert("ul", t("Unordered list", &[]));
                types.insert("ol", t("Ordered list", &[]));
                form.insert(
                    "type",
                    el(&[
                        ("#type", Value::str("radios")),
                        ("#title", t("List type", &[])),
                        ("#options", Value::Array(types)),
                        ("#default_value", opt("type")),
                    ]),
                );
                for (key, title, desc) in [
                    (
                        "wrapper_class",
                        "Wrapper class",
                        "The class to provide on the wrapper, outside the list.",
                    ),
                    (
                        "class",
                        "List class",
                        "The class to provide on the list element itself.",
                    ),
                ] {
                    form.insert(
                        key,
                        el(&[
                            ("#title", t(title, &[])),
                            ("#description", t(desc, &[])),
                            ("#type", Value::str("textfield")),
                            ("#size", Value::str("30")),
                            ("#default_value", opt(key)),
                        ]),
                    );
                }
            }
            if id == "grid" {
                grid_form(o, style_uses_fields(cx.d, o), form);
            }
            if id == "grid_responsive" {
                grid_responsive_form(o, form);
            }
        }
        ("style", "table") => {
            style_base_form(id, o, cx, form);
            table_form(o, cx, form);
        }
        ("row", "fields") => {
            let labels = field_labels(cx.d, false);
            form.insert(
                "default_field_elements",
                el(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t("Provide default field wrapper elements", &[])),
                    ("#default_value", opt("default_field_elements")),
                    (
                        "#description",
                        t("If not checked, fields that are not configured to customize their HTML elements will get no wrappers at all for their field, label and field + label wrappers. You can use this to quickly reduce the amount of markup the view provides by default, at the cost of making it more difficult to apply CSS.", &[]),
                    ),
                ]),
            );
            let visible = || {
                states(
                    "visible",
                    ":input[name=\"row_options[default_field_elements]\"]",
                    "checked",
                    Value::Bool(true),
                )
            };
            let inline = match o.get("inline") {
                Some(v) if rupal_typed_data::php::to_bool(v) => v.clone(),
                _ => Value::Array(PhpArray::new()),
            };
            form.insert(
                "inline",
                el(&[
                    ("#type", Value::str("checkboxes")),
                    ("#title", t("Inline fields", &[])),
                    ("#options", Value::Array(labels)),
                    ("#default_value", inline),
                    (
                        "#description",
                        t("Inline fields will be displayed next to each other rather than one after another. Note that some fields will ignore this if they are block elements, particularly body fields and other formatted HTML.", &[]),
                    ),
                    ("#states", visible()),
                ]),
            );
            form.insert(
                "separator",
                el(&[
                    ("#title", t("Separator", &[])),
                    ("#type", Value::str("textfield")),
                    ("#size", Value::Int(10)),
                    ("#default_value", o.get("separator").cloned().unwrap_or(Value::str(""))),
                    (
                        "#description",
                        t("The separator may be placed between inline fields to keep them from squishing up next to each other. You can use HTML in this field.", &[]),
                    ),
                    ("#states", visible()),
                ]),
            );
            form.insert(
                "hide_empty",
                el(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t("Hide empty fields", &[])),
                    ("#default_value", opt("hide_empty")),
                    (
                        "#description",
                        t(
                            "Do not display fields, labels or markup for fields that are empty.",
                            &[],
                        ),
                    ),
                ]),
            );
        }
        ("row", id) if id.starts_with("entity:") => {
            let entity_type = id.trim_start_matches("entity:");
            row_relationship(id, o, cx, form);
            form.insert(
                "view_mode",
                el(&[
                    ("#type", Value::str("select")),
                    (
                        "#options",
                        Value::Array(view_mode_options(cx.site, entity_type)),
                    ),
                    ("#title", t("View mode", &[])),
                    ("#default_value", opt("view_mode")),
                ]),
            );
        }
        (kind, id) => {
            return Err(rupal_form::FormError::NotImplemented(format!(
                "views_ui display form: the options form of {kind} plugin {id}"
            )));
        }
    }
    Ok(())
}

/// `RowPluginBase::buildOptionsForm()`: the relationships whose base is
/// the row's base table (`base` of the plugin definition).
fn row_relationship(id: &str, o: &PhpArray, cx: &SectionCtx<'_>, form: &mut PhpArray) {
    let row_base = plugin_def("row", id)
        .and_then(|p| p.base.first().cloned())
        .unwrap_or_default();
    let mut relationships = PhpArray::new();
    for (rid, rel) in cx.d.handlers("relationship").iter() {
        let Value::Array(rel) = rel else { continue };
        let base = crate::summary::Labels::get()
            .field(&str_of(rel, "table"), &str_of(rel, "field"))
            .and_then(|f| f.handler("relationship", "base"));
        if base.as_deref() == Some(row_base.as_str()) {
            let label = crate::summary::handler_labels(cx.d, "relationship", rel, false).label;
            relationships.insert(rid.clone(), Value::str(&label));
        }
    }
    if relationships.is_empty() {
        form.insert(
            "relationship",
            el(&[
                ("#type", Value::str("value")),
                ("#value", Value::str("none")),
            ]),
        );
    } else {
        let mut options = arr(&[("none", t("Do not use a relationship", &[]))]);
        for (k, v) in relationships.iter() {
            options.insert(k.clone(), v.clone());
        }
        let rel = str_of(o, "relationship");
        let rel = if rel.is_empty() {
            "none".to_owned()
        } else {
            rel
        };
        let rel = if options.contains_key(rel.as_str()) {
            rel
        } else {
            "none".to_owned()
        };
        form.insert(
            "relationship",
            el(&[
                ("#type", Value::str("select")),
                ("#title", t("Relationship", &[])),
                ("#options", Value::Array(options)),
                ("#default_value", Value::str(&rel)),
            ]),
        );
    }
}

/// `EntityDisplayRepository::getViewModeOptions()`: `default`, then the
/// view modes of the entity type in `loadMultiple()` order (config name).
fn view_mode_options(site: &EditSite, entity_type: &str) -> PhpArray {
    let mut modes: Vec<(String, String)> = site
        .view_modes
        .iter()
        .filter_map(|(k, label)| {
            let mode = k.strip_prefix(&format!("{entity_type}."))?;
            Some((mode.to_owned(), label.clone()))
        })
        .collect();
    modes.sort();
    let mut out = PhpArray::new();
    out.insert("default", t("Default", &[]));
    for (mode, label) in modes {
        out.insert(mode.as_str(), Value::str(&label));
    }
    out
}

/// `DisplayPluginBase::getFieldLabels($groupable_only)`: the field label,
/// else the admin label, with the relationship's admin label in front.
fn field_labels(d: &Display<'_>, _groupable_only: bool) -> PhpArray {
    let relationships: Vec<(String, String)> = d
        .handlers("relationship")
        .iter()
        .filter_map(|(k, v)| {
            let Value::Array(item) = v else { return None };
            Some((
                rupal_form::php::key_str(k),
                crate::summary::handler_labels(d, "relationship", item, false).label,
            ))
        })
        .collect();
    let mut out = PhpArray::new();
    for (k, v) in d.handlers("field").iter() {
        let Value::Array(item) = v else { continue };
        let label = str_of(item, "label");
        // `adminLabel()` is markup (`t('@group: @title')`); a relationship
        // prefix makes a plain string.
        let admin = label.is_empty();
        let label = if admin {
            crate::summary::handler_labels(d, "field", item, false).label
        } else {
            label
        };
        let rel = str_of(item, "relationship");
        let value = match relationships.iter().find(|(id, _)| *id == rel) {
            Some((_, r)) if !rel.is_empty() => Value::str(&format!("({r}) {label}")),
            _ if admin => markup_value(&label),
            _ => Value::str(&label),
        };
        out.insert(k.clone(), value);
    }
    out
}

/// `StylePluginBase::usesFields()`.
fn style_uses_fields(d: &Display<'_>, _o: &PhpArray) -> bool {
    d.uses_fields()
}

/// `StylePluginBase::buildOptionsForm()`: grouping, row classes,
/// `uses_fields`.
fn style_base_form(id: &str, o: &PhpArray, cx: &SectionCtx<'_>, form: &mut PhpArray) {
    let uses_fields = style_uses_fields(cx.d, o);
    if uses_fields {
        let mut options = PhpArray::new();
        options.insert("", t("- None -", &[]));
        for (k, v) in field_labels(cx.d, true).iter() {
            options.insert(k.clone(), v.clone());
        }
        if options.len() > 1 {
            let mut grouping_list: Vec<PhpArray> = match o.get("grouping") {
                Some(Value::Array(g)) => g
                    .iter()
                    .map(|(_, v)| v.as_array().cloned().unwrap_or_default())
                    .collect(),
                Some(Value::String(s)) if !s.is_empty() => {
                    vec![arr(&[("field", Value::String(s.clone()))])]
                }
                _ => Vec::new(),
            };
            grouping_list.push(PhpArray::new());
            let mut grouping = PhpArray::new();
            for (i, g) in grouping_list.iter().enumerate() {
                let get = |k: &str, d: Value| match g.get(k) {
                    Some(v) => v.clone(),
                    None => d,
                };
                let invisible = || {
                    states(
                        "invisible",
                        &format!(":input[name=\"style_options[grouping][{i}][field]\"]"),
                        "value",
                        Value::str(""),
                    )
                };
                let mut item = PhpArray::new();
                item.insert(
                    "field",
                    el(&[
                        ("#type", Value::str("select")),
                        (
                            "#title",
                            t("Grouping field Nr.@number", &[("@number", Value::Int(i as i64 + 1))]),
                        ),
                        ("#options", Value::Array(options.clone())),
                        ("#default_value", get("field", Value::str(""))),
                        (
                            "#description",
                            t("You may optionally specify a field by which to group the records. Leave blank to not group.", &[]),
                        ),
                    ]),
                );
                item.insert(
                    "rendered",
                    el(&[
                        ("#type", Value::str("checkbox")),
                        ("#title", t("Use rendered output to group rows", &[])),
                        ("#default_value", get("rendered", Value::Bool(true))),
                        (
                            "#description",
                            t("If enabled the rendered output of the grouping field is used to group the rows.", &[]),
                        ),
                        ("#states", invisible()),
                    ]),
                );
                item.insert(
                    "rendered_strip",
                    el(&[
                        ("#type", Value::str("checkbox")),
                        ("#title", t("Remove tags from rendered output", &[])),
                        ("#default_value", get("rendered_strip", Value::Bool(false))),
                        ("#states", invisible()),
                    ]),
                );
                grouping.insert(i as i64, Value::Array(item));
            }
            form.insert("grouping", Value::Array(grouping));
        }
    }
    if matches!(id, "default" | "html_list" | "table") {
        let mut desc = to_str(&t("The class to provide on each row.", &[]));
        if uses_fields {
            desc.push(' ');
            desc.push_str(&to_str(&t("You may use field tokens as per the \"Replacement patterns\" used in \"Rewrite the output of this field\" for all fields.", &[])));
        }
        form.insert(
            "row_class",
            el(&[
                ("#title", t("Row class", &[])),
                ("#description", Value::str(&desc)),
                ("#type", Value::str("textfield")),
                (
                    "#default_value",
                    o.get("row_class").cloned().unwrap_or(Value::str("")),
                ),
            ]),
        );
        form.insert(
            "default_row_class",
            el(&[
                ("#title", t("Add views row classes", &[])),
                (
                    "#description",
                    t("Add the default row classes like @classes to the output. You can use this to quickly reduce the amount of markup the view provides by default, at the cost of making it more difficult to apply CSS.", &[("@classes", Value::str("views-row"))]),
                ),
                ("#type", Value::str("checkbox")),
                ("#default_value", o.get("default_row_class").cloned().unwrap_or(Value::Bool(true))),
            ]),
        );
    }
    if !uses_fields
        || o.get("uses_fields")
            .is_some_and(rupal_typed_data::php::to_bool)
    {
        form.insert(
            "uses_fields",
            el(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Force using fields", &[])),
                (
                    "#description",
                    t("If neither the row nor the style plugin supports fields, this field allows to enable them, so you can for example use group by.", &[]),
                ),
                ("#default_value", o.get("uses_fields").cloned().unwrap_or(Value::Bool(false))),
            ]),
        );
    }
}

/// `FieldPluginBase::clickSortable()` by plugin (the overrides returning
/// `FALSE` and the views data fields with `click sortable: FALSE`).
fn click_sortable(item: &PhpArray) -> bool {
    let plugin = str_of(item, "plugin_id");
    if plugin.ends_with("bulk_form")
        || matches!(
            plugin.as_str(),
            "entity_operations"
                | "dblog_operations"
                | "media_library_select_form"
                | "custom"
                | "counter"
                | "node_revision_link"
                | "node_revision_link_revert"
                | "node_revision_link_delete"
                | "taxonomy_index_tid"
                | "serialized"
        )
    {
        return false;
    }
    // EntityField: not a multiple field with "group multiple values".
    if plugin == "field"
        && item
            .get("group_rows")
            .is_none_or(rupal_typed_data::php::to_bool)
    {
        let key = format!("{}.{}", str_of(item, "table"), str_of(item, "field"));
        let multiple = crate::handler_options::info()
            .get("handlers")
            .and_then(Value::as_array)
            .and_then(|h| h.get("field"))
            .and_then(Value::as_array)
            .and_then(|h| h.get(key.as_str()))
            .and_then(Value::as_array)
            .and_then(|f| f.get("multiple"))
            .is_some_and(rupal_typed_data::php::to_bool);
        return !multiple;
    }
    true
}

/// `Table::sanitizeColumns()`.
fn sanitize_columns(columns: &PhpArray, fields: &PhpArray) -> PhpArray {
    let mut sanitized = PhpArray::new();
    for (field, _) in fields.iter() {
        sanitized.insert(field.clone(), rupal_form::php::key_value(field));
    }
    for (field, column) in columns.iter() {
        if !sanitized.contains_key(field.clone()) {
            continue;
        }
        let column_s = to_str(column);
        let field_s = rupal_form::php::key_str(field);
        let column_is_column = columns
            .get(column_s.as_str())
            .is_some_and(|c| to_str(c) == column_s)
            && sanitized
                .get(column_s.as_str())
                .is_some_and(rupal_typed_data::php::to_bool);
        if field_s == column_s || column_is_column {
            sanitized.insert(field.clone(), Value::str(&column_s));
        }
    }
    sanitized
}

/// `Table::buildOptionsForm()` after the base form.
fn table_form(o: &PhpArray, cx: &SectionCtx<'_>, form: &mut PhpArray) {
    let handlers = cx.d.handlers("field");
    if handlers.is_empty() {
        let text = to_str(&t(
            "You need at least one field before you can configure your table settings",
            &[],
        ));
        form.insert(
            "error_markup",
            el(&[(
                "#markup",
                Value::str(&format!(
                    "<div class=\"messages messages--error\">{text}</div>"
                )),
            )]),
        );
        return;
    }
    let opt = |k: &str| o.get(k).cloned().unwrap_or(Value::str(""));
    let truthy = |k: &str| o.get(k).is_some_and(rupal_typed_data::php::to_bool);
    form.insert(
        "class",
        el(&[
            ("#title", t("Table CSS classes", &[])),
            ("#type", Value::str("textfield")),
            (
                "#description",
                t(
                    "Classes to provide on the table. Separate multiple classes with a space. Example: classA classB",
                    &[],
                ),
            ),
            ("#default_value", opt("class")),
        ]),
    );
    form.insert(
        "override",
        el(&[
            ("#type", Value::str("checkbox")),
            (
                "#title",
                t("Override normal sorting if click sorting is used", &[]),
            ),
            ("#default_value", Value::Bool(truthy("override"))),
        ]),
    );
    form.insert(
        "sticky",
        el(&[
            ("#type", Value::str("checkbox")),
            (
                "#title",
                t("Enable Drupal style \"sticky\" table headers", &[]),
            ),
            ("#default_value", Value::Bool(truthy("sticky"))),
            (
                "#description",
                t(
                    "(Sticky header effects will not be active for preview below, only on live output.)",
                    &[],
                ),
            ),
        ]),
    );
    form.insert(
        "caption",
        el(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Caption for the table", &[])),
            (
                "#description",
                t(
                    "A title semantically associated with your table for increased accessibility.",
                    &[],
                ),
            ),
            ("#default_value", opt("caption")),
            ("#maxlength", Value::Int(255)),
        ]),
    );
    form.insert(
        "accessibility_details",
        el(&[
            ("#type", Value::str("details")),
            ("#title", t("Table details", &[])),
        ]),
    );
    form.insert(
        "summary",
        el(&[
            ("#title", t("Summary title", &[])),
            ("#type", Value::str("textfield")),
            ("#default_value", opt("summary")),
            ("#fieldset", Value::str("accessibility_details")),
        ]),
    );
    form.insert(
        "description",
        el(&[
            ("#title", t("Table description", &[])),
            ("#type", Value::str("textarea")),
            (
                "#description",
                t(
                    "Provide additional details about the table to increase accessibility.",
                    &[],
                ),
            ),
            ("#default_value", opt("description")),
            (
                "#states",
                states(
                    "visible",
                    "input[name=\"style_options[summary]\"]",
                    "filled",
                    Value::Bool(true),
                ),
            ),
            ("#fieldset", Value::str("accessibility_details")),
        ]),
    );
    form.insert("#theme", Value::str("views_ui_style_plugin_table"));
    let columns = match o.get("columns") {
        Some(Value::Array(c)) => sanitize_columns(c, &handlers),
        _ => sanitize_columns(&PhpArray::new(), &handlers),
    };
    let field_names = field_labels(cx.d, false);
    let default = match o.get("default") {
        Some(d) if columns.contains_key(rupal_form::php::value_key(d)) => d.clone(),
        _ => Value::Int(-1),
    };
    let info = match o.get("info") {
        Some(Value::Array(i)) => i.clone(),
        _ => PhpArray::new(),
    };
    let mut columns_el = PhpArray::new();
    let mut info_el = PhpArray::new();
    let mut default_el = PhpArray::new();
    for (field, column) in columns.iter() {
        let f = rupal_form::php::key_str(field);
        let selector = format!(":input[name=\"style_options[columns][{f}]\"]");
        let visible = || states("visible", &selector, "value", Value::str(&f));
        let finfo = match info.get(field.clone()) {
            Some(Value::Array(i)) => i.clone(),
            _ => PhpArray::new(),
        };
        let fopt = |k: &str| finfo.get(k).cloned();
        let args = [("@field", Value::str(&f))];
        columns_el.insert(
            field.clone(),
            el(&[
                ("#title", t("Columns for @field", &args)),
                ("#title_display", Value::str("invisible")),
                ("#type", Value::str("select")),
                ("#options", Value::Array(field_names.clone())),
                ("#default_value", column.clone()),
            ]),
        );
        let mut fi = PhpArray::new();
        let sortable = match handlers.get(field.clone()) {
            Some(Value::Array(item)) => click_sortable(item),
            _ => true,
        };
        if sortable {
            fi.insert(
                "sortable",
                el(&[
                    ("#title", t("Sortable for @field", &args)),
                    ("#title_display", Value::str("invisible")),
                    ("#type", Value::str("checkbox")),
                    (
                        "#default_value",
                        Value::Bool(
                            fopt("sortable").is_some_and(|v| rupal_typed_data::php::to_bool(&v)),
                        ),
                    ),
                    ("#states", visible()),
                ]),
            );
            let mut order_states = PhpArray::new();
            order_states.insert(selector.as_str(), el(&[("value", Value::str(&f))]));
            order_states.insert(
                format!(":input[name=\"style_options[info][{f}][sortable]\"]").as_str(),
                el(&[("checked", Value::Bool(true))]),
            );
            let mut orders = PhpArray::new();
            orders.insert("asc", t("Ascending", &[]));
            orders.insert("desc", t("Descending", &[]));
            fi.insert(
                "default_sort_order",
                el(&[
                    ("#title", t("Default sort order for @field", &args)),
                    ("#title_display", Value::str("invisible")),
                    ("#type", Value::str("select")),
                    ("#options", Value::Array(orders)),
                    (
                        "#default_value",
                        fopt("default_sort_order")
                            .filter(rupal_typed_data::php::to_bool)
                            .unwrap_or(Value::str("asc")),
                    ),
                    ("#states", el(&[("visible", Value::Array(order_states))])),
                ]),
            );
            let radio_id = unique_id(&format!("edit-default-{f}"), cx.ajax);
            default_el.insert(
                field.clone(),
                el(&[
                    ("#title", t("Default sort for @field", &args)),
                    ("#title_display", Value::str("invisible")),
                    ("#type", Value::str("radio")),
                    ("#return_value", Value::str(&f)),
                    ("#parents", list(&["style_options", "default"])),
                    ("#id", Value::str(&radio_id)),
                    ("#attributes", el(&[("id", Value::str(&radio_id))])),
                    ("#default_value", default.clone()),
                    ("#states", visible()),
                ]),
            );
        }
        let mut aligns = PhpArray::new();
        aligns.insert("", t("None", &[]));
        aligns.insert("views-align-left", t("Left", &[]));
        aligns.insert("views-align-center", t("Center", &[]));
        aligns.insert("views-align-right", t("Right", &[]));
        let or_default =
            |k: &str, d: Value| fopt(k).filter(|v| !matches!(v, Value::Null)).unwrap_or(d);
        fi.insert(
            "align",
            el(&[
                ("#title", t("Alignment for @field", &args)),
                ("#title_display", Value::str("invisible")),
                ("#type", Value::str("select")),
                (
                    "#default_value",
                    fopt("align")
                        .filter(rupal_typed_data::php::to_bool)
                        .unwrap_or(Value::str("")),
                ),
                ("#options", Value::Array(aligns)),
                ("#states", visible()),
            ]),
        );
        fi.insert(
            "separator",
            el(&[
                ("#title", t("Separator for @field", &args)),
                ("#title_display", Value::str("invisible")),
                ("#type", Value::str("textfield")),
                ("#size", Value::Int(10)),
                ("#default_value", or_default("separator", Value::str(""))),
                ("#states", visible()),
            ]),
        );
        fi.insert(
            "empty_column",
            el(&[
                ("#title", t("Hide empty column for @field", &args)),
                ("#title_display", Value::str("invisible")),
                ("#type", Value::str("checkbox")),
                (
                    "#default_value",
                    or_default("empty_column", Value::Bool(false)),
                ),
                ("#states", visible()),
            ]),
        );
        let mut priorities = PhpArray::new();
        priorities.insert("", t("High", &[]));
        priorities.insert("priority-medium", t("Medium", &[]));
        priorities.insert("priority-low", t("Low", &[]));
        fi.insert(
            "responsive",
            el(&[
                ("#title", t("Responsive setting for @field", &args)),
                ("#title_display", Value::str("invisible")),
                ("#type", Value::str("select")),
                ("#default_value", or_default("responsive", Value::str(""))),
                ("#options", Value::Array(priorities)),
                ("#states", visible()),
            ]),
        );
        fi.insert(
            "name",
            el(&[(
                "#markup",
                field_names
                    .get(field.clone())
                    .cloned()
                    .unwrap_or(Value::str("")),
            )]),
        );
        info_el.insert(field.clone(), Value::Array(fi));
    }
    default_el.insert(
        -1_i64,
        el(&[
            ("#title", t("No default sort", &[])),
            ("#title_display", Value::str("invisible")),
            ("#type", Value::str("radio")),
            ("#return_value", Value::Int(-1)),
            ("#parents", list(&["style_options", "default"])),
            ("#id", Value::str("edit-default-0")),
            ("#default_value", default),
        ]),
    );
    form.insert("columns", Value::Array(columns_el));
    form.insert("info", Value::Array(info_el));
    form.insert("default", Value::Array(default_el));
    form.insert(
        "empty_table",
        el(&[
            ("#type", Value::str("checkbox")),
            ("#title", t("Show the empty text in the table", &[])),
            (
                "#default_value",
                o.get("empty_table").cloned().unwrap_or(Value::Bool(false)),
            ),
            (
                "#description",
                t(
                    "Per default the table is hidden for an empty view. With this option it is possible to show an empty table with the text in it.",
                    &[],
                ),
            ),
        ]),
    );
    let text = to_str(&t(
        "Place fields into columns; you may combine multiple fields into the same column. If you do, the separator in the column specified will be used to separate the fields. Check the sortable box to make that column click sortable, and check the default sort radio to determine which column will be sorted by default, if any. You may control column order and field labels in the fields section.",
        &[],
    ));
    form.insert(
        "description_markup",
        el(&[(
            "#markup",
            Value::str(&format!(
                "<div class=\"js-form-item form-item description\">{text}</div>"
            )),
        )]),
    );
}

/// `ViewsUiThemeHooks::preprocessStylePluginTable()`.
pub fn preprocess_style_plugin_table(v: &mut PhpArray) {
    let Some(Value::Array(mut form)) = v.get("form").cloned() else {
        return;
    };
    let sub = |form: &PhpArray, a: &str, b: &ArrayKey| -> Value {
        form.get(a)
            .and_then(Value::as_array)
            .and_then(|x| x.get(b.clone()))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let info = |form: &PhpArray, id: &ArrayKey, k: &str| -> Value {
        form.get("info")
            .and_then(Value::as_array)
            .and_then(|x| x.get(id.clone()))
            .and_then(Value::as_array)
            .and_then(|x| x.get(k))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let mut header = PhpArray::new();
    for label in ["Field", "Column", "Align", "Separator"] {
        header.push(t(label, &[]));
    }
    for label in [
        "Sortable",
        "Default order",
        "Default sort",
        "Hide empty column",
        "Responsive",
    ] {
        header.push(el(&[
            ("data", t(label, &[])),
            ("align", Value::str("center")),
        ]));
    }
    let cell = |data: Value| el(&[("data", data)]);
    let center = |data: Value| el(&[("data", data), ("align", Value::str("center"))]);
    let mut rows = PhpArray::new();
    let ids: Vec<ArrayKey> = form
        .get("columns")
        .and_then(Value::as_array)
        .map(|c| {
            c.iter()
                .map(|(k, _)| k.clone())
                .filter(|k| !rupal_form::php::key_str(k).starts_with('#'))
                .collect()
        })
        .unwrap_or_default();
    for id in &ids {
        let mut row = PhpArray::new();
        row.push(cell(info(&form, id, "name")));
        row.push(cell(sub(&form, "columns", id)));
        row.push(cell(info(&form, id, "align")));
        row.push(cell(info(&form, id, "separator")));
        if rupal_typed_data::php::to_bool(&info(&form, id, "sortable")) {
            row.push(center(info(&form, id, "sortable")));
            row.push(center(info(&form, id, "default_sort_order")));
            row.push(center(sub(&form, "default", id)));
        } else {
            for _ in 0..3 {
                row.push(Value::str(""));
            }
        }
        row.push(center(info(&form, id, "empty_column")));
        row.push(center(info(&form, id, "responsive")));
        rows.push(Value::Array(row));
    }
    let mut none = PhpArray::new();
    none.push(el(&[("data", t("None", &[])), ("colspan", Value::Int(6))]));
    none.push(el(&[
        ("align", Value::str("center")),
        ("data", sub(&form, "default", &ArrayKey::Int(-1))),
    ]));
    none.push(el(&[("colspan", Value::Int(2))]));
    rows.push(Value::Array(none));
    form.remove("default");
    form.remove("info");
    form.remove("columns");
    // A template variable is printed without the element defaults of its
    // #type: Table::preRenderTable() (#responsive) here.
    let table = rupal_form::admin_elements::pre_render_table(crate::arr(&[
        ("#type", Value::str("table")),
        ("#theme", Value::str("table__views_ui_style_plugin_table")),
        ("#header", Value::Array(header)),
        ("#rows", Value::Array(rows)),
        ("#responsive", Value::Bool(true)),
        ("#sticky", Value::Bool(false)),
        ("#pre_render", Value::Array(PhpArray::new())),
        ("#defaults_loaded", Value::Bool(true)),
    ]));
    v.insert("table", Value::Array(table));
    v.insert("form", Value::Array(form));
}

/// `GridResponsive::buildOptionsForm()` after the base form.
fn grid_responsive_form(o: &PhpArray, form: &mut PhpArray) {
    let opt = |k: &str| o.get(k).cloned().unwrap_or(Value::Null);
    let width = || {
        let mut a = PhpArray::new();
        a.insert("style", Value::str("width: 6em;"));
        Value::Array(a)
    };
    let number = |title: &str, suffix: bool, desc: &str, key: &str, min: i64| {
        let mut e = PhpArray::new();
        e.insert("#type", Value::str("number"));
        e.insert("#title", t(title, &[]));
        if suffix {
            e.insert("#field_suffix", Value::str("px"));
        }
        e.insert("#attributes", width());
        e.insert("#description", t(desc, &[]));
        e.insert("#default_value", opt(key));
        e.insert("#required", Value::Bool(true));
        e.insert("#min", Value::Int(min));
        Value::Array(e)
    };
    form.insert(
        "columns",
        number(
            "Maximum number of columns",
            false,
            "The maximum number of columns that will be displayed within the grid.",
            "columns",
            1,
        ),
    );
    form.insert(
        "cell_min_width",
        number(
            "Minimum grid cell width",
            true,
            "The minimum width of the grid cells. If the grid container becomes narrow, the grid cells will reflow onto the next row as needed.",
            "cell_min_width",
            1,
        ),
    );
    form.insert(
        "grid_gutter",
        number(
            "Grid gutter spacing",
            true,
            "The spacing between the grid cells.",
            "grid_gutter",
            0,
        ),
    );
    let mut align = PhpArray::new();
    align.insert("horizontal", t("Horizontal", &[]));
    align.insert("vertical", t("Vertical", &[]));
    form.insert(
        "alignment",
        el(&[
            ("#type", Value::str("radios")),
            ("#title", t("Alignment", &[])),
            ("#options", Value::Array(align)),
            ("#default_value", opt("alignment")),
            (
                "#description",
                t("Horizontal alignment will place items starting in the upper left and moving right. Vertical alignment will place items starting in the upper left and moving down.", &[]),
            ),
        ]),
    );
}

/// `Grid::buildOptionsForm()` after the base form.
fn grid_form(o: &PhpArray, uses_fields: bool, form: &mut PhpArray) {
    let opt = |k: &str| o.get(k).cloned().unwrap_or(Value::Null);
    let tokens = to_str(&t(
        "You may use field tokens as per the \"Replacement patterns\" used in \"Rewrite the output of this field\" for all fields.",
        &[],
    ));
    let with_tokens = |s: &str| {
        let mut d = to_str(&t(s, &[]));
        if uses_fields {
            d.push(' ');
            d.push_str(&tokens);
        }
        Value::str(&d)
    };
    form.insert(
        "columns",
        el(&[
            ("#type", Value::str("number")),
            ("#title", t("Number of columns", &[])),
            ("#default_value", opt("columns")),
            ("#required", Value::Bool(true)),
            ("#min", Value::Int(1)),
        ]),
    );
    form.insert(
        "automatic_width",
        el(&[
            ("#type", Value::str("checkbox")),
            ("#title", t("Automatic width", &[])),
            (
                "#description",
                t("The width of each column will be calculated automatically based on the number of columns provided. If additional classes are entered or a theme injects classes based on a grid system, disabling this option may prove beneficial.", &[]),
            ),
            ("#default_value", opt("automatic_width")),
        ]),
    );
    let mut align = PhpArray::new();
    align.insert("horizontal", t("Horizontal", &[]));
    align.insert("vertical", t("Vertical", &[]));
    form.insert(
        "alignment",
        el(&[
            ("#type", Value::str("radios")),
            ("#title", t("Alignment", &[])),
            ("#options", Value::Array(align)),
            ("#default_value", opt("alignment")),
            (
                "#description",
                t("Horizontal alignment will place items starting in the upper left and moving right. Vertical alignment will place items starting in the upper left and moving down.", &[]),
            ),
        ]),
    );
    form.insert(
        "col_class_default",
        el(&[
            ("#title", t("Default column classes", &[])),
            (
                "#description",
                t("Add the default views column classes like views-col, col-1 and clearfix to the output. You can use this to quickly reduce the amount of markup the view provides by default, at the cost of making it more difficult to apply CSS.", &[]),
            ),
            ("#type", Value::str("checkbox")),
            ("#default_value", opt("col_class_default")),
        ]),
    );
    form.insert(
        "col_class_custom",
        el(&[
            ("#title", t("Custom column class", &[])),
            (
                "#description",
                with_tokens("Additional classes to provide on each column. Separated by a space."),
            ),
            ("#type", Value::str("textfield")),
            ("#default_value", opt("col_class_custom")),
        ]),
    );
    form.insert(
        "row_class_default",
        el(&[
            ("#title", t("Default row classes", &[])),
            (
                "#description",
                t("Adds the default views row classes like views-row, row-1 and clearfix to the output. You can use this to quickly reduce the amount of markup the view provides by default, at the cost of making it more difficult to apply CSS.", &[]),
            ),
            ("#type", Value::str("checkbox")),
            ("#default_value", opt("row_class_default")),
        ]),
    );
    form.insert(
        "row_class_custom",
        el(&[
            ("#title", t("Custom row class", &[])),
            (
                "#description",
                with_tokens("Additional classes to provide on each row. Separated by a space."),
            ),
            ("#type", Value::str("textfield")),
            ("#default_value", opt("row_class_custom")),
        ]),
    );
}

/// The rest of `SqlBase::buildOptionsForm()` (+ `Full`).
fn sql_pager_form(id: &str, o: &PhpArray, form: &mut PhpArray, sub: &dyn Fn(&str, &str) -> Value) {
    let opt = |k: &str| o.get(k).cloned().unwrap_or(Value::Null);
    let number = |title: &str, desc: &str, v: Value| {
        el(&[
            ("#type", Value::str("number")),
            ("#min", Value::Int(0)),
            ("#title", t(title, &[])),
            ("#description", t(desc, &[])),
            ("#default_value", v),
        ])
    };
    form.insert(
        "id",
        number(
            "Pager ID",
            "Unless you're experiencing problems with pagers related to this view, you should leave this at 0. If using multiple pagers on one page you may need to set this number to a higher value so as not to conflict within the ?page= array. Large values will add a lot of commas to your URLs, so avoid if possible.",
            opt("id"),
        ),
    );
    form.insert(
        "total_pages",
        number(
            "Number of pages",
            "Leave empty to show all pages.",
            opt("total_pages"),
        ),
    );
    let textfield = |title: &str, v: Value| {
        arr(&[
            ("#type", Value::str("textfield")),
            ("#title", t(title, &[])),
            ("#default_value", v),
        ])
    };
    let mut tags = arr(&[
        ("#type", Value::str("details")),
        ("#open", Value::Bool(true)),
        ("#tree", Value::Bool(true)),
        ("#title", t("Pager link labels", &[])),
        ("#input", Value::Bool(true)),
    ]);
    tags.insert(
        "previous",
        Value::Array(textfield(
            "Previous page link text",
            sub("tags", "previous"),
        )),
    );
    tags.insert(
        "next",
        Value::Array(textfield("Next page link text", sub("tags", "next"))),
    );
    if id == "full" {
        let mut first = textfield("First page link text", sub("tags", "first"));
        first.insert("#weight", Value::Int(-10));
        tags.insert("first", Value::Array(first));
        let mut last = textfield("Last page link text", sub("tags", "last"));
        last.insert("#weight", Value::Int(10));
        tags.insert("last", Value::Array(last));
    }
    form.insert("tags", Value::Array(tags));
    let invisible = |name: &str| {
        states(
            "invisible",
            &format!("input[name=\"pager_options[expose][{name}]\"]"),
            "checked",
            Value::Bool(false),
        )
    };
    let mut expose = arr(&[
        ("#type", Value::str("details")),
        ("#open", Value::Bool(true)),
        ("#tree", Value::Bool(true)),
        ("#title", t("Exposed options", &[])),
        ("#input", Value::Bool(true)),
        (
            "#description",
            t(
                "Allow user to control selected display options for this view.",
                &[],
            ),
        ),
    ]);
    expose.insert(
        "items_per_page",
        el(&[
            ("#type", Value::str("checkbox")),
            (
                "#title",
                t(
                    "Allow user to control the number of items displayed in this view",
                    &[],
                ),
            ),
            ("#default_value", sub("expose", "items_per_page")),
        ]),
    );
    let mut label = textfield(
        "Items per page label",
        sub("expose", "items_per_page_label"),
    );
    label.insert("#required", Value::Bool(true));
    label.insert("#states", invisible("items_per_page"));
    // `#required` comes before `#default_value` in PHP's array.
    let label = reorder(
        label,
        &["#type", "#title", "#required", "#default_value", "#states"],
    );
    expose.insert("items_per_page_label", Value::Array(label));
    expose.insert(
        "items_per_page_options",
        el(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Exposed items per page options", &[])),
            ("#required", Value::Bool(true)),
            (
                "#description",
                t("Set between which values the user can choose when determining the items per page. Separated by comma.", &[]),
            ),
            ("#default_value", sub("expose", "items_per_page_options")),
            ("#states", invisible("items_per_page")),
        ]),
    );
    expose.insert(
        "items_per_page_options_all",
        el(&[
            ("#type", Value::str("checkbox")),
            ("#title", t("Allow user to display all items", &[])),
            (
                "#default_value",
                sub("expose", "items_per_page_options_all"),
            ),
        ]),
    );
    expose.insert(
        "items_per_page_options_all_label",
        el(&[
            ("#type", Value::str("textfield")),
            ("#title", t("All items label", &[])),
            (
                "#default_value",
                sub("expose", "items_per_page_options_all_label"),
            ),
            ("#states", invisible("items_per_page_options_all")),
        ]),
    );
    expose.insert(
        "offset",
        el(&[
            ("#type", Value::str("checkbox")),
            (
                "#title",
                t(
                    "Allow user to specify number of items skipped from beginning of this view.",
                    &[],
                ),
            ),
            ("#default_value", sub("expose", "offset")),
        ]),
    );
    expose.insert(
        "offset_label",
        el(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Offset label", &[])),
            ("#required", Value::Bool(true)),
            ("#default_value", sub("expose", "offset_label")),
            ("#states", invisible("offset")),
        ]),
    );
    form.insert("expose", Value::Array(expose));
    if id == "full" {
        // Full::buildOptionsForm() adds `quantity` after the parent form.
        form.insert(
            "quantity",
            number(
                "Number of pager links visible",
                "Specify the number of links to pages to display in the pager.",
                opt("quantity"),
            ),
        );
    }
}

fn reorder(a: PhpArray, keys: &[&str]) -> PhpArray {
    let mut out = PhpArray::new();
    for k in keys {
        if let Some(v) = a.get(*k) {
            out.insert(*k, v.clone());
        }
    }
    for (k, v) in a.iter() {
        if !out.contains_key(k.clone()) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// `ExposedFormPluginBase::buildOptionsForm()`.
fn exposed_form_basic(o: &PhpArray, form: &mut PhpArray) {
    let opt = |k: &str| o.get(k).cloned().unwrap_or(Value::Null);
    let checked = |name: &str, on: bool| {
        states(
            if on { "visible" } else { "invisible" },
            &format!("input[name=\"exposed_form_options[{name}]\"]"),
            "checked",
            Value::Bool(on),
        )
    };
    form.insert(
        "submit_button",
        el(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Submit button text", &[])),
            ("#default_value", opt("submit_button")),
            ("#required", Value::Bool(true)),
        ]),
    );
    form.insert(
        "reset_button",
        el(&[
            ("#type", Value::str("checkbox")),
            (
                "#title",
                t(
                    "Include reset button (resets all applied exposed filters)",
                    &[],
                ),
            ),
            ("#default_value", opt("reset_button")),
        ]),
    );
    form.insert(
        "reset_button_label",
        el(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Reset button label", &[])),
            (
                "#description",
                t(
                    "Text to display in the reset button of the exposed form.",
                    &[],
                ),
            ),
            ("#default_value", opt("reset_button_label")),
            ("#required", Value::Bool(true)),
            ("#states", checked("reset_button", false)),
        ]),
    );
    form.insert(
        "exposed_sorts_label",
        el(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Exposed sorts label", &[])),
            ("#default_value", opt("exposed_sorts_label")),
            ("#required", Value::Bool(true)),
        ]),
    );
    form.insert(
        "expose_sort_order",
        el(&[
            ("#type", Value::str("checkbox")),
            ("#title", t("Allow people to choose the sort order", &[])),
            (
                "#description",
                t("If sort order is not exposed, the sort criteria settings for each sort will determine its order.", &[]),
            ),
            ("#default_value", opt("expose_sort_order")),
        ]),
    );
    for (key, title) in [
        ("sort_asc_label", "Label for ascending sort"),
        ("sort_desc_label", "Label for descending sort"),
    ] {
        form.insert(
            key,
            el(&[
                ("#type", Value::str("textfield")),
                ("#title", t(title, &[])),
                ("#default_value", opt(key)),
                ("#required", Value::Bool(true)),
                ("#states", checked("expose_sort_order", true)),
            ]),
        );
    }
}

/// `validateOptionsForm()` of a section: errors by element name.
pub fn validate_section(
    section: &str,
    d: &Display<'_>,
    state: &mut FormState,
) -> rupal_form::Result<()> {
    let value = |state: &FormState, path: &[&str]| -> Value {
        let mut v = state.get_value(path[0]).cloned().unwrap_or(Value::Null);
        for p in &path[1..] {
            v = v
                .as_array()
                .and_then(|a| a.get(*p))
                .cloned()
                .unwrap_or(Value::Null);
        }
        v
    };
    match section {
        // DisplayPluginBase::validateOptionsForm(): a machine name, unique
        // among the display IDs (`$display->new_id` of a handler object is
        // never set: the stored `new_id`s are not compared).
        "display_id" => {
            let id = value(state, &["display_id"]);
            if rupal_typed_data::php::to_bool(&id) {
                let id = to_str(&id);
                if id
                    .chars()
                    .any(|c| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))
                {
                    state.set_error_by_name(
                        "display_id",
                        t("Display machine name must contain only lowercase letters, numbers, or underscores.", &[]),
                    )?;
                }
                let taken = d
                    .view_values()
                    .get("display")
                    .and_then(Value::as_array)
                    .is_some_and(|all| {
                        all.iter().any(|(k, _)| {
                            let other = rupal_form::php::key_str(k);
                            other != d.id && other == id
                        })
                    });
                if taken {
                    state
                        .set_error_by_name("display_id", t("Display id should be unique.", &[]))?;
                }
            }
        }
        "path" => {
            let path = to_str(&value(state, &["path"]));
            for error in validate_path(&path) {
                state.set_error_by_name("path", markup_value(&error))?;
            }
            let trimmed = path.trim_matches(|c| c == '/' || c == ' ').to_owned();
            state.set_value("path", Value::str(&trimmed));
        }
        // Page::validateOptionsForm().
        "menu" => {
            let path = d.path();
            let menu_type = to_str(&value(state, &["menu", "type"]));
            if menu_type == "normal" && path.contains('%') {
                state.set_error_by_name(
                    "menu][type",
                    t(
                        "Views cannot create normal menu links for paths with a % in them.",
                        &[],
                    ),
                )?;
            }
            if (menu_type == "default tab" || menu_type == "tab")
                && path.rsplit('/').next() == Some("%")
            {
                state.set_error_by_name(
                    "menu][type",
                    t("A display whose path ends with a % cannot be a tab.", &[]),
                )?;
            }
            if menu_type != "none"
                && !rupal_typed_data::php::to_bool(&value(state, &["menu", "title"]))
            {
                state.set_error_by_name(
                    "menu][title",
                    t("Title is required for this menu type.", &[]),
                )?;
            }
        }
        // Time::validateOptionsForm().
        "cache_options" if display_plugin(d, "cache").0 == "time" => {
            for field in ["output_lifespan", "results_lifespan"] {
                let custom = format!("{field}_custom");
                if to_str(&value(state, &["cache_options", field])) == "custom"
                    && rupal_form::php::num(&to_str(&value(state, &["cache_options", &custom])))
                        .is_none()
                {
                    state.set_error_by_name(
                        &format!("cache_options][{custom}"),
                        t("Custom time values must be numeric.", &[]),
                    )?;
                }
            }
        }
        // StylePluginBase::validateOptionsForm(): no grouping without a field.
        "style_options" => {
            if let Some(groupings) = value(state, &["style_options", "grouping"])
                .as_array()
                .cloned()
            {
                let mut style = value(state, &["style_options"])
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let kept: PhpArray = groupings
                    .iter()
                    .filter(|(_, g)| {
                        g.as_array()
                            .and_then(|g| g.get("field"))
                            .is_some_and(rupal_typed_data::php::to_bool)
                    })
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                style.insert("grouping", Value::Array(kept));
                state.set_value("style_options", Value::Array(style));
            }
        }
        "pager_options" => {
            let (id, _) = display_plugin(d, "pager");
            if matches!(id.as_str(), "full" | "mini") {
                let exposed = to_str(&value(
                    state,
                    &["pager_options", "expose", "items_per_page_options"],
                ));
                let options: Vec<&str> = exposed.split(',').collect();
                let error = exposed.contains('.')
                    || options.iter().any(|o| {
                        rupal_form::php::num(o).is_none()
                            || rupal_typed_data::php::to_int(&Value::str(o)) == 0
                    });
                if error {
                    state.set_error_by_name(
                        "pager_options][expose][items_per_page_options",
                        t("Insert a list of integer numeric values separated by commas: e.g: 10, 20, 50, 100", &[]),
                    )?;
                }
                let expose_ipp = value(state, &["pager_options", "expose", "items_per_page"]);
                let ipp = value(state, &["pager_options", "items_per_page"]);
                if rupal_typed_data::php::to_bool(&expose_ipp)
                    && rupal_typed_data::php::to_bool(&ipp)
                {
                    let n = to_str(&ipp);
                    // array_search() with loose ==.
                    if !options
                        .iter()
                        .any(|o| rupal_form::php::loose_eq(&Value::str(o), &Value::str(&n)))
                    {
                        state.set_error_by_name(
                            "pager_options][expose][items_per_page_options",
                            t(
                                "The <em>Exposed items per page</em> field's options must include the value from the <em>Items per page</em> field (@items_per_page).",
                                &[("@items_per_page", Value::str(&n))],
                            ),
                        )?;
                    }
                }
            }
        }
        "query" => {
            // Sql::elementValidateTags() (`#element_validate` of the tags).
            let tags = value(state, &["query", "options", "query_tags"]);
            if !matches!(tags, Value::Array(_))
                && to_str(&tags).split(',').any(|tag| {
                    tag.trim()
                        .chars()
                        .any(|c| !(c.is_ascii_lowercase() || c == '_'))
                })
            {
                state.set_error_by_name(
                    "query][options][query_tags",
                    t(
                        "The query tags may only contain lower-case alphabetical characters and underscores.",
                        &[],
                    ),
                )?;
            }
        }
        "access_options" => {
            let (id, _) = display_plugin(d, "access");
            if id == "role" {
                let roles = value(state, &["access_options", "role"]);
                let mut kept = PhpArray::new();
                for (k, v) in roles.as_array().map(PhpArray::iter).into_iter().flatten() {
                    if rupal_typed_data::php::to_bool(v) {
                        kept.insert(k.clone(), v.clone());
                    }
                }
                if kept.is_empty() {
                    state.set_error_by_name(
                        "access_options][role",
                        t(
                            "You must select at least one role if type is \"by role\"",
                            &[],
                        ),
                    )?;
                }
                let mut access = value(state, &["access_options"])
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                access.insert("role", Value::Array(kept));
                state.set_value("access_options", Value::Array(access));
            }
        }
        _ => {}
    }
    Ok(())
}

/// `PathPluginBase::validatePath()`.
#[must_use]
pub fn validate_path(path: &str) -> Vec<String> {
    let mut errors = Vec::new();
    if path.starts_with('%') {
        errors.push(to_str(&t(
            "\"%\" may not be used for the first segment of a path.",
            &[],
        )));
    }
    let (p, query) = match path.split_once('?') {
        Some((p, q)) => (p, q),
        None => (path, ""),
    };
    let p = p.split('#').next().unwrap_or_default();
    if p.is_empty() {
        errors.push(to_str(&t("Path is empty.", &[])));
    }
    if !query.split('#').next().unwrap_or_default().is_empty() {
        errors.push(to_str(&t("No query allowed.", &[])));
    }
    if path.split('/').any(|s| {
        s.strip_prefix('%')
            .is_some_and(|r| rupal_form::php::num(r).is_some())
    }) {
        errors.push(to_str(&t(
            "Numeric placeholders may not be used. Use plain placeholders (%).",
            &[],
        )));
    }
    errors
}

/// What [`submit_section`] does to the view.
#[derive(Debug, Default)]
pub struct SectionSubmit {
    /// `setOption()` calls in order.
    pub sets: Vec<(String, Value)>,
    /// Options removed from the display (`unset()`).
    pub unsets: Vec<String>,
    /// A form to add to the stack (`addFormToStack('display', $id, ...)`).
    pub stack: Option<String>,
    /// `$this->display['new_id']` (the machine name section).
    pub new_id: Option<Value>,
}

/// `submitOptionsForm()` of a section of this module.
#[must_use]
pub fn submit_section(section: &str, d: &Display<'_>, state: &FormState) -> Option<SectionSubmit> {
    let value = |k: &str| state.get_value(k).cloned().unwrap_or(Value::Null);
    let mut out = SectionSubmit::default();
    match section {
        "path" => out.sets.push(("path".into(), value("path"))),
        "menu" => {
            let mut menu = value("menu").as_array().cloned().unwrap_or_default();
            let parent = menu.get("parent").map(to_str).unwrap_or_default();
            let (name, parent) = match parent.split_once(':') {
                Some((n, p)) => (n.to_owned(), Value::str(p)),
                // explode() of a value without ':' leaves the parent unset.
                None => (parent.clone(), Value::Null),
            };
            menu.insert("menu_name", Value::str(&name));
            menu.insert("parent", parent);
            let default_tab = to_str(menu.get("type").unwrap_or(&Value::Null)) == "default tab";
            out.sets.push(("menu".into(), Value::Array(menu)));
            if default_tab {
                out.stack = Some("tab_options".into());
            }
        }
        // Attachment::submitOptionsForm(): array_filter() of the displays.
        "displays" if d.plugin == "attachment" => {
            let kept: PhpArray = value(section)
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter(|(_, v)| rupal_typed_data::php::to_bool(v))
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect()
                })
                .unwrap_or_default();
            out.sets.push((section.into(), Value::Array(kept)));
        }
        "tab_options" | "block_description" | "block_category" | "allow" | "block_hide_empty"
        | "displays" => out.sets.push((section.into(), value(section))),
        "inherit_arguments"
        | "inherit_exposed_filters"
        | "inherit_pager"
        | "render_pager"
        | "attachment_position"
            if d.plugin == "attachment" =>
        {
            out.sets.push((section.into(), value(section)));
        }
        // DisplayPluginBase::submitOptionsForm(): the rename happens on save.
        "display_id" => {
            if let Some(v) = state.get_value("display_id") {
                out.new_id = Some(v.clone());
            }
        }
        "use_admin_theme" => {
            if !rupal_typed_data::php::to_bool(&value("use_admin_theme")) {
                out.unsets.push("use_admin_theme".into());
            } else {
                out.sets
                    .push(("use_admin_theme".into(), value("use_admin_theme")));
            }
        }
        "link_display" => {
            out.sets.push(("link_url".into(), value("link_url")));
            out.sets
                .push(("link_display".into(), value("link_display")));
        }
        "exposed_block" => out.sets.push((
            "exposed_block".into(),
            Value::Bool(rupal_typed_data::php::to_bool(&value("exposed_block"))),
        )),
        "rendering_language" => {
            out.sets
                .push(("rendering_language".into(), value("rendering_language")));
        }
        "query" => {
            let mut query = value("query").as_array().cloned().unwrap_or_default();
            let mut options = query
                .get("options")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            // Sql::submitOptionsForm(): the tags as a list (once).
            if let Some(tags) = options.get("query_tags").cloned()
                && !matches!(tags, Value::Array(_))
            {
                // array_filter() keeps the keys of the kept tags.
                let mut keyed = PhpArray::new();
                for (i, tag) in to_str(&tags).split(',').map(str::trim).enumerate() {
                    if !tag.is_empty() && tag != "0" {
                        keyed.insert(i as i64, Value::str(tag));
                    }
                }
                options.insert("query_tags", Value::Array(keyed));
            }
            query.insert("options", Value::Array(options));
            out.sets.push(("query".into(), Value::Array(query)));
        }
        "access" | "cache" | "exposed_form" | "pager" | "row" | "style" => {
            let stored = d
                .option(section)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let (current, _) = d.plugin_of(section);
            let new_type = value(section)
                .as_array()
                .and_then(|a| a.get("type"))
                .map(to_str)
                .unwrap_or_default();
            if current != new_type
                && let Some(def) = plugin_def(section, &new_type)
            {
                let old = stored
                    .get("options")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut options = def.options.clone();
                unpack_options(&mut options, &old, &def.definition, true);
                filter_by_defined_options(&mut options, &def.definition);
                out.sets.push((
                    section.into(),
                    Value::Array(arr(&[
                        ("type", Value::str(&new_type)),
                        ("options", Value::Array(options)),
                    ])),
                ));
                if def.uses_options {
                    out.stack = Some(format!("{section}_options"));
                }
            }
        }
        "access_options"
        | "cache_options"
        | "exposed_form_options"
        | "pager_options"
        | "style_options"
        | "row_options" => {
            let kind = section.trim_end_matches("_options");
            let mut options = d
                .option(kind)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if !options.contains_key("type") {
                let (id, _) = d.plugin_of(kind);
                options.insert("type", Value::str(&id));
            }
            let mut submitted = value(section);
            // Fields::submitOptionsForm(): array_filter() of the inline fields.
            if section == "row_options"
                && d.plugin_of("row").0 == "fields"
                && let Value::Array(row) = &mut submitted
                && let Some(Value::Array(inline)) = row.get("inline").cloned()
            {
                let kept: PhpArray = inline
                    .iter()
                    .filter(|(_, v)| rupal_typed_data::php::to_bool(v))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                row.insert("inline", Value::Array(kept));
            }
            options.insert("options", submitted);
            out.sets.push((kind.into(), Value::Array(options)));
        }
        _ => return None,
    }
    Some(out)
}
