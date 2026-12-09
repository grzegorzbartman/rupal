//! `hook_help()` of the core modules without a Rupal crate: breakpoint, dynamic_page_cache, field, mysql, options,
//! page_cache, path, pgsql, sqlite and text. Their behavior lives in
//! framework crates (rupal-field, rupal-page-cache, rupal-database, ...), so
//! their help is registered here under their names with
//! `#[hook(Help, module = "...")]`, like `datetime` (revision 2).
//!
//! The texts call `t()` with PHP's source strings; on Rupal's themes the
//! wording table of `rupal_string_translation::wording` leaves out the
//! drupal.org documentation sentences and names Rupal where the text names
//! the running software.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, help_url_if, t, url_value};
use rupal_php_compat::Value;

/// The modules that provide a field type (with a UI), widget or formatter
/// plugin in Drupal 12.0.0-rc1 (`core/modules/*/src/Plugin/Field`), sorted
/// like PHP's `sort($providers)`. Plugins of `core/lib` have the provider
/// `core`, which is not a module, and `FieldHooks::help()` skips them.
pub const FIELD_PLUGIN_PROVIDERS: &[&str] = &[
    "comment",
    "content_moderation",
    "datetime",
    "datetime_range",
    "file",
    "image",
    "layout_builder",
    "link",
    "media",
    "media_library",
    "options",
    "path",
    "responsive_image",
    "taxonomy",
    "text",
    "user",
];

fn page_route<'a>(args: &HelpArgs<'_>, module: &'a str) -> Option<&'a str> {
    (args.route_name.strip_prefix("help.page.") == Some(module)).then_some(module)
}

/// `BreakpointHooks::help()`.
#[rupal_hook::hook(Help, module = "breakpoint")]
pub fn breakpoint_help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(page_route(args, "breakpoint").map(|_| breakpoint()))
}

/// `DynamicPageCacheHooks::help()`.
#[rupal_hook::hook(Help, module = "dynamic_page_cache")]
pub fn dynamic_page_cache_help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(page_route(args, "dynamic_page_cache").map(|_| dynamic_page_cache()))
}

/// `FieldHooks::help()`.
#[rupal_hook::hook(Help, module = "field")]
pub fn field_help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(page_route(args, "field").map(|_| {
        let items = field_providers(&*args);
        field(&*args, &items)
    }))
}

/// `MysqlHooks::help()`.
#[rupal_hook::hook(Help, module = "mysql")]
pub fn mysql_help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(page_route(args, "mysql").map(|_| database(Driver::Mysql)))
}

/// `OptionsHooks::help()`.
#[rupal_hook::hook(Help, module = "options")]
pub fn options_help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(page_route(args, "options").map(|_| options(&*args)))
}

/// `PageCacheHooks::help()`.
#[rupal_hook::hook(Help, module = "page_cache")]
pub fn page_cache_help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(page_route(args, "page_cache").map(|_| page_cache(&*args)))
}

/// `PgsqlHooks::help()`.
#[rupal_hook::hook(Help, module = "pgsql")]
pub fn pgsql_help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(page_route(args, "pgsql").map(|_| database(Driver::Pgsql)))
}

/// `SqliteHooks::help()`.
#[rupal_hook::hook(Help, module = "sqlite")]
pub fn sqlite_help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(page_route(args, "sqlite").map(|_| database(Driver::Sqlite)))
}

/// `TextHooks::help()`.
#[rupal_hook::hook(Help, module = "text")]
pub fn text_help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(page_route(args, "text").map(|_| text(&*args)))
}

