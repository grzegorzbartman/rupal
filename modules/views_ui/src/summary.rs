//! What the edit page shows of a display: `DisplayPluginBase::optionsSummary()`
//! of the display plugins (`default`, `page`, `feed`, `block`, `embed`,
//! `attachment`, `entity_reference`), the option helpers (`getOption()`,
//! `isDefaulted()`, `defaultableSections()`), and the handler labels of
//! `ViewEditForm::getFormBucket()` (`adminLabel(TRUE)`, `adminSummary()`).
//!
//! The labels of the views data (group, title, `title short`, the handler
//! types) come from `src/data/views_data_labels.rs`, dumped from PHP for the
//! standard profile (`tests/fixtures/views_data_labels.php`): a stand-in until
//! the modules register their full views data. The golden test compares every display of the default views
//! with PHP (`tests/fixtures/edit_summaries.json`).

use std::sync::OnceLock;

use rupal_form::php::str_of;
use rupal_php_compat::{PhpArray, Value};

/// The labels of one views data field.
#[derive(Debug, Clone, Default)]
pub struct FieldLabels {
    raw: PhpArray,
}

impl FieldLabels {
    pub(crate) fn get(&self, key: &str) -> Option<String> {
        match self.raw.get(key) {
            Some(Value::String(s)) => Some(String::from_utf8_lossy(s).into_owned()),
            _ => None,
        }
    }

    /// The handler definition's value: `<type> <key>`, else the field's.
    #[must_use]
    pub fn handler(&self, handler_type: &str, key: &str) -> Option<String> {
        self.get(&format!("{handler_type} {key}"))
            .or_else(|| self.get(key))
    }

    /// The handler types the field has (`field`, `filter`, ...).
    #[must_use]
    pub fn types(&self) -> Vec<String> {
        match self.raw.get("types") {
            Some(Value::Array(a)) => a.iter().map(|(_, v)| rupal_form::php::to_str(v)).collect(),
            _ => Vec::new(),
        }
    }
}

/// The views data labels (`src/data/views_data_labels.rs`).
#[derive(Debug, Default)]
pub struct Labels {
    tables: PhpArray,
}

impl Labels {
    /// The labels shipped with the crate.
    pub fn get() -> &'static Self {
        static L: OnceLock<Labels> = OnceLock::new();
        L.get_or_init(|| {
            let tables = crate::data::views_data_labels::VIEWS_DATA_LABELS.to_array();
            Self { tables }
        })
    }

    pub(crate) fn table(&self, table: &str) -> Option<&PhpArray> {
        match self.tables.get(table) {
            Some(Value::Array(a)) => Some(a),
            _ => None,
        }
    }

    /// The table group (`Content`).
    #[must_use]
    pub fn group(&self, table: &str) -> String {
        self.table(table)
            .map(|t| str_of(t, "group"))
            .unwrap_or_default()
    }

    /// `$data['table']['base']['title']` (`Content`), when the table is a
    /// base table.
    #[must_use]
    pub fn base_title(&self, table: &str) -> Option<String> {
        self.table(table)
            .map(|t| str_of(t, "base_title"))
            .filter(|s| !s.is_empty())
    }

    /// The labels of a field.
    #[must_use]
    pub fn field(&self, table: &str, field: &str) -> Option<FieldLabels> {
        let t = self.table(table)?;
        match t.get("fields") {
            Some(Value::Array(f)) => match f.get(field) {
                Some(Value::Array(raw)) => Some(FieldLabels { raw: raw.clone() }),
                _ => None,
            },
            _ => None,
        }
    }

    /// The table names in order.
    #[must_use]
    pub fn tables(&self) -> Vec<String> {
        self.tables
            .iter()
            .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
            .collect()
    }

    /// The field names of a table in order.
    #[must_use]
    pub fn fields(&self, table: &str) -> Vec<String> {
        match self.table(table).and_then(|t| t.get("fields")) {
            Some(Value::Array(f)) => f
                .iter()
                .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// The handler types of `ViewExecutable::getHandlerTypes()` in the edit
/// page's order: (type, plural, title, ltitle).
pub const HANDLER_TYPES: &[(&str, &str, &str, &str)] = &[
    ("field", "fields", "Fields", "fields"),
    (
        "argument",
        "arguments",
        "Contextual filters",
        "contextual filters",
    ),
    ("sort", "sorts", "Sort criteria", "sort criteria"),
    ("filter", "filters", "Filter criteria", "filter criteria"),
    (
        "relationship",
        "relationships",
        "Relationships",
        "relationships",
    ),
    ("header", "header", "Header", "header"),
    ("footer", "footer", "Footer", "footer"),
    (
        "empty",
        "empty",
        "No results behavior",
        "no results behavior",
    ),
];

/// The handler type's (plural, title, ltitle).
#[must_use]
pub fn handler_type(t: &str) -> Option<(&'static str, &'static str, &'static str)> {
    HANDLER_TYPES
        .iter()
        .find(|(k, ..)| *k == t)
        .map(|(_, p, ti, l)| (*p, *ti, *l))
}

fn arr<'a>(a: &'a PhpArray, key: &str) -> Option<&'a PhpArray> {
    match a.get(key) {
        Some(Value::Array(x)) => Some(x),
        _ => None,
    }
}

fn truthy(v: Option<&Value>) -> bool {
    v.is_some_and(rupal_typed_data::php::to_bool)
}

