//! Rupal's help topics: Rupal's own text, written for
//! Rupal (not copied from Drupal's `help_topics`). One topic per task a site
//! builder has; the provider (the ID before the first `.`) is `core` or the
//! module that the topic needs.
//!
//! Links: `<a href="route:ROUTE">` (a route without parameters; plain text
//! when the route is missing or not accessible) and `<a href="topic:ID">`
//! (plain text when the topic's provider is not enabled). The test
//! `topics_are_valid` checks the IDs, providers, routes and related topics.

use super::Part::{H2, Ol, P, Ul};
use super::Topic;

/// All of Rupal's help topics.
pub const TOPICS: &[Topic] = &[
    Topic {
        id: "core.getting_started",
        label: "Getting started with Rupal",
        top_level: true,
        related: &[
            "node.content",
            "core.content_structure",
            "core.appearance",
            "core.extending",
            "core.site_configuration",
        ],
        body: &[
            P(
                "Rupal is a content management system written in Rust. It keeps the data model of Drupal core 12: a site stores content, configuration and users in the same tables and formats, and Rupal serves it with its own themes.",
            ),
            H2("First steps"),
            Ol(&[
                "Set the site name, email address and front page on the <a href=\"route:system.site_information_settings\">Basic site settings</a> page.",
                "Review the <a href=\"route:entity.node_type.collection\">content types</a> and their fields, and add the fields your content needs.",
                "<a href=\"route:node.add_page\">Add content</a> and check how it looks on the front page.",
                "Create <a href=\"route:entity.user.collection\">user accounts</a> for the people who work on the site, and give them roles.",
                "Check the <a href=\"route:system.status\">Status report</a> for problems that need attention.",
            ]),
            H2("Where to find things"),
            Ul(&[
                "<strong>Content</strong>: everything that was posted on the site.",
                "<strong>Structure</strong>: content types, blocks, menus, taxonomy and views.",
                "<strong>Appearance</strong>: the themes of the site.",
                "<strong>Extend</strong>: the modules of the site.",
                "<strong>Configuration</strong>: site-wide settings.",
                "<strong>People</strong>: user accounts, roles and permissions.",
                "<strong>Reports</strong>: the status report, the log and available updates.",
            ]),
        ],
    },
    Topic {
        id: "core.appearance",
        label: "Changing the look of your site",
        top_level: true,
        related: &["block.placing_blocks", "core.getting_started"],
        body: &[
            P(
                "A theme decides how pages look. A Rupal site uses Rupal's themes: <em>Rupal Front</em> for the public pages and <em>Rupal Admin</em> for the administration pages. Both build on <em>Rupal Base</em>, which holds the templates, styles and scripts that they share.",
            ),
            P(
                "On the <a href=\"route:system.themes_page\">Appearance</a> page you choose the default theme and the administration theme. The <a href=\"route:system.theme_settings\">global settings</a> control the logo, the site name in the header and the favicon.",
            ),
            P(
                "Both themes follow the light or dark color scheme of the visitor's system and adapt to small screens.",
            ),
            P(
                "A site owner can override single templates without changing Rupal: put a template with the same file name in the <code>templates</code> folder below the folder that the <code>RUPAL_THEME_DIR</code> environment variable names.",
            ),
        ],
    },
    Topic {
        id: "core.extending",
        label: "Installing and uninstalling modules",
        top_level: true,
        related: &["core.command_line", "core.getting_started"],
        body: &[
            P(
                "Modules add features to a site. The modules that Rupal can run are compiled into the <code>rupal</code> program; installing a module turns it on for this site and creates its tables and configuration.",
            ),
            P(
                "Install modules on the <a href=\"route:system.modules_list\">Extend</a> page, or on the command line with <code>rupal pm:install MODULE</code>. A module that other installed modules need cannot be uninstalled before them.",
            ),
            P(
                "Uninstalling a module on the <a href=\"route:system.modules_uninstall\">Uninstall</a> page, or with <code>rupal pm:uninstall MODULE</code>, removes its data and configuration. Make a backup of the database first.",
            ),
        ],
    },
    Topic {
        id: "core.site_configuration",
        label: "Basic site configuration",
        top_level: true,
        related: &["core.performance", "core.maintenance_mode", "core.cron"],
        body: &[
            P("These settings apply to the whole site:"),
            Ul(&[
                "<a href=\"route:system.site_information_settings\">Basic site settings</a>: the site name, slogan, email address, front page and error pages.",
                "<a href=\"route:system.regional_settings\">Regional settings</a>: the default country, the first day of the week and the time zones.",
                "<a href=\"route:entity.date_format.collection\">Date and time formats</a>: the formats that pages use to show dates.",
                "<a href=\"route:system.file_system_settings\">File system</a>: where uploaded files are stored.",
                "<a href=\"route:system.logging_settings\">Logging and errors</a>: which errors are shown on pages.",
            ]),
            P(
                "Settings that must not change through the browser, such as the database connection and the file paths, are in the site's settings file. Values from the settings file override the values that forms save.",
            ),
        ],
    },
    Topic {
        id: "core.performance",
        label: "Caching and performance",
        top_level: false,
        related: &["core.site_configuration", "core.cron"],
        body: &[
            P(
                "Rupal caches rendered pages and parts of pages. Anonymous visitors get whole pages from the page cache; logged-in users get pages that are assembled from cached parts.",
            ),
            P(
                "On the <a href=\"route:system.performance_settings\">Performance</a> page you set how long browsers and proxies may keep pages, and whether stylesheets and scripts are combined into fewer files.",
            ),
            P(
                "Clear all caches after a change that does not show up, with the button on the Performance page or with <code>rupal cache:rebuild</code>.",
            ),
        ],
    },
    Topic {
        id: "core.cron",
        label: "Running scheduled tasks (cron)",
        top_level: false,
        related: &["core.site_configuration", "core.performance"],
        body: &[
            P(
                "Cron runs the regular tasks of a site: it removes old log entries and temporary files, checks for updates and processes queues.",
            ),
            P(
                "The <a href=\"route:system.cron_settings\">Cron</a> page runs cron now and shows the URL that runs it from outside. On a server, run <code>rupal core:cron</code> from the system scheduler, for example every hour.",
            ),
        ],
    },
    Topic {
        id: "core.maintenance_mode",
        label: "Taking the site offline",
        top_level: false,
        related: &["core.site_configuration", "core.security"],
        body: &[
            P(
                "In maintenance mode only users with the permission to use the site in maintenance mode can work on it; visitors see a message instead of the site.",
            ),
            P(
                "Turn it on and off, and write the message, on the <a href=\"route:system.site_maintenance_mode\">Maintenance mode</a> page. Use it while you update the site or import data.",
            ),
        ],
    },
    Topic {
        id: "core.security",
        label: "Keeping your site secure",
        top_level: true,
        related: &["user.roles", "core.monitoring", "core.maintenance_mode"],
        body: &[Ul(&[
            "Give each person the smallest set of <a href=\"route:user.admin_permissions\">permissions</a> they need. Permissions marked as restricted give control over the whole site.",
            "Check the <a href=\"route:system.status\">Status report</a> after each change of the server or the settings file. It shows, for example, whether trusted host patterns are set.",
            "Keep the <code>rupal</code> program up to date and run <code>rupal updatedb</code> after each update.",
            "Allow only safe HTML in <a href=\"route:filter.admin_overview\">text formats</a> that untrusted users can use.",
            "Make regular backups of the database and the files directory.",
        ])],
    },
    Topic {
        id: "core.monitoring",
        label: "Monitoring your site",
        top_level: true,
        related: &["core.security", "dblog.log"],
        body: &[
            P(
                "The <a href=\"route:system.status\">Status report</a> lists the state of the site and of the server: the versions, the database, file permissions, cron and the settings that need attention. Errors are listed first.",
            ),
            P(
                "The <a href=\"route:system.admin_reports\">Reports</a> section holds the other reports, such as the log and the available updates.",
            ),
        ],
    },
    Topic {
        id: "core.command_line",
        label: "The rupal command",
        top_level: true,
        related: &["core.extending", "core.import"],
        body: &[
            P(
                "The <code>rupal</code> program serves the site and administers it from the command line. Each command takes the site's settings file with <code>--settings</code>.",
            ),
            Ul(&[
                "<code>rupal serve</code>: serve the site over HTTP.",
                "<code>rupal status</code>: show the site, its database and its modules.",
                "<code>rupal cache:rebuild</code>: clear all caches.",
                "<code>rupal config:export</code> and <code>rupal config:import</code>: move configuration between sites.",
                "<code>rupal pm:install</code> and <code>rupal pm:uninstall</code>: install and uninstall modules.",
                "<code>rupal updatedb</code>: run the database updates after an update of Rupal.",
                "<code>rupal core:cron</code>: run cron.",
                "<code>rupal locale:import</code>: import a translation file.",
            ]),
            P("<code>rupal --help</code> lists all commands and their options."),
        ],
    },
    Topic {
        id: "core.import",
        label: "Moving a Drupal site to Rupal",
        top_level: true,
        related: &["core.command_line", "core.appearance"],
        body: &[
            P(
                "Rupal reads the database of a Drupal 12 site. The import keeps the content, the configuration, the users and their passwords; it rebuilds the caches and the data that only PHP can read.",
            ),
            Ol(&[
                "Make a copy of the Drupal site's database and files.",
                "Check the copy with <code>rupal import:php-site --dry-run</code>. The report lists the modules, tables and data that Rupal does not convert.",
                "Run <code>rupal import:php-site</code> on the copy.",
                "Serve the copy with <code>rupal serve</code> and check its pages.",
            ]),
            P(
                "The import moves the site to Rupal's themes; the configuration of its Drupal themes stays in the database.",
            ),
        ],
    },
    Topic {
        id: "core.content_structure",
        label: "Content structure",
        top_level: true,
        related: &[
            "node.content_types",
            "field_ui.fields",
            "taxonomy.categorizing",
            "menu_ui.menus",
            "block.placing_blocks",
        ],
        body: &[
            P(
                "The content of a site is made of entities: content items, users, comments, taxonomy terms, media items and content blocks. Each kind has types (bundles); each type has its own fields.",
            ),
            Ul(&[
                "<a href=\"topic:node.content_types\">Content types</a> define the kinds of content items, such as articles and basic pages.",
                "<a href=\"topic:field_ui.fields\">Fields</a> hold the data of an item: text, images, dates, links or references to other items.",
                "<a href=\"topic:taxonomy.categorizing\">Taxonomy</a> sorts content into categories.",
                "<a href=\"topic:menu_ui.menus\">Menus</a> and <a href=\"topic:block.placing_blocks\">blocks</a> decide what appears around the content.",
            ]),
        ],
    },
    Topic {
        id: "node.content",
        label: "Managing content",
        top_level: true,
        related: &["node.creating_content", "node.content_types"],
        body: &[
            P(
                "The <a href=\"route:system.admin_content\">Content</a> page lists all content items. Filter the list by title, type, status or language, and change many items at once with the bulk actions: publish, unpublish, promote to the front page or delete.",
            ),
            P(
                "An unpublished item is only visible to its author and to users who may see unpublished content. Items promoted to the front page appear in the front page list, newest first; sticky items stay at the top.",
            ),
        ],
    },
    Topic {
        id: "node.creating_content",
        label: "Creating and editing content",
        top_level: false,
        related: &["node.content", "core.text_formats"],
        body: &[
            P(
                "To create an item, open <a href=\"route:node.add_page\">Add content</a> and choose a content type. Fill in the title and the fields, then save. The sidebar of the form holds the publishing options, the author, the URL alias and the revision note.",
            ),
            P(
                "Each save can create a revision. The <em>Revisions</em> tab of an item lists them; you can compare and revert to an older revision.",
            ),
        ],
    },
    Topic {
        id: "node.content_types",
        label: "Content types",
        top_level: false,
        related: &["field_ui.fields", "core.content_structure"],
        body: &[
            P(
                "A content type sets the fields, the form and the display of its items, and the defaults for new items: published or not, promoted to the front page, new revision on each save.",
            ),
            P(
                "Manage the types on the <a href=\"route:entity.node_type.collection\">Content types</a> page, or <a href=\"route:node.type_add\">add a content type</a>. The <em>standard</em> install has the types <em>Article</em> and <em>Basic page</em>.",
            ),
        ],
    },
    Topic {
        id: "field_ui.fields",
        label: "Adding fields",
        top_level: false,
        related: &["node.content_types", "field_ui.displays"],
        body: &[
            P(
                "On the <em>Manage fields</em> tab of a content type, add a field: choose its type (text, number, date, image, file, link, reference to other items), give it a label and set how many values it holds.",
            ),
            P(
                "A field can be re-used by other types of the same entity. Deleting a field deletes its data in all items.",
            ),
        ],
    },
    Topic {
        id: "field_ui.displays",
        label: "Forms and displays of fields",
        top_level: false,
        related: &["field_ui.fields"],
        body: &[P(
            "The <em>Manage form display</em> tab orders the fields of the edit form and chooses their widgets. The <em>Manage display</em> tab orders the fields of the page and chooses their formats, for each view mode (for example <em>Default</em> and <em>Teaser</em>).",
        )],
    },
    Topic {
        id: "block.placing_blocks",
        label: "Placing blocks",
        top_level: true,
        related: &["core.appearance", "menu_ui.menus"],
        body: &[
            P(
                "Blocks are boxes of content in the regions of a theme: the header, sidebars, footer and so on. The <a href=\"route:block.admin_display\">Block layout</a> page lists the regions of each theme and the blocks in them.",
            ),
            P(
                "Use <em>Place block</em> next to a region to add a block. Each block can be shown only on some pages, for some content types or for some roles. Drag blocks to change their order, then save the layout.",
            ),
            P(
                "Content blocks are blocks whose text you write yourself. Manage them in the <a href=\"route:entity.block_content.collection\">content block library</a>.",
            ),
        ],
    },
    Topic {
        id: "menu_ui.menus",
        label: "Menus and navigation",
        top_level: true,
        related: &["block.placing_blocks", "core.content_structure"],
        body: &[
            P(
                "A menu is a list of links, shown in a block. The <a href=\"route:entity.menu.collection\">Menus</a> page lists the menus of the site; <em>Main navigation</em> is the menu in the header of the public pages.",
            ),
            P(
                "Add a link to a menu on the menu's edit page, or from the <em>Menu settings</em> of a content item's form. Drag links to change their order and nesting.",
            ),
        ],
    },
    Topic {
        id: "taxonomy.categorizing",
        label: "Categorizing content",
        top_level: true,
        related: &["core.content_structure", "field_ui.fields"],
        body: &[
            P(
                "Taxonomy sorts content with terms, grouped in vocabularies. The <em>standard</em> install has the vocabulary <em>Tags</em>, used by articles.",
            ),
            P(
                "Manage vocabularies and their terms on the <a href=\"route:entity.taxonomy_vocabulary.collection\">Taxonomy</a> page. To use a vocabulary, add a field that refers to its terms to a content type.",
            ),
        ],
    },
    Topic {
        id: "user.accounts",
        label: "Managing user accounts",
        top_level: true,
        related: &["user.roles", "user.account_settings"],
        body: &[
            P(
                "The <a href=\"route:entity.user.collection\">People</a> page lists the user accounts. <a href=\"route:user.admin_create\">Add a user</a>, or block, unblock and change the roles of many accounts at once.",
            ),
            P(
                "The first account of the site can do everything. Use it for administration only and work with an account that has the roles you need.",
            ),
        ],
    },
    Topic {
        id: "user.roles",
        label: "Roles and permissions",
        top_level: false,
        related: &["user.accounts", "core.security"],
        body: &[
            P(
                "A permission allows one action, such as creating articles or administering blocks. A role is a set of permissions; each account has one or more roles.",
            ),
            P(
                "Every visitor has the role <em>Anonymous user</em>; every logged-in user has the role <em>Authenticated user</em>. Add roles on the <a href=\"route:entity.user_role.collection\">Roles</a> page and give them permissions on the <a href=\"route:user.admin_permissions\">Permissions</a> page.",
            ),
        ],
    },
    Topic {
        id: "user.account_settings",
        label: "Registration and account settings",
        top_level: false,
        related: &["user.accounts"],
        body: &[P(
            "The <a href=\"route:entity.user.admin_form\">Account settings</a> page decides who may register an account (only administrators, visitors, or visitors with an administrator's approval), what happens when an account is cancelled, and the emails that users get.",
        )],
    },
    Topic {
        id: "core.text_formats",
        label: "Text formats",
        top_level: false,
        related: &["node.creating_content", "core.security"],
        body: &[
            P(
                "A text format decides which HTML a text field keeps and which editor its form shows. Each format has filters, for example to allow only some HTML tags or to turn URLs into links.",
            ),
            P(
                "Manage the formats and the roles that may use them on the <a href=\"route:filter.admin_overview\">Text formats and editors</a> page. Give formats that allow all HTML only to trusted roles.",
            ),
        ],
    },
    Topic {
        id: "image.styles",
        label: "Image styles",
        top_level: false,
        related: &["field_ui.displays"],
        body: &[
            P(
                "An image style makes a copy of each uploaded image in another size or shape, for example a thumbnail. The copies are made on the first request and kept.",
            ),
            P(
                "Manage the styles and their effects (scale, crop, convert) on the <a href=\"route:entity.image_style.collection\">Image styles</a> page. Choose the style of an image field on its content type's <em>Manage display</em> tab.",
            ),
        ],
    },
    Topic {
        id: "path.url_aliases",
        label: "URL aliases",
        top_level: false,
        related: &["node.creating_content"],
        body: &[P(
            "A URL alias gives a page a readable path, such as <code>/about</code> instead of <code>/node/1</code>. Set it in the <em>URL alias</em> part of a content item's form, or manage all aliases on the <a href=\"route:entity.path_alias.collection\">URL aliases</a> page.",
        )],
    },
    Topic {
        id: "comment.comments",
        label: "Comments",
        top_level: true,
        related: &["node.content_types", "user.roles"],
        body: &[
            P(
                "Comments let users discuss content. A content type gets comments through a comment field; its settings decide whether comments are open, closed or hidden, and how they are threaded.",
            ),
            P(
                "Comments of users without the permission to skip approval wait for approval. Review them on the <a href=\"route:comment.admin\">Comments</a> page.",
            ),
        ],
    },
    Topic {
        id: "media.media",
        label: "Managing media",
        top_level: true,
        related: &["field_ui.fields"],
        body: &[
            P(
                "Media items are re-usable images, documents, audio and video files and remote videos. Each media type stores its source (a file or a URL) and its own fields.",
            ),
            P(
                "Manage the types on the <a href=\"route:entity.media_type.collection\">Media types</a> page. To use media in content, add a field that refers to media items to a content type.",
            ),
        ],
    },
    Topic {
        id: "views_ui.views",
        label: "Building lists with views",
        top_level: true,
        related: &["core.content_structure"],
        body: &[
            P(
                "A view is a list of items, such as the newest articles or the people of a role, shown as a page, a block or a feed. Many lists of a site are views: the front page, the content and people lists of the administration pages.",
            ),
            P(
                "Manage the views on the <a href=\"route:entity.view.collection\">Views</a> page, or <a href=\"route:views_ui.add\">add a view</a>. A view chooses the items with filters, sorts them and shows them in a format: a list, a grid or a table.",
            ),
        ],
    },
    Topic {
        id: "dblog.log",
        label: "Reading the site log",
        top_level: false,
        related: &["core.monitoring"],
        body: &[
            P(
                "The <a href=\"route:dblog.overview\">Recent log messages</a> page lists events of the site: errors, warnings, logins, content changes. Filter the list by type and severity; open an entry for its details.",
            ),
            P(
                "The log keeps a limited number of entries; cron removes older ones. Set the number on the <a href=\"route:system.logging_settings\">Logging and errors</a> page.",
            ),
        ],
    },
    Topic {
        id: "update.available_updates",
        label: "Checking for updates",
        top_level: false,
        related: &["core.security", "core.monitoring"],
        body: &[
            P(
                "The <a href=\"route:update.status\">Available updates</a> report compares the installed versions with the release history and marks security updates.",
            ),
            P(
                "Rupal implements Drupal core 12; the report checks that version against Drupal's release history. Set how often the site checks, and who gets an email, on the <a href=\"route:update.settings\">Update settings</a> page.",
            ),
        ],
    },
    Topic {
        id: "language.languages",
        label: "Adding languages",
        top_level: true,
        related: &["locale.translating_the_interface"],
        body: &[
            P(
                "Add the languages of the site on the <a href=\"route:entity.configurable_language.collection\">Languages</a> page. The default language is the language of new content and of the interface when nothing else decides.",
            ),
            P(
                "The <a href=\"route:language.negotiation\">Detection and selection</a> page decides how the site chooses the language of a page: from the URL prefix, the browser, the user's account or the default.",
            ),
        ],
    },
    Topic {
        id: "locale.translating_the_interface",
        label: "Translating the user interface",
        top_level: true,
        related: &["language.languages"],
        body: &[
            P(
                "The interface text of Rupal (labels, messages, help) can be shown in each language of the site. Import a translation file with <code>rupal locale:import LANGCODE FILE</code>, then correct single strings on the <a href=\"route:locale.translate_page\">User interface translation</a> page.",
            ),
            P(
                "Rupal's string catalog <code>translations/rupal.pot</code> lists every source string; <code>rupal locale:extract</code> prints it. Translation files of Drupal core match the strings that Rupal shares with Drupal.",
            ),
        ],
    },
    Topic {
        id: "help.writing_topics",
        label: "Writing help topics",
        top_level: false,
        related: &["core.getting_started"],
        body: &[
            P(
                "Rupal's help topics are Rust declarations of the help module: an ID whose first part names the module that the topic needs, a label, the related topics and the text as paragraphs, headings and lists.",
            ),
            P(
                "Each paragraph is one translatable string. Links use <code>route:ROUTE_NAME</code> or <code>topic:TOPIC_ID</code> as their address; a link to a page the user cannot open shows as plain text.",
            ),
        ],
    },
];