/// The text of `help.page.breakpoint`.
#[must_use]
pub fn breakpoint() -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Breakpoint module keeps track of the height, width, and resolution breakpoints where a responsive design needs to change in order to respond to different devices being used to view the site. This module does not have a user interface. For more information, see the <a href=\":docs\">online documentation for the Breakpoint module</a>.", &[(":docs", Value::str("https://www.drupal.org/documentation/modules/breakpoint"))])));
    o.push_str(&el("h4", &t("Terminology", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Breakpoint", &[])));
    o.push_str(&el("dd", &t("A breakpoint separates the height or width of viewports (screens, printers, and other media output types) into steps. For instance, a width breakpoint of 40em creates two steps: one for widths up to 40em and one for widths above 40em. Breakpoints can be used to define when layouts should shift from one form to another, when images should be resized, and other changes that need to respond to changes in viewport height or width.", &[])));
    o.push_str(&el("dt", &t("Media query", &[])));
    o.push_str(&el("dd", &t("<a href=\":w3\">Media  queries</a> are a formal way to encode breakpoints. For instance, a width breakpoint at 40em would be written as the media query \"(min-width: 40em)\". Breakpoints are really just media queries with some additional meta-data, such as a name and multiplier information.", &[(":w3", Value::str("https://www.w3.org/TR/css3-mediaqueries/"))])));
    o.push_str(&el("dt", &t("Resolution multiplier", &[])));
    o.push_str(&el("dd", &t("Resolution multipliers are a measure of the viewport's device resolution, defined to be the ratio between the physical pixel size of the active device and the <a href=\"http://en.wikipedia.org/wiki/Device_independent_pixel\">device-independent pixel</a> size. The Breakpoint module defines multipliers of 1, 1.5, and 2; when defining breakpoints, modules and themes can define which multipliers apply to each breakpoint.", &[])));
    o.push_str(&el("dt", &t("Breakpoint group", &[])));
    o.push_str(&el("dd", &t("Breakpoints can be organized into groups. Modules and themes should use groups to separate out breakpoints that are meant to be used for different purposes, such as breakpoints for layouts or breakpoints for image sizing.", &[])));
    o.push_str("</dl>");
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el(
        "dt",
        &t("Defining breakpoints and breakpoint groups", &[]),
    ));
    o.push_str(&el("dd", &t("Modules and themes can use the API provided by the Breakpoint module to define breakpoints and breakpoint groups, and to assign resolution multipliers to breakpoints.", &[])));
    o.push_str("</dl>");
    o
}

/// The text of `help.page.dynamic_page_cache`.
#[must_use]
pub fn dynamic_page_cache() -> String {
    let mut o = el("h2", &t("About", &[]));
    o.push_str(&el("p", &t("The Internal Dynamic Page Cache module caches pages for all users in the database, handling dynamic content correctly. For more information, see the <a href=\":dynamic_page_cache-documentation\">online documentation for the Internal Dynamic Page Cache module</a>.", &[(":dynamic_page_cache-documentation", Value::str("https://www.drupal.org/documentation/modules/dynamic_page_cache"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Speeding up your site", &[])));
    o.push_str(&el("dd", &t("Pages which are suitable for caching are cached the first time they are requested, then the cached version is served for all later requests. Dynamic content is handled automatically so that both cache correctness and hit ratio is maintained.", &[])));
    o.push_str(&el("dd", &t("The module requires no configuration. Every part of the page contains metadata that allows Internal Dynamic Page Cache to figure this out on its own.", &[])));
    o.push_str("</dl>");
    o
}

/// The text of `help.page.page_cache`.
#[must_use]
pub fn page_cache(env: &dyn HelpEnv) -> String {
    let mut o = el("h2", &t("About", &[]));
    o.push_str(&el("p", &t("The Internal Page Cache module caches pages for anonymous users in the database. For more information, see the <a href=\":pagecache-documentation\">online documentation for the Internal Page Cache module</a>.", &[(":pagecache-documentation", Value::str("https://www.drupal.org/documentation/modules/internal_page_cache"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Speeding up your site", &[])));
    o.push_str(&el("dd", &t("Pages requested by anonymous users are stored the first time they are requested and then are reused. Depending on your site configuration and the amount of your web traffic tied to anonymous visitors, the caching system may significantly increase the speed of your site.", &[])));
    o.push_str(&el("dd", &t("Pages are usually identical for all anonymous users, while they can be personalized for each authenticated user. This is why entire pages can be cached for anonymous users, whereas they will have to be rebuilt for every authenticated user.", &[])));
    // PHP closes this `<dd>` with `</p>`.
    o.push_str("<dd>");
    o.push_str(&t("To speed up your site for authenticated users, see the <a href=\":dynamic_page_cache-help\">Dynamic Page Cache module</a>.", &[(":dynamic_page_cache-help", help_url_if(env, "dynamic_page_cache"))]));
    o.push_str("</p>");
    o.push_str(&el("dt", &t("Configuring the internal page cache", &[])));
    o.push_str(&el("dd", &t("On the <a href=\":cache-settings\">Performance page</a>, you can configure how long browsers and proxies may cache pages based on the Cache-Control header; this setting is ignored by the Internal Page Cache module, which caches pages permanently until invalidation, unless they carry an Expires header. There is no other configuration.", &[(":cache-settings", url_value(env, "/admin/config/development/performance"))])));
    o.push_str("</dl>");
    o
}

/// The text of `help.page.path`.
#[must_use]
pub fn path(env: &dyn HelpEnv) -> String {
    let aliases = url_value(env, "/admin/config/search/path");
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Path module allows you to specify an alias, or custom URL, for any existing internal system path. Aliases should not be confused with URL redirects, which allow you to forward a changed or inactive URL to a new URL. In addition to making URLs more readable, aliases also help search engines index content more effectively. Multiple aliases may be used for a single internal system path. To automate the aliasing of paths, you can install the contributed module <a href=\":pathauto\">Pathauto</a>. For more information, see the <a href=\":path\">online documentation for the Path module</a>.", &[(":path", Value::str("https://www.drupal.org/documentation/modules/path")), (":pathauto", Value::str("https://www.drupal.org/project/pathauto"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Creating aliases", &[])));
    o.push_str(&el("dd", &t("If you create or edit a taxonomy term you can add an alias (for example <em>music/jazz</em>) in the field \"URL alias\". When creating or editing content you can add an alias (for example <em>about-us/team</em>) under the section \"URL path settings\" in the field \"URL alias\". Aliases for any other path can be added through the page <a href=\":aliases\">URL aliases</a>. To add aliases a user needs the permission <a href=\":permissions\">Create and edit URL aliases</a>.", &[(":aliases", aliases.clone()), (":permissions", url_value(env, "/admin/people/permissions/module/path"))])));
    o.push_str(&el("dt", &t("Managing aliases", &[])));
    o.push_str(&el("dd", &t("The Path module provides a way to search and view a <a href=\":aliases\">list of all aliases</a> that are in use on your website. Aliases can be added, edited and deleted through this list.", &[(":aliases", aliases)])));
    o.push_str("</dl>");
    o
}

/// The text of `help.page.text`.
#[must_use]
pub fn text(env: &dyn HelpEnv) -> String {
    let field_ui = help_url_if(env, "field_ui");
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Text module allows you to create short and long text fields with optional summaries. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for general information on fields and how to create and manage them. For more information, see the <a href=\":text_documentation\">online documentation for the Text module</a>.", &[(":field", url_value(env, "/admin/help/field")), (":field_ui", field_ui.clone()), (":text_documentation", Value::str("https://www.drupal.org/documentation/modules/text"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Managing and displaying text fields", &[])));
    o.push_str(&el("dd", &t("The <em>settings</em> and <em>display</em> of the text field can be configured separately. See the <a href=\":field_ui\">Field UI help</a> for more information on how to manage fields and their display.", &[(":field_ui", field_ui)])));
    o.push_str(&el("dt", &t("Creating short text fields", &[])));
    o.push_str(&el("dd", &t("If you choose <em>Text (plain)</em> or <em>Text (formatted)</em> as the field type on the <em>Manage fields</em> page, then a field with a single row is displayed. You can change the maximum text length in the <em>Field settings</em> when you set up the field.", &[])));
    o.push_str(&el("dt", &t("Creating long text fields", &[])));
    o.push_str(&el("dd", &t("If you choose <em>Text (plain, long)</em>, <em>Text (formatted, long)</em> on the <em>Manage fields</em> page, then users can insert text of unlimited length. On the <em>Manage form display</em> page, you can set the number of rows that are displayed to users.", &[])));
    o.push_str(&el("dt", &t("Trimming the text length", &[])));
    o.push_str(&el("dd", &t("On the <em>Manage display</em> page you can choose to display a trimmed version of the text, and if so, where to cut off the text.", &[])));
    o.push_str(&el("dt", &t("Using text formats and editors", &[])));
    o.push_str(&el("dd", &t("If you choose <em>Text (plain)</em> or <em>Text (plain, long)</em> you restrict the input to <em>Plain text</em> only. If you choose <em>Text (formatted)</em>, or <em>Text (formatted, long)</em> you allow users to write formatted text. Which options are available to individual users depends on the settings on the <a href=\":formats\">Text formats and editors page</a>.", &[(":formats", url_value(env, "/admin/config/content/formats"))])));
    o.push_str("</dl>");
    o
}

/// The text of `help.page.options`.
#[must_use]
pub fn options(env: &dyn HelpEnv) -> String {
    let field_ui = help_url_if(env, "field_ui");
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Options module allows you to create fields where data values are selected from a fixed list of options. Usually these items are entered through a select list, checkboxes, or radio buttons. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for general information on fields and how to create and manage them. For more information, see the <a href=\":options_do\">online documentation for the Options module</a>.", &[(":field", url_value(env, "/admin/help/field")), (":field_ui", field_ui.clone()), (":options_do", Value::str("https://www.drupal.org/documentation/modules/options"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Managing and displaying list fields", &[])));
    o.push_str(&el("dd", &t("The <em>settings</em> and the <em>display</em> of the list fields can be configured separately. See the <a href=\":field_ui\">Field UI help</a> for more information on how to manage fields and their display.", &[(":field_ui", field_ui)])));
    o.push_str(&el("dt", &t("Defining option keys and labels", &[])));
    o.push_str(&el("dd", &t("When you define the list options you can define a key and a label for each option in the list. The label will be shown to the users while the key gets stored in the database.", &[])));
    o.push_str(&el("dt", &t("Choosing list field type", &[])));
    o.push_str(&el("dd", &t("There are three types of list fields, which store different types of data: <em>float</em>, <em>integer</em> or, <em>text</em>. The <em>float</em> type allows storing approximate decimal values. The <em>integer</em> type allows storing whole numbers, such as years (for example, 2012) or values (for example, 1, 2, 5, 305). The <em>text</em> list field type allows storing text values. No matter which type of list field you choose, you can define whatever labels you wish for data entry.", &[])));
    o.push_str("</dl>");
    o
}

/// A database driver module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Driver {
    /// `mysql`.
    Mysql,
    /// `pgsql`.
    Pgsql,
    /// `sqlite`.
    Sqlite,
}

/// The text of `help.page.mysql`, `help.page.pgsql` or `help.page.sqlite`.
#[must_use]
pub fn database(driver: Driver) -> String {
    let p = match driver {
        Driver::Mysql => t(
            "The MySQL module provides the connection between Drupal and a MySQL, MariaDB or equivalent database. For more information, see the <a href=\":mysql\">online documentation for the MySQL module</a>.",
            &[(
                ":mysql",
                Value::str(
                    "https://www.drupal.org/docs/core-modules-and-themes/core-modules/mysql-module",
                ),
            )],
        ),
        Driver::Pgsql => t(
            "The PostgreSQL module provides the connection between Drupal and a PostgreSQL database. For more information, see the <a href=\":pgsql\">online documentation for the PostgreSQL module</a>.",
            &[(
                ":pgsql",
                Value::str(
                    "https://www.drupal.org/docs/core-modules-and-themes/core-modules/postgresql-module",
                ),
            )],
        ),
        Driver::Sqlite => t(
            "The SQLite module provides the connection between Drupal and a SQLite database. For more information, see the <a href=\":sqlite\">online documentation for the SQLite module</a>.",
            &[(
                ":sqlite",
                Value::str(
                    "https://www.drupal.org/docs/core-modules-and-themes/core-modules/sqlite-module",
                ),
            )],
        ),
    };
    let mut o = el("h2", &t("About", &[]));
    o.push_str(&el("p", &p));
    o
}

/// One item of the "Provided by modules" list of `help.page.field`: the
/// module's name and, when it implements `hook_help()`, its help page URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldProvider {
    /// `ModuleExtensionList::getName()`.
    pub name: String,
    /// `Url::fromRoute('help.page', ['name' => $provider])`, when
    /// `hasImplementations('help', $provider)`.
    pub help: Option<String>,
}

/// The enabled modules of [`FIELD_PLUGIN_PROVIDERS`] with their names and
/// help links (`NavigationHooks` removes layout_builder's `hook_help()`).
#[must_use]
pub fn field_providers(env: &dyn HelpEnv) -> Vec<FieldProvider> {
    FIELD_PLUGIN_PROVIDERS
        .iter()
        .filter(|m| env.module_exists(m))
        .map(|m| {
            let ext = rupal_extension::find(m);
            let implements = ext.is_some_and(|e| e.help.is_some())
                && !(*m == "layout_builder" && env.module_exists("navigation"));
            FieldProvider {
                name: ext.and_then(|e| e.info_str("name")).unwrap_or(m).to_owned(),
                help: implements.then(|| env.url(&format!("/admin/help/{m}"))),
            }
        })
        .collect()
}

/// The text of `help.page.field`; `providers` is the list of
/// [`field_providers`] (the `item_list` of the admin theme's template).
#[must_use]
pub fn field(env: &dyn HelpEnv, providers: &[FieldProvider]) -> String {
    let field_ui_url = help_url_if(env, "field_ui");
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Field module allows custom data fields to be defined for <em>entity</em> types (see below). The Field module takes care of storing, loading, editing, and rendering field data. Most users will not interact with the Field module directly, but will instead use the <a href=\":field-ui-help\">Field UI module</a> user interface. Module developers can use the Field API to make new entity types \"fieldable\" and thus allow fields to be attached to them. For more information, see the <a href=\":field\">online documentation for the Field module</a>.", &[(":field-ui-help", field_ui_url.clone()), (":field", Value::str("https://www.drupal.org/documentation/modules/field"))])));
    o.push_str(&el("h2", &t("Terminology", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Entities and entity types", &[])));
    o.push_str(&el("dd", &t("The website's content and configuration is managed using <em>entities</em>, which are grouped into <em>entity types</em>. <em>Content entity types</em> are the entity types for site content (such as the main site content, comments, content blocks, taxonomy terms, and user accounts). <em>Configuration entity types</em> are used to store configuration information for your site, such as individual views in the Views module, and settings for your main site content types.", &[])));
    o.push_str(&el("dt", &t("Entity sub-types", &[])));
    o.push_str(&el("dd", &t("Some content entity types are further grouped into sub-types (for example, you could have article and page content types within the main site content entity type, and tag and category vocabularies within the taxonomy term entity type); other entity types, such as user accounts, do not have sub-types. Programmers use the term <em>bundle</em> for entity sub-types.", &[])));
    o.push_str(&el("dt", &t("Fields and field types", &[])));
    o.push_str(&el("dd", &t("Content entity types and sub-types store most of their text, file, and other information in <em>fields</em>. Fields are grouped by <em>field type</em>; field types define what type of data can be stored in that field, such as text, images, or taxonomy term references.", &[])));
    // PHP closes these two `<dt>` with `</dd>`.
    o.push_str(&format!("<dt>{}</dd>", t("Formatters and view modes", &[])));
    o.push_str(&el("dd", &t("Content entity types and sub-types can have one or more <em>view modes</em>, used for displaying the entity items. For instance, a content item could be viewed in full content mode on its own page, teaser mode in a list, or RSS mode in a feed. In each view mode, each field can be hidden or displayed, and if it is displayed, you can choose and configure the <em>formatter</em> that is used to display the field. For instance, a long text field can be displayed trimmed or full-length, and taxonomy term reference fields can be displayed in plain text or linked to the taxonomy term page.", &[])));
    o.push_str(&format!("<dt>{}</dd>", t("Widgets and form modes", &[])));
    o.push_str(&el("dd", &t("Content entity types and sub-types can have one or more <em>form modes</em>, used for editing. For instance, a content item could be edited in a compact format with only some fields editable, or a full format that allows all fields to be edited. In each form mode, each field can be hidden or displayed, and if it is displayed, you can choose and configure the <em>widget</em> that is used to edit the field. For instance, a taxonomy term reference field can be edited using a select list, radio buttons, or an autocomplete widget.", &[])));
    o.push_str("</dl>");
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el(
        "dt",
        &t("Enabling field types, widgets, and formatters", &[]),
    ));
    o.push_str(&el("dd", &t("The Field module provides the infrastructure for fields; the field types, formatters, and widgets are provided by Drupal core or additional modules. Some of the modules are required; the optional modules can be installed from the <a href=\":modules\">Extend administration page</a>. Additional fields, formatters, and widgets may be provided by contributed modules, which you can find in the <a href=\":contrib\">contributed module section of Drupal.org</a>.", &[(":modules", url_value(env, "/admin/modules")), (":contrib", Value::str("https://www.drupal.org/project/project_module"))])));
    o.push_str(&el(
        "h2",
        &t("Field, widget, and formatter information", &[]),
    ));
    if !providers.is_empty() {
        o.push_str(&el("dt", &t("Provided by modules", &[])));
        o.push_str("<dd>");
        o.push_str(&t(
            "Here is a list of the currently installed field, formatter, and widget modules:",
            &[],
        ));
        // `renderInIsolation()` of an `item_list` (the admin theme's
        // `item-list.html.twig`).
        o.push_str("<div class=\"item-list\"><ul>");
        for p in providers {
            let name = rupal_component::html::escape(&p.name);
            match &p.help {
                Some(url) => o.push_str(&format!(
                    "<li><a href=\"{}\">{name}</a></li>",
                    rupal_component::html::escape(url)
                )),
                None => o.push_str(&format!("<li>{name}</li>")),
            }
        }
        o.push_str("</ul></div>");
        o.push_str("</dd>");
    }
    o.push_str(&el("dt", &t("Provided by Drupal core", &[])));
    o.push_str("<dd>");
    o.push_str(&t("As mentioned previously, some field types, widgets, and formatters are provided by Drupal core. Here are some notes on how to use some of these:", &[]));
    o.push_str("<ul>");
    o.push_str("<li><p>");
    o.push_str(&t("<strong>Entity Reference</strong> fields allow you to create fields that contain links to other entities (such as content items, taxonomy terms, etc.) within the site. This allows you, for example, to include a link to a user within a content item. For more information, see <a href=\":er_do\">the online documentation for the Entity Reference module</a>.", &[(":er_do", Value::str("https://drupal.org/documentation/modules/entityreference"))]));
    o.push_str("</p>");
    o.push_str("<dl>");
    o.push_str(&el(
        "dt",
        &t("Managing and displaying entity reference fields", &[]),
    ));
    o.push_str(&el("dd", &t("The <em>settings</em> and the <em>display</em> of the entity reference field can be configured separately. See the <a href=\":field_ui\">Field UI help</a> for more information on how to manage fields and their display.", &[(":field_ui", field_ui_url)])));
    o.push_str(&el("dt", &t("Selecting reference type", &[])));
    o.push_str(&el("dd", &t("In the field settings you can select which entity type you want to create a reference to.", &[])));
    o.push_str(&el("dt", &t("Filtering and sorting reference fields", &[])));
    o.push_str(&el("dd", &t("Depending on the chosen entity type, additional filtering and sorting options are available for the list of entities that can be referred to, in the field settings. For example, the list of users can be filtered by role and sorted by name or ID.", &[])));
    o.push_str(&el("dt", &t("Displaying a reference", &[])));
    o.push_str(&el("dd", &t("An entity reference can be displayed as a simple label with or without a link to the entity. Alternatively, the referenced entity can be displayed as a teaser (or any other available view mode) inside the referencing entity.", &[])));
    o.push_str(&el("dt", &t("Configuring form displays", &[])));
    o.push_str("<dd>");
    o.push_str(&t(
        "Reference fields have several widgets available on the <em>Manage form display</em> page:",
        &[],
    ));
    o.push_str("<ul>");
    o.push_str(&el("li", &t("The <em>Check boxes/radio buttons</em> widget displays the existing entities for the entity type as check boxes or radio buttons based on the <em>Allowed number of values</em> set for the field.", &[])));
    o.push_str(&el("li", &t("The <em>Select list</em> widget displays the existing entities in a drop-down list or scrolling list box based on the <em>Allowed number of values</em> setting for the field.", &[])));
    o.push_str(&el("li", &t("The <em>Autocomplete</em> widget displays text fields in which users can type entity labels based on the <em>Allowed number of values</em>. The widget can be configured to display all entities that contain the typed characters or restricted to those starting with those characters.", &[])));
    o.push_str(&el("li", &t("The <em>Autocomplete (Tags style)</em> widget displays a multi-text field in which users can type in a comma-separated list of entity labels.", &[])));
    o.push_str("</ul></dd>");
    o.push_str("</dl></li>");
    o.push_str(&el("li", &t("<strong>Number fields</strong>: When you add a number field you can choose from three types: <em>decimal</em>, <em>float</em>, and <em>integer</em>. The <em>decimal</em> number field type allows users to enter exact decimal values, with fixed numbers of decimal places. The <em>float</em> number field type allows users to enter approximate decimal values. The <em>integer</em> number field type allows users to enter whole numbers, such as years (for example, 2012) or values (for example, 1, 2, 5, 305). It does not allow decimals.", &[])));
    o.push_str("</ul></dd>");
    o.push_str("</dl>");
    o
}

/// The text of `help.page.config` (the
/// hook is `config_sync::config_help`).
#[must_use]
pub fn config(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Configuration Manager module provides a user interface for importing and exporting configuration changes between installations of your website in different environments. Configuration is stored in YAML format. For more information, see the <a href=\":url\">online documentation for the Configuration Manager module</a>.", &[(":url", Value::str("https://www.drupal.org/documentation/administer/config"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Exporting the full configuration", &[])));
    o.push_str(&el("dd", &t("You can create and download an archive consisting of all your site's configuration exported as <em>*.yml</em> files on the <a href=\":url\">Export</a> page.", &[(":url", url_value(env, "/admin/config/development/configuration/full/export"))])));
    o.push_str(&el("dt", &t("Importing a full configuration", &[])));
    o.push_str(&el("dd", &t("You can upload a full site configuration from an archive file on the <a href=\":url\">Import</a> page. When importing data from a different environment, the site and import files must have matching configuration values for UUID in the <em>system.site</em> configuration item. That means that your other environments should initially be set up as clones of the target site. Migrations are not supported.", &[(":url", url_value(env, "/admin/config/development/configuration/full/import"))])));
    o.push_str(&el("dt", &t("Synchronizing configuration", &[])));
    o.push_str(&el("dd", &t("You can review differences between the active configuration and an imported configuration archive on the <a href=\":synchronize\">Synchronize</a> page to ensure that the changes are as expected, before finalizing the import. The Synchronize page also shows configuration items that would be added or removed.", &[(":synchronize", url_value(env, "/admin/config/development/configuration"))])));
    o.push_str(&el("dt", &t("Exporting a single configuration item", &[])));
    o.push_str(&el("dd", &t("You can export a single configuration item by selecting a <em>Configuration type</em> and <em>Configuration name</em> on the <a href=\":single-export\">Single export</a> page. The configuration and its corresponding <em>*.yml file name</em> are then displayed on the page for you to copy.", &[(":single-export", url_value(env, "/admin/config/development/configuration/single/export"))])));
    o.push_str(&el("dt", &t("Importing a single configuration item", &[])));
    o.push_str(&el("dd", &t("You can import a single configuration item by pasting it in YAML format into the form on the <a href=\":single-import\">Single import</a> page.", &[(":single-import", url_value(env, "/admin/config/development/configuration/single/import"))])));
    o.push_str("</dl>");
    o
}