fn text(v: Option<&Value>) -> String {
    v.map(rupal_form::php::to_str).unwrap_or_default()
}

/// `DateFormatter::formatInterval($interval, $granularity)` (English).
#[must_use]
pub fn format_interval(interval: i64, granularity: usize) -> String {
    const UNITS: [(&str, &str, i64); 7] = [
        ("year", "years", 31_536_000),
        ("month", "months", 2_592_000),
        ("week", "weeks", 604_800),
        ("day", "days", 86_400),
        ("hour", "hours", 3_600),
        ("min", "min", 60),
        ("sec", "sec", 1),
    ];
    let mut interval = interval;
    let mut granularity = granularity;
    let mut out: Vec<String> = Vec::new();
    for (one, many, value) in UNITS {
        if interval >= value {
            let n = interval / value;
            out.push(format!("{n} {}", if n == 1 { one } else { many }));
            interval %= value;
            granularity = granularity.saturating_sub(1);
        } else if !out.is_empty() {
            break;
        }
        if granularity == 0 {
            break;
        }
    }
    if out.is_empty() {
        t("0 sec")
    } else {
        out.join(" ")
    }
}

/// The sections of `defaultableSections()` (section → options).
pub fn defaultable(section: &str) -> &'static [&'static str] {
    match section {
        "access" => &["access"],
        "cache" => &["cache"],
        "title" => &["title"],
        "css_class" => &["css_class"],
        "use_ajax" => &["use_ajax"],
        "hide_attachment_summary" => &["hide_attachment_summary"],
        "show_admin_links" => &["show_admin_links"],
        "group_by" => &["group_by"],
        "query" => &["query"],
        "use_more" | "use_more_always" | "use_more_text" => {
            &["use_more", "use_more_always", "use_more_text"]
        }
        "link_display" | "link_url" => &["link_display", "link_url"],
        "style" | "row" => &["style", "row"],
        "pager" => &["pager"],
        "exposed_form" => &["exposed_form"],
        "header" => &["header"],
        "footer" => &["footer"],
        "empty" => &["empty"],
        "relationships" => &["relationships"],
        "fields" => &["fields"],
        "sorts" => &["sorts"],
        "arguments" => &["arguments"],
        "filters" | "filter_groups" => &["filters", "filter_groups"],
        _ => &[],
    }
}

/// A display of a view with the option logic of `DisplayPluginBase`.
#[derive(Debug, Clone)]
pub struct Display<'a> {
    view: &'a PhpArray,
    /// The display ID.
    pub id: String,
    /// The display plugin ID (`page`).
    pub plugin: String,
}

impl<'a> Display<'a> {
    /// The display `id` of the view's values (`None` when missing).
    #[must_use]
    pub fn new(view: &'a PhpArray, id: &str) -> Option<Self> {
        let d = arr(arr(view, "display")?, id)?;
        Some(Self {
            view,
            id: id.to_owned(),
            plugin: str_of(d, "display_plugin"),
        })
    }

    /// The view's values the display belongs to.
    #[must_use]
    pub fn view_values(&self) -> &'a PhpArray {
        self.view
    }

    fn raw(&self, id: &str) -> Option<&'a PhpArray> {
        arr(arr(self.view, "display")?, id)
    }

    /// The display array (`id`, `display_title`, `display_options`, ...).
    #[must_use]
    pub fn display(&self) -> PhpArray {
        self.raw(&self.id).cloned().unwrap_or_default()
    }

    fn own_options(&self) -> Option<&'a PhpArray> {
        arr(self.raw(&self.id)?, "display_options")
    }

    fn default_options(&self) -> Option<&'a PhpArray> {
        arr(self.raw("default")?, "display_options")
    }

    /// `isDefaultDisplay()`.
    #[must_use]
    pub fn is_default_display(&self) -> bool {
        self.plugin == "default"
    }

    /// `usesPager()`: page, block, embed, attachment, default.
    #[must_use]
    pub fn uses_pager(&self) -> bool {
        // Attachment::$usesPager.
        !matches!(
            self.plugin.as_str(),
            "feed" | "entity_reference" | "attachment"
        )
    }

    /// `options['defaults'][$option]` with the plugin's default.
    fn defaults_flag(&self, option: &str) -> bool {
        let feed_option = self.plugin == "feed" && option == "sitename_title";
        if self.is_default_display() || (defaultable(option).is_empty() && !feed_option) {
            return false;
        }
        if let Some(d) = self.own_options().and_then(|o| arr(o, "defaults"))
            && let Some(v) = d.get(option)
        {
            return rupal_typed_data::php::to_bool(v);
        }
        if self.plugin == "feed" && matches!(option, "style" | "row" | "sitename_title") {
            return false;
        }
        if option == "display_description" {
            return false;
        }
        option != "pager" || self.uses_pager()
    }

    /// `isDefaulted($option)`.
    #[must_use]
    pub fn is_defaulted(&self, option: &str) -> bool {
        !self.is_default_display() && self.defaults_flag(option)
    }

    /// `defaultableSections($section)` of this display's plugin (`Feed`
    /// adds `sitename_title` to `title`).
    #[must_use]
    pub fn defaultable_options(&self, section: &str) -> Vec<&'static str> {
        let mut out = defaultable(section).to_vec();
        if self.plugin == "feed" && section == "title" {
            out.push("sitename_title");
        }
        out
    }

    /// `defaultableSections($section)` is not empty.
    #[must_use]
    pub fn defaultable_section(&self, section: &str) -> bool {
        if self.plugin == "feed" && matches!(section, "style" | "row") {
            return false;
        }
        if section == "pager" && !self.uses_pager() {
            return false;
        }
        !defaultable(section).is_empty()
    }

    /// `getOption($option)`: from the default display when defaulted.
    #[must_use]
    pub fn option(&self, key: &str) -> Option<&'a Value> {
        let options = if self.is_defaulted(key) {
            self.default_options()
        } else {
            self.own_options()
        };
        options.and_then(|o| o.get(key))
    }

    fn option_array(&self, key: &str) -> PhpArray {
        match self.option(key) {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        }
    }

    /// The plugin (`type`, `options`) of `style`, `row`, `pager`, ... with
    /// the display plugin's default type.
    #[must_use]
    pub fn plugin_of(&self, kind: &str) -> (String, PhpArray) {
        let a = self.option_array(kind);
        let mut t = str_of(&a, "type");
        if t.is_empty() {
            t = match (kind, self.plugin.as_str()) {
                ("style", "feed") => "rss",
                ("row", "feed") => "rss_fields",
                ("style", _) => "default",
                ("row", _) => "fields",
                // defineOptions(): `some` when the plugin uses no pager.
                ("pager", _) if !self.uses_pager() => "some",
                ("pager", _) => "mini",
                ("access", _) => "none",
                ("cache", _) => "tag",
                ("exposed_form", _) => "basic",
                _ => "",
            }
            .to_owned();
        }
        (t, arr(&a, "options").cloned().unwrap_or_default())
    }

    /// `isEnabled()`.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.own_options()
            .and_then(|o| o.get("enabled"))
            .is_none_or(rupal_typed_data::php::to_bool)
    }

    /// `hasPath()` (page and feed displays; path plugins).
    #[must_use]
    pub fn has_path(&self) -> bool {
        matches!(self.plugin.as_str(), "page" | "feed")
    }

    /// `getOption('path')`.
    #[must_use]
    pub fn path(&self) -> String {
        text(self.own_options().and_then(|o| o.get("path")))
    }

    /// `usesFields()` of the style plugin with its row plugin.
    #[must_use]
    pub fn uses_fields(&self) -> bool {
        let (style, options) = self.plugin_of("style");
        let (row, _) = self.plugin_of("row");
        matches!(style.as_str(), "table" | "entity_reference" | "mapping")
            || matches!(
                row.as_str(),
                "fields" | "rss_fields" | "opml_fields" | "search_view"
            )
            || options
                .get("uses_fields")
                .is_some_and(rupal_typed_data::php::to_bool)
    }

    /// `usesAreas()`: every core display but rest's `rest_export`
    /// (`DisplayPluginBase::$usesAreas`; the feed display uses them too).
    #[must_use]
    pub fn uses_areas(&self) -> bool {
        self.plugin != "rest_export"
    }

    /// `useGroupBy()`.
    #[must_use]
    pub fn use_group_by(&self) -> bool {
        truthy(self.option("group_by"))
    }

    /// The handler items of a type (`getOption($plural)`).
    #[must_use]
    pub fn handlers(&self, kind: &str) -> PhpArray {
        handler_type(kind)
            .map(|(plural, ..)| self.option_array(plural))
            .unwrap_or_default()
    }

    /// `display_title`.
    #[must_use]
    pub fn title(&self) -> String {
        self.raw(&self.id)
            .map(|d| str_of(d, "display_title"))
            .unwrap_or_default()
    }
}

/// A category (bucket) of `optionsSummary()`.
#[derive(Debug, Clone, PartialEq)]
pub struct Category {
    /// The key (`title`, `format`, `page`, ...).
    pub key: String,
    /// The title (`''` for `access`).
    pub title: String,
    /// The column (`first`, `second`, `third`).
    pub column: String,
    /// The `#weight` of the bucket's build.
    pub weight: Option<i64>,
}

/// An option of `optionsSummary()`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OptionSummary {
    /// The key (`title`, `style`, `pager`, ...).
    pub key: String,
    /// The category.
    pub category: String,
    /// The title (`Title`).
    pub title: String,
    /// The value (link text).
    pub value: String,
    /// The setting (text of the settings links).
    pub setting: Option<String>,
    /// The description (link title).
    pub desc: Option<String>,
    /// The settings links: section → title.
    pub links: Vec<(String, String)>,
}

/// Permission titles (`PermissionHandler::getPermissions()`).
pub type PermissionTitle<'a> = &'a dyn Fn(&str) -> Option<String>;

/// The site facts that the summaries read.
#[allow(missing_debug_implementations)]
pub struct SummaryContext<'a> {
    /// The title of a permission.
    pub permission_title: PermissionTitle<'a>,
    /// The label of a view mode (`node`, `teaser`) → `Teaser`.
    pub view_mode_label: &'a dyn Fn(&str, &str) -> Option<String>,
    /// `languageManager()->isMultilingual()`.
    pub multilingual: bool,
    /// The label of a role (`user_role` config entities).
    pub role_label: &'a dyn Fn(&str) -> Option<String>,
}

/// PHP `strip_tags()` for plain option texts.
fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// `Unicode::truncate($s, $max, $wordsafe = FALSE, $add_ellipsis = TRUE)`.
fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out = out.trim_end().to_owned();
    out.push('…');
    out
}

fn t(s: &str) -> String {
    rupal_string_translation::translate(s, "").into_owned()
}

fn categories(display: &Display<'_>) -> Vec<Category> {
    let c = |key: &str, title: &str, column: &str, weight: Option<i64>| Category {
        key: key.into(),
        title: title.into(),
        column: column.into(),
        weight,
    };
    let mut out = vec![
        c("title", &t("Title"), "first", None),
        c("format", &t("Format"), "first", None),
        c("filters", &t("Filters"), "first", None),
        c("fields", &t("Fields"), "first", None),
        c("pager", &t("Pager"), "second", None),
        c("language", &t("Language"), "second", None),
        c("exposed", &t("Exposed form"), "third", Some(1)),
        c("access", "", "second", Some(-5)),
        c("other", &t("Other"), "third", Some(2)),
    ];
    match display.plugin.as_str() {
        "page" => out.push(c("page", &t("Page settings"), "second", Some(-10))),
        "feed" => out.push(c("page", &t("Feed settings"), "second", Some(-10))),
        "block" => out.push(c("block", &t("Block settings"), "second", Some(-10))),
        "attachment" => out.push(c(
            "attachment",
            &t("Attachment settings"),
            "second",
            Some(-10),
        )),
        _ => {}
    }
    out
}

fn style_titles(style: &str) -> String {
    t(match style {
        "table" => "Table",
        "default" => "Unformatted list",
        "html_list" => "HTML List",
        "grid" => "Grid",
        "grid_responsive" => "Responsive Grid",
        "rss" => "RSS Feed",
        "default_summary" => "List",
        "unformatted_summary" => "Unformatted",
        "entity_reference" => "Entity Reference list",
        other => other,
    })
}

fn row_title(row: &str) -> String {
    t(match row {
        "fields" => "Fields",
        "entity:node" => "Content view mode",
        "entity:user" => "User view mode",
        "entity:taxonomy_term" => "Taxonomy term view mode",
        "entity:comment" => "Comment view mode",
        "entity:media" => "Media view mode",
        "entity:block_content" => "Content block view mode",
        "entity:file" => "File view mode",
        "node_rss" => "Content",
        "comment_rss" => "Comment",
        "taxonomy_term_rss" => "Taxonomy term",
        "rss_fields" => "Fields",
        "entity_reference" => "Entity Reference inline fields",
        other => other,
    })
}

fn pager_title(pager: &str) -> String {
    t(match pager {
        "full" => "Full",
        "mini" => "Mini",
        "some" => "Display a specified number of items",
        "none" => "Display all items",
        other => other,
    })
}

fn plural(n: &str, singular: &str, plural: &str, extra: &[(&str, String)]) -> String {
    let mut s = if n == "1" { singular } else { plural }.replace("@count", n);
    for (k, v) in extra {
        s = s.replace(k, v);
    }
    s
}

fn pager_summary(pager: &str, options: &PhpArray) -> String {
    let n = text(options.get("items_per_page"));
    let n = if n.is_empty() { "10".to_owned() } else { n };
    let offset = text(options.get("offset"));
    let skip = !offset.is_empty() && offset != "0";
    let prefix = match pager {
        "full" => "Paged, ",
        "mini" => "Mini pager, ",
        "some" => "",
        _ => {
            return if skip {
                t("All items, skip @skip").replace("@skip", &offset)
            } else {
                t("All items")
            };
        }
    };
    if skip {
        plural(
            &n,
            &format!("{prefix}@count item, skip @skip"),
            &format!("{prefix}@count items, skip @skip"),
            &[("@skip", offset)],
        )
    } else {
        plural(
            &n,
            &format!("{prefix}@count item"),
            &format!("{prefix}@count items"),
            &[],
        )
    }
}

/// `optionsSummary($categories, $options)` of the display.
#[must_use]
pub fn options_summary(
    display: &Display<'_>,
    ctx: &SummaryContext<'_>,
) -> (Vec<Category>, Vec<OptionSummary>) {
    let mut out: Vec<OptionSummary> = Vec::new();
    let opt =
        |key: &str, category: &str, title: &str, value: String, desc: Option<&str>| OptionSummary {
            key: key.into(),
            category: category.into(),
            title: title.into(),
            value,
            desc: desc.map(t),
            ..OptionSummary::default()
        };
    let yes_no = |key: &str| {
        if truthy(display.option(key)) {
            t("Yes")
        } else {
            t("No")
        }
    };
    let d = display.display();
    if display.id != "default" {
        let new_id = str_of(&d, "new_id");
        out.push(opt(
            "display_id",
            "other",
            &t("Machine Name"),
            if new_id.is_empty() {
                display.id.clone()
            } else {
                new_id
            },
            Some("Change the machine name of this display."),
        ));
    }
    let comment = truncate(&text(display.option("display_comment")), 80);
    out.push(opt(
        "display_comment",
        "other",
        &t("Administrative comment"),
        if comment.is_empty() {
            t("None")
        } else {
            comment
        },
        Some("Comment or document this display."),
    ));
    let mut title = strip_tags(&text(display.option("title")));
    if title.is_empty() {
        title = t("None");
    }
    out.push(opt(
        "title",
        "title",
        &t("Title"),
        truncate(&title, 32),
        Some("Change the title that this display will use."),
    ));
    let (style, _) = display.plugin_of("style");
    let mut o = opt(
        "style",
        "format",
        &t("Format"),
        style_titles(&style),
        Some("Change the way content is formatted."),
    );
    o.setting = Some(t("Settings"));
    o.links
        .push(("style_options".into(), t("Change settings for this format")));
    out.push(o);
    let uses_row = !matches!(style.as_str(), "table" | "entity_reference");
    if uses_row {
        let (row, row_options) = display.plugin_of("row");
        let mut o = opt(
            "row",
            "format",
            &t("Show"),
            row_title(&row),
            Some("Change the way each row in the view is styled."),
        );
        let view_mode = str_of(&row_options, "view_mode");
        o.setting = Some(match row.as_str() {
            "fields" | "rss_fields" | "entity_reference" => t("Settings"),
            // EntityRow::summaryTitle(): getViewModeOptions().
            r if r.starts_with("entity:") => {
                let entity_type = r.trim_start_matches("entity:");
                if view_mode == "default" {
                    t("Default")
                } else {
                    (ctx.view_mode_label)(entity_type, &view_mode)
                        .unwrap_or_else(|| t("No view mode selected"))
                }
            }
            // node Rss::summaryTitle(): the node view modes and "Title only".
            "node_rss" => match view_mode.as_str() {
                "_views.rss.title" => t("Title only"),
                other => (ctx.view_mode_label)("node", other).unwrap_or_default(),
            },
            _ => view_mode,
        });
        o.links
            .push(("row_options".into(), t("Change settings for this style")));
        out.push(o);
    }
    // usesAJAX(): every display but feeds and entity reference... PHP's
    // Feed::usesAJAX() is TRUE; only `attachment` returns its own value.
    out.push(opt(
        "use_ajax",
        "other",
        &t("Use AJAX"),
        yes_no("use_ajax"),
        Some("Change whether or not this display will use AJAX."),
    ));
    if !matches!(
        display.plugin.as_str(),
        "feed" | "attachment" | "entity_reference"
    ) {
        out.push(opt(
            "hide_attachment_summary",
            "other",
            &t("Hide attachments in summary"),
            yes_no("hide_attachment_summary"),
            Some(
                "Change whether or not to display attachments when displaying a contextual filter summary.",
            ),
        ));
    }
    out.push(opt(
        "show_admin_links",
        "other",
        &t("Contextual links"),
        if display
            .option("show_admin_links")
            .is_none_or(rupal_typed_data::php::to_bool)
        {
            t("Shown")
        } else {
            t("Hidden")
        },
        Some("Change whether or not to display contextual links for this view."),
    ));
    let (pager, pager_options) = display.plugin_of("pager");
    let mut o = opt(
        "pager",
        "pager",
        &if display.uses_pager() {
            t("Use pager")
        } else {
            t("Items to display")
        },
        pager_title(&pager),
        Some("Change this display's pager setting."),
    );
    o.setting = Some(pager_summary(&pager, &pager_options));
    o.links.push((
        "pager_options".into(),
        t("Change settings for this pager type."),
    ));
    out.push(o);
    if display.plugin != "entity_reference" {
        out.push(opt(
            "use_more",
            "pager",
            &t("More link"),
            yes_no("use_more"),
            Some("Specify whether this display will provide a \"more\" link."),
        ));
    }
    out.push(opt(
        "group_by",
        "other",
        &t("Use aggregation"),
        yes_no("group_by"),
        Some("Allow grouping and aggregation (calculation) of fields."),
    ));
    out.push(opt(
        "query",
        "other",
        &t("Query settings"),
        t("Settings"),
        Some("Allow to set some advanced settings for the query plugin"),
    ));
    let _ = ctx.multilingual;
    let (access, access_options) = display.plugin_of("access");
    let mut o = opt(
        "access",
        "access",
        &t("Access"),
        t(match access.as_str() {
            "perm" => "Permission",
            "role" => "Role",
            "none" => "None",
            other => other,
        }),
        Some("Specify access control type for this display."),
    );
    o.setting = Some(match access.as_str() {
        "perm" => {
            let perm = str_of(&access_options, "perm");
            let perm = if perm.is_empty() {
                "access content".to_owned()
            } else {
                perm
            };
            (ctx.permission_title)(&perm).unwrap_or(perm)
        }
        "none" => t("Unrestricted"),
        // Role::summaryTitle().
        "role" => {
            let roles: Vec<String> = access_options
                .get("role")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(|(_, v)| text(Some(v))).collect())
                .unwrap_or_default();
            match roles.as_slice() {
                [] => t("No role(s) selected"),
                [one] => (ctx.role_label)(one).unwrap_or_default(),
                _ => t("Multiple roles"),
            }
        }
        _ => t("Unknown"),
    });
    let access_links = access != "none";
    let (cache, _) = display.plugin_of("cache");
    let mut c = opt(
        "cache",
        "other",
        &t("Caching"),
        t(match cache.as_str() {
            "tag" => "Tag based",
            "time" => "Time-based",
            "none" => "None",
            other => other,
        }),
        Some("Specify caching type for this display."),
    );
    c.setting = Some(match cache.as_str() {
        "tag" => t("Tag"),
        "none" => t("None"),
        // Time::summaryTitle().
        "time" => {
            let (_, o) = crate::sections::display_plugin(display, "cache");
            let lifespan = |kind: &str| {
                let key = format!("{kind}_lifespan");
                let v = match o.get(key.as_str()) {
                    Some(v) if text(Some(v)) == "custom" => o
                        .get(format!("{key}_custom").as_str())
                        .cloned()
                        .unwrap_or(Value::Null),
                    Some(v) => v.clone(),
                    None => Value::Null,
                };
                format_interval(rupal_typed_data::php::to_int(&v), 1)
            };
            format!("{}/{}", lifespan("results"), lifespan("output"))
        }
        _ => t("Unknown"),
    });
    if cache == "time" {
        c.links.push((
            "cache_options".into(),
            t("Change settings for this caching type."),
        ));
    }
    if access_links {
        o.links.push((
            "access_options".into(),
            t("Change settings for this access type."),
        ));
    }
    out.push(o);
    out.push(c);
    // usesLinkDisplay(): displays without a path, and feeds.
    if !display.has_path() || display.plugin == "feed" {
        let link_display = text(display.option("link_display"));
        let value = if link_display == "custom_url" {
            t("Custom URL")
        } else if !link_display.is_empty() {
            let displays = arr(display.view, "display").cloned().unwrap_or_default();
            // getLinkDisplay(): the option when that display exists.
            arr(&displays, &link_display)
                .map(|d| str_of(d, "display_title"))
                .unwrap_or_else(|| t("None"))
        } else {
            t("None")
        };
        out.push(opt(
            "link_display",
            "pager",
            &t("Link display"),
            value,
            Some("Specify which display or custom URL this display will link to."),
        ));
    }
    // usesExposedFormInBlock(): displays with a path, and blocks.
    if display.has_path() || display.plugin == "block" {
        out.push(opt(
            "exposed_block",
            "exposed",
            &t("Exposed form in block"),
            yes_no("exposed_block"),
            Some("Allow the exposed form to appear in a block instead of the view."),
        ));
    }
    let (exposed, _) = display.plugin_of("exposed_form");
    let mut o = opt(
        "exposed_form",
        "exposed",
        &t("Exposed Form"),
        t(match exposed.as_str() {
            "basic" => "Basic",
            "input_required" => "Input required",
            other => other,
        }),
        Some("Select the kind of exposed filter to use."),
    );
    o.setting = Some(t("Settings"));
    o.links.push((
        "exposed_form_options".into(),
        t("Exposed form settings for this exposed form style."),
    ));
    out.push(o);
    let css = text(display.option("css_class")).trim().to_owned();
    out.push(opt(
        "css_class",
        "other",
        &t("CSS class"),
        if css.is_empty() { t("None") } else { css },
        Some("Change the CSS class name(s) that will be added to this display."),
    ));
    if display.has_path() {
        let path = strip_tags(&display.path());
        let path = if path.is_empty() {
            t("No path is set")
        } else {
            format!("/{path}")
        };
        out.push(opt("path", "page", &t("Path"), truncate(&path, 24), None));
    }
    if display.plugin == "page" {
        let menu = display.option_array("menu");
        let mtype = str_of(&menu, "type");
        let mtitle = str_of(&menu, "title");
        let menu_str = match mtype.as_str() {
            "normal" => t("Normal: @title").replace("@title", &mtitle),
            "tab" | "default tab" => t("Tab: @title").replace("@title", &mtitle),
            _ => t("No menu"),
        };
        let mut o = opt("menu", "page", &t("Menu"), truncate(&menu_str, 24), None);
        if mtype == "default tab" {
            o.setting = Some(t("Parent menu link"));
            o.links.push((
                "tab_options".into(),
                t("Change settings for the parent menu"),
            ));
        }
        out.push(o);
        let admin = if display.path().starts_with("admin/") {
            t("Yes (admin path)")
        } else if truthy(display.option("use_admin_theme")) {
            t("Yes")
        } else {
            t("No")
        };
        out.push(opt(
            "use_admin_theme",
            "page",
            &t("Administration theme"),
            admin,
            Some("Use the administration theme when rendering this display."),
        ));
    }
    if display.plugin == "feed" {
        if truthy(display.option("sitename_title"))
            && let Some(o) = out.iter_mut().find(|o| o.key == "title")
        {
            o.value = t("Using the site name");
        }
        let displays = display.option_array("displays");
        let attached: Vec<String> = displays
            .iter()
            .filter(|(_, v)| rupal_typed_data::php::to_bool(v))
            .map(|(_, v)| rupal_form::php::to_str(v))
            .collect();
        let all = arr(display.view, "display").cloned().unwrap_or_default();
        let attach_to = match attached.as_slice() {
            [] => t("None"),
            [one] => arr(&all, one)
                .map(|d| str_of(d, "display_title"))
                .unwrap_or_else(|| t("None")),
            _ => t("Multiple displays"),
        };
        out.push(opt("displays", "page", &t("Attach to"), attach_to, None));
    }
    if display.plugin == "attachment" {
        // Attachment::optionsSummary() (after the parent's options).
        let displays = display.option_array("displays");
        let attached: Vec<String> = displays
            .iter()
            .filter(|(_, v)| rupal_typed_data::php::to_bool(v))
            .map(|(_, v)| rupal_form::php::to_str(v))
            .collect();
        let all = arr(display.view, "display").cloned().unwrap_or_default();
        let attach_to = match attached.as_slice() {
            [] => None,
            [one] => arr(&all, one).map(|d| str_of(d, "display_title")),
            _ => Some(t("Multiple displays")),
        }
        .unwrap_or_else(|| t("Not defined"));
        out.push(opt(
            "displays",
            "attachment",
            &t("Attach to"),
            attach_to,
            None,
        ));
        let position = match display
            .option("attachment_position")
            .map(|v| text(Some(v)))
            .as_deref()
        {
            Some("after") => t("After"),
            Some("both") => t("Both"),
            _ => t("Before"),
        };
        out.push(opt(
            "attachment_position",
            "attachment",
            &t("Attachment position"),
            position,
            None,
        ));
        for (key, category, title, default) in [
            (
                "inherit_arguments",
                "attachment",
                "Inherit contextual filters",
                true,
            ),
            (
                "inherit_exposed_filters",
                "attachment",
                "Inherit exposed filters",
                false,
            ),
            ("inherit_pager", "pager", "Inherit pager", false),
            ("render_pager", "pager", "Render pager", false),
        ] {
            let on = display.option(key).map_or(default, |v| truthy(Some(v)));
            let value = if on { t("Yes") } else { t("No") };
            out.push(opt(key, category, &t(title), value, None));
        }
    }
    if display.plugin == "block" {
        // Block::optionsSummary() (after the parent's options).
        let description = strip_tags(&text(display.option("block_description")));
        let description = if description.is_empty() {
            t("None")
        } else {
            description
        };
        out.push(opt(
            "block_description",
            "block",
            &t("Block name"),
            truncate(&description, 24),
            None,
        ));
        let category = display
            .option("block_category")
            .map_or_else(|| t("Lists (Views)"), |v| text(Some(v)));
        out.push(opt(
            "block_category",
            "block",
            &t("Block category"),
            truncate(&category, 24),
            None,
        ));
        // `allow` defaults to items_per_page.
        let allow = match display.option("allow") {
            Some(Value::Array(a)) => a.iter().any(|(_, v)| truthy(Some(v))),
            Some(_) => false,
            None => true,
        };
        out.push(opt(
            "allow",
            "block",
            &t("Allow settings"),
            if allow {
                t("Items per page")
            } else {
                t("None")
            },
            None,
        ));
        out.push(opt(
            "block_hide_empty",
            "other",
            &t("Hide block if the view output is empty"),
            yes_no("block_hide_empty"),
            None,
        ));
    }
    (categories(display), out)
}

/// What `getFormBucket()` shows of a handler.
#[derive(Debug, Clone, PartialEq)]
pub struct HandlerSummary {
    /// `broken()`.
    pub broken: bool,
    /// `adminLabel(TRUE)`.
    pub label: String,
    /// `adminSummary()`.
    pub summary: String,
}

fn language_label(v: &str) -> String {
    t(match v {
        "***LANGUAGE_language_content***" => "Content language selected for page",
        "***LANGUAGE_language_interface***" => "Interface text language selected for page",
        "***LANGUAGE_site_default***" => "Site's default language (English)",
        "und" => "Not specified",
        "zxx" => "Not applicable",
        "en" => "English",
        other => other,
    })
}

/// `adminLabel(TRUE)` and `adminSummary()` of a handler item.
#[must_use]
pub fn handler_summary(
    display: &Display<'_>,
    handler_type: &str,
    item: &PhpArray,
) -> HandlerSummary {
    handler_labels(display, handler_type, item, handler_type == "field")
}

/// `adminLabel($short)` and `adminSummary()` of a handler item (`short`
/// for the `title short` of a field).
#[must_use]
pub fn handler_labels(
    display: &Display<'_>,
    handler_type: &str,
    item: &PhpArray,
    short_label: bool,
) -> HandlerSummary {
    let labels = Labels::get();
    let table = str_of(item, "table");
    let field = str_of(item, "field");
    let lookup_type = match handler_type {
        "header" | "footer" | "empty" => "area",
        other => other,
    };
    let Some(f) = labels.field(&table, &field) else {
        return HandlerSummary {
            broken: true,
            label: t("Broken/missing handler"),
            summary: String::new(),
        };
    };
    let group = f
        .handler(lookup_type, "group")
        .unwrap_or_else(|| labels.group(&table));
    let title = f.handler(lookup_type, "title").unwrap_or_default();
    let short = if short_label {
        f.handler(lookup_type, "title short")
    } else {
        None
    };
    let admin_label = str_of(item, "admin_label");
    let mut label = if admin_label.is_empty() {
        format!("{group}: {}", short.unwrap_or(title))
    } else {
        admin_label
    };
    let group_type = str_of(item, "group_type");
    if handler_type == "field" && display.use_group_by() {
        match group_type.as_str() {
            "" | "group" => {}
            "count_distinct" => label = format!("COUNT(DISTINCT {label})"),
            other => label = format!("{}({label})", other.to_uppercase()),
        }
    }
    let plugin = str_of(item, "plugin_id");
    let summary = match handler_type {
        "field" => {
            // FieldPluginBase::label(): the label option; its default is the
            // field's title under a style with defaultFieldLabels (table).
            match item.get("label") {
                Some(v) => text(Some(v)),
                None if display.plugin_of("style").0 == "table" => {
                    f.handler("field", "title").unwrap_or_default()
                }
                None => String::new(),
            }
        }
        "header" | "footer" | "empty" => label.clone(),
        "sort" => {
            if truthy(item.get("exposed")) {
                t("Exposed")
            } else if str_of(item, "order").eq_ignore_ascii_case("desc") {
                t("desc")
            } else {
                t("asc")
            }
        }
        "filter" => filter_summary(&f, &plugin, item),
        // ArgumentPluginBase::adminSummary(): the default argument plugin.
        "argument" if str_of(item, "default_action") == "default" => {
            let id = str_of(item, "default_argument_type");
            crate::handler_options::plugin_title("argument_default", &id)
                .map(|title| {
                    rupal_form::php::to_str(&rupal_form::php::t(
                        "Default: @plugin_title",
                        &[("@plugin_title", Value::str(&title))],
                    ))
                })
                .unwrap_or_default()
        }
        _ => String::new(),
    };
    HandlerSummary {
        broken: false,
        label,
        summary,
    }
}

fn filter_summary(f: &FieldLabels, plugin: &str, item: &PhpArray) -> String {
    if truthy(item.get("is_grouped")) {
        return t("grouped");
    }
    if truthy(item.get("exposed")) {
        return t("exposed");
    }
    // A handler added without options has no stored operator: the plugin
    // default (`=` of StringFilter, NumericFilter, BooleanOperator; the
    // `in` of InOperator is handled below).
    let operator = match item.get("operator") {
        Some(v) => rupal_form::php::to_str(v),
        None => "=".to_owned(),
    };
    match plugin {
        "node_status" | "node_access" => String::new(),
        "boolean" => {
            let (yes, no) = match f.handler("filter", "type").as_deref() {
                Some("yes-no") => ("Yes", "No"),
                Some("on-off") => ("On", "Off"),
                Some("enabled-disabled") => ("Enabled", "Disabled"),
                _ => ("True", "False"),
            };
            let value = item.get("value");
            let on = value.is_some_and(|v| {
                rupal_typed_data::php::to_bool(v) && rupal_form::php::to_str(v) != "0"
            });
            let op = if operator.is_empty() { "=" } else { &operator };
            format!("{op} {}", t(if on { yes } else { no }))
        }
        "numeric" | "date" => {
            let value = match item.get("value") {
                Some(Value::Array(v)) => v.clone(),
                _ => PhpArray::new(),
            };
            let short = match operator.as_str() {
                "<" | "<=" | "=" | "!=" | ">=" | ">" => operator.clone(),
                "between" => t("between"),
                "not between" => t("not between"),
                "regular_expression" => t("regex"),
                "not_regular_expression" => t("not regex"),
                "empty" => t("empty"),
                "not empty" => t("not empty"),
                other => other.to_owned(),
            };
            match operator.as_str() {
                "between" | "not between" => format!(
                    "{short} {}",
                    t("@min and @max")
                        .replace("@min", &text(value.get("min")))
                        .replace("@max", &text(value.get("max")))
                ),
                "empty" | "not empty" => short,
                _ => format!("{short} {}", text(value.get("value"))),
            }
        }
        "language" | "in_operator" | "bundle" | "list_field" => {
            let values: Vec<String> = match item.get("value") {
                Some(Value::Array(v)) => {
                    v.iter().map(|(_, x)| rupal_form::php::to_str(x)).collect()
                }
                _ => return String::new(),
            };
            let op = if operator.is_empty() || !item.contains_key("operator") {
                "in"
            } else {
                &operator
            };
            let (short, single) = match op {
                "in" => (t("is one of"), Some("=")),
                "not in" => (t("is not one of"), Some("<>")),
                "empty" => (t("empty"), None),
                "not empty" => (t("not empty"), None),
                other => (other.to_owned(), None),
            };
            match values.as_slice() {
                [] => format!("{short} {}", t("Unknown")),
                [one] => {
                    let label = if plugin == "language" {
                        language_label(one)
                    } else {
                        one.clone()
                    };
                    format!("{} {label}", single.map_or(short.clone(), str::to_owned))
                }
                many => format!("{short} {}", many.join(", ")),
            }
        }
        _ => {
            // StringFilter / FilterPluginBase: the short operator and the value.
            let short = match operator.as_str() {
                "=" => "=".to_owned(),
                "!=" => "!=".to_owned(),
                "contains" => t("contains"),
                "word" => t("has word"),
                "allwords" => t("has all"),
                "starts" => t("begins"),
                "not_starts" => t("not_begins"),
                "ends" => t("ends"),
                "not_ends" => t("not_ends"),
                "not" => t("!has"),
                "shorterthan" => t("shorter than"),
                "longerthan" => t("longer than"),
                "regular_expression" => t("regex"),
                "not_regular_expression" => t("not regex"),
                "empty" => t("empty"),
                "not empty" => t("not empty"),
                other => other.to_owned(),
            };
            if matches!(operator.as_str(), "empty" | "not empty") {
                short
            } else {
                format!("{short} {}", text(item.get("value")))
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn labels_load() {
        let l = Labels::get();
        assert_eq!(l.group("node_field_data"), "Content");
        assert_eq!(
            l.field("node_field_data", "title")
                .unwrap()
                .handler("field", "title")
                .as_deref(),
            Some("Title")
        );
    }

    #[test]
    fn truncate_like_unicode_truncate() {
        assert_eq!(
            truncate("/admin/content/files/usage/%", 24),
            "/admin/content/files/us…"
        );
        assert_eq!(truncate("short", 24), "short");
    }
}
