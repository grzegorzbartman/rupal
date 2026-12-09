//! Rupal's product wording: the source strings that
//! present the running software as Drupal or send its users to drupal.org
//! for documentation and support, and the source string a Rupal site uses
//! in their place.
//!
//! The code keeps calling `t()` with Drupal's source string (a site on a
//! Drupal theme, the legacy path, prints PHP's text; Drupal's `.po` files
//! still match every other string). A site on Rupal's themes asks the
//! request's [`TranslationManager`](crate::TranslationManager) with the
//! wording on ([`TranslationManager::with_rupal_wording`](crate::TranslationManager::with_rupal_wording)):
//! [`rupal_source`] replaces the source before the lookup, so the Rupal
//! string is the one that translations translate and the one in Rupal's
//! string catalog (`translations/rupal.pot`).
//!
//! What stays Drupal's (the rule): machine names,
//! config keys and values, route and permission names, PHP-format data and
//! API responses, and true statements about Drupal (compatibility with
//! Drupal core 12, the Drupal release history that the update module reads,
//! the drupal.org announcements feed, migrations from Drupal).

/// One replaced source string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wording {
    /// The source string of the `t()` call (Drupal's).
    pub drupal: &'static str,
    /// The `t()` context (`''` for none).
    pub context: &'static str,
    /// The source string of a site on Rupal's themes. Placeholders that the
    /// call passes and this string does not name are ignored (`t()`
    /// replaces only the placeholders a string contains).
    pub rupal: &'static str,
}

/// The replaced source strings, sorted by `drupal` (a test checks it).
pub const WORDING: &[Wording] = &[
    Wording {
        drupal: "<strong>Entity Reference</strong> fields allow you to create fields that contain links to other entities (such as content items, taxonomy terms, etc.) within the site. This allows you, for example, to include a link to a user within a content item. For more information, see <a href=\":er_do\">the online documentation for the Entity Reference module</a>.",
        context: "",
        rupal: "<strong>Entity Reference</strong> fields allow you to create fields that contain links to other entities (such as content items, taxonomy terms, etc.) within the site. This allows you, for example, to include a link to a user within a content item.",
    },
    Wording {
        drupal: "A Drupal path or external URL the more link will point to. Note that this will override the link display setting above.",
        context: "",
        rupal: "An internal path or external URL the more link will point to. Note that this will override the link display setting above.",
    },
    Wording {
        drupal: "A local file system path where optimized assets files will be stored. This directory must exist and be writable by Drupal. This directory must be relative to the Drupal installation directory and be accessible over the web. This must be changed in settings.php",
        context: "",
        rupal: "A local file system path where optimized asset files are stored. The directory must exist, be writable by Rupal and be reachable over the web. Change it in the site's settings file.",
    },
    Wording {
        drupal: "A local file system path where public files will be stored. This directory must exist and be writable by Drupal. This directory must be relative to the Drupal installation directory and be accessible over the web. This must be changed in settings.php",
        context: "",
        rupal: "A local file system path where public files are stored. The directory must exist, be writable by Rupal and be reachable over the web. Change it in the site's settings file.",
    },
    Wording {
        drupal: "Add <a href=\":modules\">contributed modules</a> to extend your site's functionality.",
        context: "",
        rupal: "Install the modules that your site needs. Each module listed here is part of Rupal; after an update of Rupal, run <code>rupal updatedb</code>.",
    },
    Wording {
        drupal: "An existing local file system path for storing private files. It should be writable by Drupal and not accessible over the web. This must be changed in settings.php",
        context: "",
        rupal: "An existing local file system path for private files. It must be writable by Rupal and not reachable over the web. Change it in the site's settings file.",
    },
    Wording {
        drupal: "As mentioned previously, some field types, widgets, and formatters are provided by Drupal core. Here are some notes on how to use some of these:",
        context: "",
        rupal: "As mentioned previously, some field types, widgets, and formatters are provided by Rupal core. Here are some notes on how to use some of these:",
    },
    Wording {
        drupal: "Contextual links for an area on a page are displayed using a contextual links button. Hovering over the area of interest will temporarily make the contextual links button visible (which looks like a pencil in most themes, and is normally displayed in the upper right corner of the area). The icon typically looks like this: @picture Once the contextual links button for the area of interest is visible, click the button to display the links.",
        context: "",
        rupal: "Contextual links for an area on a page are displayed using a contextual links button. Hovering over the area of interest will temporarily make the contextual links button visible (which looks like a pencil in most themes, and is normally displayed in the upper right corner of the area). Once the contextual links button for the area of interest is visible, click the button to display the links.",
    },
    Wording {
        drupal: "Drupal has the potential to run many queries while a view is being rendered. Checking this box will display every query run during view render as part of the live preview.",
        context: "",
        rupal: "A view can run many queries while it is rendered. Check this box to show every query of the render in the live preview.",
    },
    Wording {
        drupal: "For accessibility and search engine optimization, all images that convey meaning on websites should have alternate text. Drupal also allows entry of title text for images, but it can lead to confusion for screen reader users and its use is not recommended. Image fields can be configured so that alternate and title text fields are enabled or disabled; if enabled, the fields can be set to be required. The recommended setting is to enable and require alternate text and disable title text.",
        context: "",
        rupal: "For accessibility and search engine optimization, all images that convey meaning on websites should have alternate text. Rupal also allows entry of title text for images, but it can lead to confusion for screen reader users and its use is not recommended. Image fields can be configured so that alternate and title text fields are enabled or disabled; if enabled, the fields can be set to be required. The recommended setting is to enable and require alternate text and disable title text.",
    },
    Wording {
        drupal: "For more information, see the <a href=\":drupal-org-help\">online documentation for the Custom Menu Links module</a>. If you install the Menu UI module, it provides an interface for managing menus and menu links.",
        context: "",
        rupal: "If you install the Menu UI module, it provides an interface for managing menus and menu links.",
    },
    Wording {
        drupal: "For more information, see the online handbook entry for <a href=\":cron-handbook\">configuring cron jobs</a>.",
        context: "",
        rupal: "Run <code>rupal core:cron</code> from the system scheduler, or open the cron URL of the Cron page, to run it regularly.",
    },
    Wording {
        drupal: "Here you can find a short overview of your site's parameters as well as any problems detected with your installation. It may be useful to copy and paste this information into support requests filed on Drupal.org's support forums and project issue queues. Before filing a support request, ensure that your web server meets the <a href=\":system-requirements\">system requirements.</a>",
        context: "",
        rupal: "Here you can find a short overview of your site's parameters as well as any problems detected with your installation. It may be useful to copy and paste this information into a Rupal support request or bug report. Before filing one, check that the errors and warnings below are fixed or understood.",
    },
    Wording {
        drupal: "If set, any exposed widgets will not appear with this view. Instead, a block will be made available to the Drupal block administration system, and the exposed form will appear there. Note that this block must be enabled manually, Views will not enable it for you.",
        context: "",
        rupal: "If set, any exposed widgets will not appear with this view. Instead, a block will be made available on the Block layout page, and the exposed form will appear there. Note that this block must be placed manually, Views will not place it for you.",
    },
    Wording {
        drupal: "In order for the site and its modules to continue to operate well, a set of routine administrative operations must run on a regular basis; these operations are known as <em>cron</em> tasks. On the <a href=\":cron\">Cron page</a>, you can configure cron to run periodically as part of server responses by installing the <em>Automated Cron</em> module, or you can turn this off and trigger cron from an outside process on your web server. You can verify the status of cron tasks by visiting the <a href=\":status\">Status report page</a>. For more information, see the <a href=\":handbook\">online documentation for configuring cron jobs</a>.",
        context: "",
        rupal: "In order for the site and its modules to continue to operate well, a set of routine administrative operations must run on a regular basis; these operations are known as <em>cron</em> tasks. On the <a href=\":cron\">Cron page</a>, you can configure cron to run periodically as part of server responses by installing the <em>Automated Cron</em> module, or you can turn this off and trigger cron from an outside process on your web server. You can verify the status of cron tasks by visiting the <a href=\":status\">Status report page</a>.",
    },
    Wording {
        drupal: "It is required by the Menu UI module, which provides an interface for managing menus and menu links. For more information, see the <a href=\":menu-help\">Menu UI module help page</a> and the <a href=\":drupal-org-help\">online documentation for the Custom Menu Links module</a>.",
        context: "",
        rupal: "It is required by the Menu UI module, which provides an interface for managing menus and menu links. For more information, see the <a href=\":menu-help\">Menu UI module help page</a>.",
    },
    Wording {
        drupal: "Learn about Drupal Core and Drupal CMS.",
        context: "",
        rupal: "First steps on a new Rupal site.",
    },
    Wording {
        drupal: "More information about setting up scheduled tasks can be found by <a href=\":url\">reading the cron tutorial on drupal.org</a>.",
        context: "",
        rupal: "To run cron from the system scheduler instead, call <code>rupal core:cron</code> or request the cron URL above.",
    },
    Wording {
        drupal: "One or more problems were detected with your Drupal installation. Check the <a href=\":status\">status report</a> for more information.",
        context: "",
        rupal: "One or more problems were detected with your Rupal site. Check the <a href=\":status\">status report</a> for more information.",
    },
    Wording {
        drupal: "Powered by Drupal",
        context: "",
        rupal: "Powered by Rupal",
    },
    Wording {
        drupal: "Private local files served by Drupal.",
        context: "",
        rupal: "Private local files served by Rupal.",
    },
    Wording {
        drupal: "Provided by Drupal core",
        context: "",
        rupal: "Provided by Rupal core",
    },
    Wording {
        drupal: "REST support for content types (provided by the <a href=\":node\">Node</a> module) is enabled by default. To enable support for other content entity types, you can use a <a href=\":config\" target=\"blank\">process based on configuration editing</a> or the contributed <a href=\":restui\">REST UI module</a>.",
        context: "",
        rupal: "REST support for content types (provided by the <a href=\":node\">Node</a> module) is enabled by default. To enable support for other content entity types, edit the configuration of their REST resources.",
    },
    Wording {
        drupal: "Revision support is currently read-only and only for the \"Content\" and \"Media\" entity types in JSON:API. See the <a href=\":jsonapi-docs\">JSON:API revision support documentation</a> for more information on the current status of revision support.",
        context: "",
        rupal: "Revision support is currently read-only and only for the \"Content\" and \"Media\" entity types in JSON:API.",
    },
    Wording {
        drupal: "See the <a href=\"@docs-link\">decoupled menus documentation</a> for more information.",
        context: "",
        rupal: "The endpoint serves each menu as a linkset (RFC 9264) at <code>/system/menu/{menu_name}/linkset</code>.",
    },
    Wording {
        drupal: "Set and configure the default theme for your website.  Alternative <a href=\":themes\">themes</a> are available.",
        context: "",
        rupal: "Set and configure the default theme and the administration theme of your website.",
    },
    Wording {
        drupal: "Some multilingual features currently do not work well with JSON:API. See the <a href=\":jsonapi-docs\">JSON:API multilingual support documentation</a> for more information on the current status of multilingual support.",
        context: "",
        rupal: "Some multilingual features currently do not work well with JSON:API.",
    },
    Wording {
        drupal: "The <a href=\":jsonapi-docs\">JSON:API</a> and <a href=\":rest-docs\">RESTful Web Services</a> modules serve similar purposes. <a href=\":comparison\">Read the comparison of the RESTFul Web Services and JSON:API modules</a> to determine the best choice for your site.",
        context: "",
        rupal: "The JSON:API and RESTful Web Services modules serve similar purposes.",
    },
    Wording {
        drupal: "The <a href=\":rest-docs\">RESTful Web Services</a> and <a href=\":jsonapi-docs\">JSON:API</a> modules serve similar purposes. <a href=\":comparison\">Read the comparison of the RESTFul Web Services and JSON:API modules</a> to determine the best choice for your site.",
        context: "",
        rupal: "The RESTful Web Services and JSON:API modules serve similar purposes.",
    },
    Wording {
        drupal: "The <em>Powered by Drupal</em> block is an optional link to the home page of the Drupal project. While there is absolutely no requirement that sites feature this link, it may be used to show support for Drupal.",
        context: "",
        rupal: "The <em>Powered by Rupal</em> block shows that the site runs on Rupal. It is optional.",
    },
    Wording {
        drupal: "The Automated Cron module runs cron operations for your site using normal browser/page requests instead of having to set up a separate cron job. The Automated Cron module checks at the end of each server response when cron operation was last ran and, if it has been too long since last run, it executes the cron tasks after sending a server response. For more information, see the <a href=\":automated_cron-documentation\">online documentation for the Automated Cron module</a>.",
        context: "",
        rupal: "The Automated Cron module runs cron operations for your site using normal browser/page requests instead of having to set up a separate cron job. The Automated Cron module checks at the end of each server response when cron operation was last ran and, if it has been too long since last run, it executes the cron tasks after sending a server response.",
    },
    Wording {
        drupal: "The BigPipe module sends pages with dynamic content in a way that allows browsers to show them much faster. For more information, see the <a href=\":big_pipe-documentation\">online documentation for the BigPipe module</a>.",
        context: "",
        rupal: "The BigPipe module sends pages with dynamic content in a way that allows browsers to show them much faster.",
    },
    Wording {
        drupal: "The Block Content module manages the creation, editing, and deletion of content blocks. Content blocks are field-able content entities managed by the <a href=\":field\">Field module</a>. For more information, see the <a href=\":block-content\">online documentation for the Block Content module</a>.",
        context: "",
        rupal: "The Block Content module manages the creation, editing, and deletion of content blocks. Content blocks are field-able content entities managed by the <a href=\":field\">Field module</a>.",
    },
    Wording {
        drupal: "The Block module allows you to place blocks in regions of your installed themes, and configure block settings. For more information, see the <a href=\":blocks-documentation\">online documentation for the Block module</a>.",
        context: "",
        rupal: "The Block module allows you to place blocks in regions of your installed themes, and configure block settings.",
    },
    Wording {
        drupal: "The Breakpoint module keeps track of the height, width, and resolution breakpoints where a responsive design needs to change in order to respond to different devices being used to view the site. This module does not have a user interface. For more information, see the <a href=\":docs\">online documentation for the Breakpoint module</a>.",
        context: "",
        rupal: "The Breakpoint module keeps track of the height, width, and resolution breakpoints where a responsive design needs to change in order to respond to different devices being used to view the site. This module does not have a user interface.",
    },
    Wording {
        drupal: "The CKEditor 5 module provides a highly-accessible, highly-usable visual text editor and adds a toolbar to text fields. Users can use buttons to format content and to create semantically correct and valid HTML. The CKEditor module uses the framework provided by the <a href=\":text_editor\">Text Editor module</a>. It requires JavaScript to be enabled in the browser. For more information, see the <a href=\":doc_url\">online documentation for the CKEditor 5 module</a> and the <a href=\":cke5_url\">CKEditor 5 website</a>.",
        context: "",
        rupal: "The CKEditor 5 module provides a highly-accessible, highly-usable visual text editor and adds a toolbar to text fields. Users can use buttons to format content and to create semantically correct and valid HTML. The CKEditor module uses the framework provided by the <a href=\":text_editor\">Text Editor module</a>. It requires JavaScript to be enabled in the browser.",
    },
    Wording {
        drupal: "The Comment module allows users to comment on site content, set commenting defaults and permissions, and moderate comments. For more information, see the <a href=\":comment\">online documentation for the Comment module</a>.",
        context: "",
        rupal: "The Comment module allows users to comment on site content, set commenting defaults and permissions, and moderate comments.",
    },
    Wording {
        drupal: "The Configuration Manager module provides a user interface for importing and exporting configuration changes between installations of your website in different environments. Configuration is stored in YAML format. For more information, see the <a href=\":url\">online documentation for the Configuration Manager module</a>.",
        context: "",
        rupal: "The Configuration Manager module provides a user interface for importing and exporting configuration changes between installations of your website in different environments. Configuration is stored in YAML format.",
    },
    Wording {
        drupal: "The Content Moderation module allows you to expand on Drupal's \"unpublished\" and \"published\" states for content. It allows you to have a published version that is live, but have a separate working copy that is undergoing review before it is published. This is achieved by using <a href=\":workflows\">Workflows</a> to apply different states and transitions to entities as needed. For more information, see the <a href=\":content_moderation\">online documentation for the Content Moderation module</a>.",
        context: "",
        rupal: "The Content Moderation module allows you to expand on Rupal's \"unpublished\" and \"published\" states for content. It allows you to have a published version that is live, but have a separate working copy that is undergoing review before it is published. This is achieved by using <a href=\":workflows\">Workflows</a> to apply different states and transitions to entities as needed.",
    },
    Wording {
        drupal: "The Content Translation module allows you to translate content, comments, content blocks, taxonomy terms, users and other <a href=\":field_help\" title=\"Field module help, with background on content entities\">content entities</a>. Together with the modules <a href=\":language\">Language</a>, <a href=\":config-trans\">Configuration Translation</a>, and <a href=\":locale\">Interface Translation</a>, it allows you to build multilingual websites. For more information, see the <a href=\":translation-entity\">online documentation for the Content Translation module</a>.",
        context: "",
        rupal: "The Content Translation module allows you to translate content, comments, content blocks, taxonomy terms, users and other <a href=\":field_help\" title=\"Field module help, with background on content entities\">content entities</a>. Together with the modules <a href=\":language\">Language</a>, <a href=\":config-trans\">Configuration Translation</a>, and <a href=\":locale\">Interface Translation</a>, it allows you to build multilingual websites.",
    },
    Wording {
        drupal: "The Contextual links module gives users with the <em>Use contextual links</em> permission quick access to tasks associated with certain areas of pages on your site. For example, a menu displayed as a block has links to edit the menu and configure the block. For more information, see the <a href=\":contextual\">online documentation for the Contextual Links module</a>.",
        context: "",
        rupal: "The Contextual links module gives users with the <em>Use contextual links</em> permission quick access to tasks associated with certain areas of pages on your site. For example, a menu displayed as a block has links to edit the menu and configure the block.",
    },
    Wording {
        drupal: "The Database Logging module logs system events in the Drupal database. For more information, see the <a href=\":dblog\">online documentation for the Database Logging module</a>.",
        context: "",
        rupal: "The Database Logging module logs system events in the site database.",
    },
    Wording {
        drupal: "The Database Logging module logs system events in the Drupal database. Monitor your site or debug site problems on this page.",
        context: "",
        rupal: "The Database Logging module logs system events in the site database. Monitor your site or debug site problems on this page.",
    },
    Wording {
        drupal: "The Datetime Range module provides a Date field that stores start dates and times, as well as end dates and times. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI module help</a> pages for general information on fields and how to create and manage them. For more information, see the <a href=\":datetime_do\">online documentation for the Datetime Range module</a>.",
        context: "",
        rupal: "The Datetime Range module provides a Date field that stores start dates and times, as well as end dates and times. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI module help</a> pages for general information on fields and how to create and manage them.",
    },
    Wording {
        drupal: "The Datetime module provides a Date field that stores dates and times. It also provides the Form API elements <em>datetime</em> and <em>datelist</em> for use in programming modules. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI module help</a> pages for general information on fields and how to create and manage them. For more information, see the <a href=\":datetime_do\">online documentation for the Datetime module</a>.",
        context: "",
        rupal: "The Datetime module provides a Date field that stores dates and times. It also provides the Form API elements <em>datetime</em> and <em>datelist</em> for use in programming modules. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI module help</a> pages for general information on fields and how to create and manage them.",
    },
    Wording {
        drupal: "The Drupal path or absolute URL for this link. You may enter data from this view as per the \"Replacement patterns\" below.",
        context: "",
        rupal: "The internal path or absolute URL for this link. You may enter data from this view as per the \"Replacement patterns\" below.",
    },
    Wording {
        drupal: "The Field UI module provides an administrative user interface (UI) for managing and displaying fields. Fields can be attached to most content entity sub-types. Different field types, widgets, and formatters are provided by the modules installed on your site, and managed by the Field module. For background information and terminology related to fields and entities, see the <a href=\":field\">Field module help page</a>. For more information about the Field UI, see the <a href=\":field_ui_docs\">online documentation for the Field UI module</a>.",
        context: "",
        rupal: "The Field UI module provides an administrative user interface (UI) for managing and displaying fields. Fields can be attached to most content entity sub-types. Different field types, widgets, and formatters are provided by the modules installed on your site, and managed by the Field module. For background information and terminology related to fields and entities, see the <a href=\":field\">Field module help page</a>.",
    },
    Wording {
        drupal: "The Field module allows custom data fields to be defined for <em>entity</em> types (see below). The Field module takes care of storing, loading, editing, and rendering field data. Most users will not interact with the Field module directly, but will instead use the <a href=\":field-ui-help\">Field UI module</a> user interface. Module developers can use the Field API to make new entity types \"fieldable\" and thus allow fields to be attached to them. For more information, see the <a href=\":field\">online documentation for the Field module</a>.",
        context: "",
        rupal: "The Field module allows custom data fields to be defined for <em>entity</em> types (see below). The Field module takes care of storing, loading, editing, and rendering field data. Most users will not interact with the Field module directly, but will instead use the <a href=\":field-ui-help\">Field UI module</a> user interface. Module developers can use the Field API to make new entity types \"fieldable\" and thus allow fields to be attached to them.",
    },
    Wording {
        drupal: "The Field module provides the infrastructure for fields; the field types, formatters, and widgets are provided by Drupal core or additional modules. Some of the modules are required; the optional modules can be installed from the <a href=\":modules\">Extend administration page</a>. Additional fields, formatters, and widgets may be provided by contributed modules, which you can find in the <a href=\":contrib\">contributed module section of Drupal.org</a>.",
        context: "",
        rupal: "The Field module provides the infrastructure for fields; the field types, formatters, and widgets are provided by Rupal core or additional modules. Some of the modules are required; the optional modules can be installed from the <a href=\":modules\">Extend administration page</a>.",
    },
    Wording {
        drupal: "The File module allows you to create fields that contain files. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for general information on fields and how to create and manage them. For more information, see the <a href=\":file_documentation\">online documentation for the File module</a>.",
        context: "",
        rupal: "The File module allows you to create fields that contain files. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for general information on fields and how to create and manage them.",
    },
    Wording {
        drupal: "The Filter module allows administrators to configure text formats. Text formats change how HTML tags and other text will be <em>processed and displayed</em> in the site. They are used to transform text, and also help to defend your website against potentially damaging input from malicious users. Visual text editors can be associated with text formats by using the <a href=\":editor_help\">Text Editor module</a>. For more information, see the <a href=\":filter_do\">online documentation for the Filter module</a>.",
        context: "",
        rupal: "The Filter module allows administrators to configure text formats. Text formats change how HTML tags and other text will be <em>processed and displayed</em> in the site. They are used to transform text, and also help to defend your website against potentially damaging input from malicious users. Visual text editors can be associated with text formats by using the <a href=\":editor_help\">Text Editor module</a>.",
    },
    Wording {
        drupal: "The HTTP Basic Authentication module supplies an <a href=\"http://en.wikipedia.org/wiki/Basic_access_authentication\">HTTP Basic authentication</a> provider for web service requests. This authentication provider authenticates requests using the HTTP Basic Authentication username and password, as an alternative to using Drupal's standard cookie-based authentication system. It is only useful if your site provides web services configured to use this type of authentication (for instance, the <a href=\":rest_help\">RESTful Web Services module</a>). For more information, see the <a href=\":hba_do\">online documentation for the HTTP Basic Authentication module</a>.",
        context: "",
        rupal: "The HTTP Basic Authentication module supplies an <a href=\"http://en.wikipedia.org/wiki/Basic_access_authentication\">HTTP Basic authentication</a> provider for web service requests. This authentication provider authenticates requests using the HTTP Basic Authentication username and password, as an alternative to using Rupal's standard cookie-based authentication system. It is only useful if your site provides web services configured to use this type of authentication (for instance, the <a href=\":rest_help\">RESTful Web Services module</a>).",
    },
    Wording {
        drupal: "The Image module allows you to create fields that contain image files and to configure <a href=\":image_styles\">Image styles</a> that can be used to manipulate the display of images. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for terminology and general information on entities, fields, and how to create and manage fields. For more information, see the <a href=\":image_documentation\">online documentation for the Image module</a>.",
        context: "",
        rupal: "The Image module allows you to create fields that contain image files and to configure <a href=\":image_styles\">Image styles</a> that can be used to manipulate the display of images. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for terminology and general information on entities, fields, and how to create and manage fields.",
    },
    Wording {
        drupal: "The Internal Dynamic Page Cache module caches pages for all users in the database, handling dynamic content correctly. For more information, see the <a href=\":dynamic_page_cache-documentation\">online documentation for the Internal Dynamic Page Cache module</a>.",
        context: "",
        rupal: "The Internal Dynamic Page Cache module caches pages for all users in the database, handling dynamic content correctly.",
    },
    Wording {
        drupal: "The Internal Page Cache module caches pages for anonymous users in the database. For more information, see the <a href=\":pagecache-documentation\">online documentation for the Internal Page Cache module</a>.",
        context: "",
        rupal: "The Internal Page Cache module caches pages for anonymous users in the database.",
    },
    Wording {
        drupal: "The JSON:API module is a fully compliant implementation of the <a href=\":spec\">JSON:API Specification</a>. By following shared conventions, you can increase productivity, take advantage of generalized tooling, and focus on what matters: your application. Clients built around JSON:API are able to take advantage of features like efficient response caching, which can sometimes eliminate network requests entirely. For more information, see the <a href=\":docs\">online documentation for the JSON:API module</a>.",
        context: "",
        rupal: "The JSON:API module is a fully compliant implementation of the <a href=\":spec\">JSON:API Specification</a>. By following shared conventions, you can increase productivity, take advantage of generalized tooling, and focus on what matters: your application. Clients built around JSON:API are able to take advantage of features like efficient response caching, which can sometimes eliminate network requests entirely.",
    },
    Wording {
        drupal: "The Language module allows you to configure the languages used on your site, and provides information for the <a href=\":content\">Content Translation</a>, <a href=\":interface\">Interface Translation</a>, and <a href=\":configuration\">Configuration Translation</a> modules, if they are installed. For more information, see the <a href=\":doc_url\">online documentation for the Language module</a>.",
        context: "",
        rupal: "The Language module allows you to configure the languages used on your site, and provides information for the <a href=\":content\">Content Translation</a>, <a href=\":interface\">Interface Translation</a>, and <a href=\":configuration\">Configuration Translation</a> modules, if they are installed.",
    },
    Wording {
        drupal: "The Layout Builder module makes a number of permissions available, which can be set by role on the <a href=\":permissions\">permissions page</a>. For more information, see the <a href=\":layout-builder-permissions\">Configuring Layout Builder permissions</a> online documentation.",
        context: "",
        rupal: "The Layout Builder module makes a number of permissions available, which can be set by role on the <a href=\":permissions\">permissions page</a>.",
    },
    Wording {
        drupal: "The Link module allows you to create fields that contain internal or external URLs and optional link text. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for general information on fields and how to create and manage them. For more information, see the <a href=\":link\">online documentation for the Link module</a>.",
        context: "",
        rupal: "The Link module allows you to create fields that contain internal or external URLs and optional link text. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for general information on fields and how to create and manage them.",
    },
    Wording {
        drupal: "The Media module manages the creation, editing, deletion, settings, and display of media. Items are typically images, documents, slideshows, YouTube videos, tweets, Instagram photos, etc. You can reference media items from any other content on your site. For more information, see the <a href=\":media\">online documentation for the Media module</a>.",
        context: "",
        rupal: "The Media module manages the creation, editing, deletion, settings, and display of media. Items are typically images, documents, slideshows, YouTube videos, tweets, Instagram photos, etc. You can reference media items from any other content on your site.",
    },
    Wording {
        drupal: "The Menu UI module provides an interface for managing menus. A menu is a hierarchical collection of links, which can be within or external to the site, generally used for navigation. For more information, see the <a href=\":menu\">online documentation for the Menu UI module</a>.",
        context: "",
        rupal: "The Menu UI module provides an interface for managing menus. A menu is a hierarchical collection of links, which can be within or external to the site, generally used for navigation.",
    },
    Wording {
        drupal: "The Migrate module provides a framework for migrating data, usually from an external source into your site. It does not provide a user interface. For more information, see the <a href=\":migrate\">online documentation for the Migrate module</a>.",
        context: "",
        rupal: "The Migrate module provides a framework for migrating data, usually from an external source into your site. It does not provide a user interface.",
    },
    Wording {
        drupal: "The MySQL module provides the connection between Drupal and a MySQL, MariaDB or equivalent database. For more information, see the <a href=\":mysql\">online documentation for the MySQL module</a>.",
        context: "",
        rupal: "The MySQL module provides the connection between Rupal and a MySQL, MariaDB or equivalent database.",
    },
    Wording {
        drupal: "The Node module manages the creation, editing, deletion, settings, and display of the main site content. Content items managed by the Node module are typically displayed as pages on your site, and include a title, some meta-data (author, creation time, content type, etc.), and optional fields containing text or other data (fields are managed by the <a href=\":field\">Field module</a>). For more information, see the <a href=\":node\">online documentation for the Node module</a>.",
        context: "",
        rupal: "The Node module manages the creation, editing, deletion, settings, and display of the main site content. Content items managed by the Node module are typically displayed as pages on your site, and include a title, some meta-data (author, creation time, content type, etc.), and optional fields containing text or other data (fields are managed by the <a href=\":field\">Field module</a>).",
    },
    Wording {
        drupal: "The Options module allows you to create fields where data values are selected from a fixed list of options. Usually these items are entered through a select list, checkboxes, or radio buttons. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for general information on fields and how to create and manage them. For more information, see the <a href=\":options_do\">online documentation for the Options module</a>.",
        context: "",
        rupal: "The Options module allows you to create fields where data values are selected from a fixed list of options. Usually these items are entered through a select list, checkboxes, or radio buttons. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for general information on fields and how to create and manage them.",
    },
    Wording {
        drupal: "The Path module allows you to specify an alias, or custom URL, for any existing internal system path. Aliases should not be confused with URL redirects, which allow you to forward a changed or inactive URL to a new URL. In addition to making URLs more readable, aliases also help search engines index content more effectively. Multiple aliases may be used for a single internal system path. To automate the aliasing of paths, you can install the contributed module <a href=\":pathauto\">Pathauto</a>. For more information, see the <a href=\":path\">online documentation for the Path module</a>.",
        context: "",
        rupal: "The Path module allows you to specify an alias, or custom URL, for any existing internal system path. Aliases should not be confused with URL redirects, which allow you to forward a changed or inactive URL to a new URL. In addition to making URLs more readable, aliases also help search engines index content more effectively. Multiple aliases may be used for a single internal system path.",
    },
    Wording {
        drupal: "The PostgreSQL module provides the connection between Drupal and a PostgreSQL database. For more information, see the <a href=\":pgsql\">online documentation for the PostgreSQL module</a>.",
        context: "",
        rupal: "The PostgreSQL module provides the connection between Rupal and a PostgreSQL database.",
    },
    Wording {
        drupal: "The RESTful Web Services module provides a framework for exposing REST resources on your site. It provides support for content entity types such as the main site content, comments, content blocks, taxonomy terms, and user accounts, etc. (see the <a href=\":field\">Field module help page</a> for more information about entities). REST support for content items of the Node module is installed by default, and support for other types of content entities can be enabled. Other modules may add support for other types of REST resources. For more information, see the <a href=\":rest\">online documentation for the RESTful Web Services module</a>.",
        context: "",
        rupal: "The RESTful Web Services module provides a framework for exposing REST resources on your site. It provides support for content entity types such as the main site content, comments, content blocks, taxonomy terms, and user accounts, etc. (see the <a href=\":field\">Field module help page</a> for more information about entities). REST support for content items of the Node module is installed by default, and support for other types of content entities can be enabled. Other modules may add support for other types of REST resources.",
    },
    Wording {
        drupal: "The Responsive Image module provides an image formatter that allows browsers to select which image file to display based on media queries or which image file types the browser supports, using the HTML 5 picture and source elements and/or the sizes, srcset and type attributes. For more information, see the <a href=\":responsive_image\">online documentation for the Responsive Image module</a>.",
        context: "",
        rupal: "The Responsive Image module provides an image formatter that allows browsers to select which image file to display based on media queries or which image file types the browser supports, using the HTML 5 picture and source elements and/or the sizes, srcset and type attributes.",
    },
    Wording {
        drupal: "The SQLite module provides the connection between Drupal and a SQLite database. For more information, see the <a href=\":sqlite\">online documentation for the SQLite module</a>.",
        context: "",
        rupal: "The SQLite module provides the connection between Rupal and a SQLite database.",
    },
    Wording {
        drupal: "The System module is integral to the site: it provides user interfaces for many core systems and settings, as well as the basic administrative menu structure. For more information, see the <a href=\":system\">online documentation for the System module</a>.",
        context: "",
        rupal: "The System module is integral to the site: it provides user interfaces for many core systems and settings, as well as the basic administrative menu structure.",
    },
    Wording {
        drupal: "The Text Editor module provides a framework for managing editors. To use it, you also need to install a text editor. This can either be the core <a href=\":ckeditor5\">CKEditor5 module</a>, which can be installed on the <a href=\":extend\">Extend page</a>, or a contributed module for any other text editor. When installing a contributed text editor module, be sure to check the installation instructions, because you will most likely need to download an external library as well as the Drupal module.",
        context: "",
        rupal: "The Text Editor module provides a framework for managing editors. To use it, you also need to install a text editor. This can either be the core <a href=\":ckeditor5\">CKEditor5 module</a>, which can be installed on the <a href=\":extend\">Extend page</a>, or a contributed module for any other text editor. When installing a contributed text editor module, be sure to check the installation instructions, because you will most likely need to download an external library as well as the module.",
    },
    Wording {
        drupal: "The Text Editor module provides a framework that other modules (such as <a href=\":ckeditor5\">CKEditor5 module</a>) can use to provide toolbars and other functionality that allow users to format text more easily than typing HTML tags directly. For more information, see the <a href=\":documentation\">online documentation for the Text Editor module</a>.",
        context: "",
        rupal: "The Text Editor module provides a framework that other modules (such as <a href=\":ckeditor5\">CKEditor5 module</a>) can use to provide toolbars and other functionality that allow users to format text more easily than typing HTML tags directly.",
    },
    Wording {
        drupal: "The Text module allows you to create short and long text fields with optional summaries. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for general information on fields and how to create and manage them. For more information, see the <a href=\":text_documentation\">online documentation for the Text module</a>.",
        context: "",
        rupal: "The Text module allows you to create short and long text fields with optional summaries. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for general information on fields and how to create and manage them.",
    },
    Wording {
        drupal: "The Update Status module periodically checks for new versions of your site's software (including contributed modules and themes), and alerts administrators to available updates. The Update Status system is also used by some other modules to manage updates and downloads; for example, the Interface Translation module uses the Update Status to download translations from the localization server. Note that whenever the Update Status system is used, anonymous usage statistics are sent to Drupal.org. If desired, you may uninstall the Update Status module from the <a href=\":modules\">Extend page</a>; if you do so, functionality that depends on the Update Status system will not work. For more information, see the <a href=\":update\">online documentation for the Update Status module</a>.",
        context: "",
        rupal: "The Update Status module periodically checks the release history of Drupal core, whose version Rupal implements (and of Rupal itself when the site settings name a Rupal release feed), and alerts administrators to available updates. Each check sends anonymous usage statistics to the release history server. You may uninstall the Update Status module from the <a href=\":modules\">Extend page</a>.",
    },
    Wording {
        drupal: "The User module allows users to register, log in, and log out. It also allows users with proper permissions to manage user roles and permissions. For more information, see the <a href=\":user_docs\">online documentation for the User module</a>.",
        context: "",
        rupal: "The User module allows users to register, log in, and log out. It also allows users with proper permissions to manage user roles and permissions.",
    },
    Wording {
        drupal: "The Views UI module provides an interface for managing views for the <a href=\":views\">Views module</a>. For more information, see the <a href=\":handbook\">online documentation for the Views UI module</a>.",
        context: "",
        rupal: "The Views UI module provides an interface for managing views for the <a href=\":views\">Views module</a>.",
    },
    Wording {
        drupal: "The Workflows module provides an API and an interface to create workflows with transitions between different states (for example publication or user status). These have to be provided by other modules such as the <a href=\":moderation\">Content Moderation module</a>. For more information, see the <a href=\":workflow\">online documentation for the Workflows module</a>.",
        context: "",
        rupal: "The Workflows module provides an API and an interface to create workflows with transitions between different states (for example publication or user status). These have to be provided by other modules such as the <a href=\":moderation\">Content Moderation module</a>.",
    },
    Wording {
        drupal: "The Workflows module provides an API and an interface to create workflows with transitions between different states (for example publication or user status). These have to be provided by other modules such as the Content Moderation module. For more information, see the <a href=\":workflow\">online documentation for the Workflows module</a>.",
        context: "",
        rupal: "The Workflows module provides an API and an interface to create workflows with transitions between different states (for example publication or user status). These have to be provided by other modules such as the Content Moderation module.",
    },
    Wording {
        drupal: "The Workspaces UI module provides an interface for managing workspaces for the <a href=\":workspaces_module\">Workspaces module</a>. For more information, see the <a href=\":workspaces\">online documentation for the Workspaces UI module</a>.",
        context: "",
        rupal: "The Workspaces UI module provides an interface for managing workspaces for the <a href=\":workspaces_module\">Workspaces module</a>.",
    },
    Wording {
        drupal: "The Workspaces module allows workspaces to be defined and switched between. Content is then assigned to the active workspace when created. For more information, see the <a href=\":workspaces\">online documentation for the Workspaces module</a>.",
        context: "",
        rupal: "The Workspaces module allows workspaces to be defined and switched between. Content is then assigned to the active workspace when created.",
    },
    Wording {
        drupal: "The concept of image styles is that you can upload a single image but display it in several ways; each display variation, or <em>image style</em>, is the result of applying one or more <em>effects</em> to the original image. As an example, you might upload a high-resolution image with a 4:3 aspect ratio, and display it scaled down, square cropped, or black-and-white (or any combination of these effects). The Image module provides a way to do this efficiently: you configure an image style with the desired effects on the <a href=\":image\">Image styles page</a>, and the first time a particular image is requested in that style, the effects are applied. The resulting image is saved, and the next time that same style is requested, the saved image is retrieved without the need to recalculate the effects. Drupal core provides several effects that you can use to define styles; others may be provided by contributed modules.",
        context: "",
        rupal: "The concept of image styles is that you can upload a single image but display it in several ways; each display variation, or <em>image style</em>, is the result of applying one or more <em>effects</em> to the original image. As an example, you might upload a high-resolution image with a 4:3 aspect ratio, and display it scaled down, square cropped, or black-and-white (or any combination of these effects). The Image module provides a way to do this efficiently: you configure an image style with the desired effects on the <a href=\":image\">Image styles page</a>, and the first time a particular image is requested in that style, the effects are applied. The resulting image is saved, and the next time that same style is requested, the saved image is retrieved without the need to recalculate the effects. Rupal core provides several effects that you can use to define styles; others may be provided by contributed modules.",
    },
    Wording {
        drupal: "The trusted_host_patterns setting is not configured in %file. This can lead to security vulnerabilities. It is <strong>highly recommended</strong> that you configure this. See <a href=\":url\">Protecting against HTTP HOST Header attacks</a> for more information.",
        context: "",
        rupal: "The trusted_host_patterns setting is not configured in %file. This can lead to security vulnerabilities: a request with a forged Host header can produce links to another site. It is <strong>highly recommended</strong> that you configure this.",
    },
    Wording {
        drupal: "These values are overridden. Changes on this form will be saved, but overrides will take precedence. See <a href=\"https://www.drupal.org/docs/drupal-apis/configuration-api/configuration-override-system\">configuration overrides documentation</a> for more information.",
        context: "",
        rupal: "These values are overridden in the site's settings file. Changes on this form will be saved, but the overrides take precedence.",
    },
    Wording {
        drupal: "This can be an internal Drupal path such as node/add or an external URL such as \"https://www.drupal.org\". You may use the \"Replacement patterns\" above.",
        context: "",
        rupal: "This can be an internal path such as node/add or an external URL such as \"https://example.com\". You may use the \"Replacement patterns\" above.",
    },
    Wording {
        drupal: "To learn more about media management, begin by reviewing the <a href=\":media-help\">documentation for the Media module</a>. For more information about the media library and related functionality, see the <a href=\":media-library-handbook\">online documentation for the Media Library module</a>.",
        context: "",
        rupal: "To learn more about media management, begin by reviewing the <a href=\":media-help\">documentation for the Media module</a>.",
    },
    Wording {
        drupal: "Users with appropriate permission can install and uninstall modules from the <a href=\":modules\">Extend page</a>. Depending on which distribution or installation profile you choose when you install your site, several modules are installed and others are provided but not installed. Each module provides a discrete set of features; modules may be installed or uninstalled depending on the needs of the site. Many additional modules contributed by members of the Drupal community are available for download from the <a href=\":drupal-modules\">Drupal.org module page</a>. Note that uninstalling a module is a destructive action: when you uninstall a module, you will permanently lose all data connected to the module.",
        context: "",
        rupal: "Users with appropriate permission can install and uninstall modules from the <a href=\":modules\">Extend page</a>. Depending on which distribution or installation profile you choose when you install your site, several modules are installed and others are provided but not installed. Each module provides a discrete set of features; modules may be installed or uninstalled depending on the needs of the site. Note that uninstalling a module is a destructive action: when you uninstall a module, you will permanently lose all data connected to the module.",
    },
    Wording {
        drupal: "Users with appropriate permission can install and uninstall themes on the <a href=\":themes\">Appearance page</a>. Themes determine the design and presentation of your site. Depending on which distribution or installation profile you choose when you install your site, a default theme is installed, and possibly a different theme for administration pages. Other themes are provided but not installed, and additional contributed themes are available at the <a href=\":drupal-themes\">Drupal.org theme page</a>.",
        context: "",
        rupal: "Users with appropriate permission can install and uninstall themes on the <a href=\":themes\">Appearance page</a>. Themes determine the design and presentation of your site. Depending on which distribution or installation profile you choose when you install your site, a default theme is installed, and possibly a different theme for administration pages. Other themes are provided but not installed.",
    },
    Wording {
        drupal: "Welcome to Drupal Core",
        context: "",
        rupal: "Welcome to Rupal",
    },
    Wording {
        drupal: "When providing a menu link as a tab, Drupal needs to know what the parent menu link of that tab will be. Sometimes the parent will already exist, but other times you will need to have one created. The path of a parent link will always be the same path with the last part left off. i.e, if the path to this view is <em>foo/bar/baz</em>, the parent path would be <em>foo/bar</em>.",
        context: "",
        rupal: "When providing a menu link as a tab, Rupal needs to know what the parent menu link of that tab will be. Sometimes the parent will already exist, but other times you will need to have one created. The path of a parent link will always be the same path with the last part left off. i.e, if the path to this view is <em>foo/bar/baz</em>, the parent path would be <em>foo/bar</em>.",
    },
];

/// The source string of a site on Rupal's themes for `source` in
/// `context`: the Rupal wording, else `source`.
#[must_use]
pub fn rupal_source<'a>(source: &'a str, context: &str) -> &'a str {
    WORDING
        .binary_search_by(|w| w.drupal.cmp(source))
        .ok()
        .and_then(|i| WORDING.get(i))
        .filter(|w| w.context == context)
        .map_or(source, |w| w.rupal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wording_is_sorted_and_unique() {
        for pair in WORDING.windows(2) {
            assert!(pair[0].drupal < pair[1].drupal, "{:?}", pair[1].drupal);
        }
    }

    /// Rupal's wording sends no one to drupal.org and calls the software
    /// Rupal; it names Drupal only in true statements (the Drupal core
    /// version that Rupal implements).
    #[test]
    fn rupal_wording_does_not_present_rupal_as_drupal() {
        for w in WORDING {
            assert!(!w.rupal.contains("drupal.org"), "{}", w.rupal);
            assert!(
                !w.rupal.contains("Drupal")
                    || w.rupal
                        .contains("Drupal core, whose version Rupal implements"),
                "{}",
                w.rupal
            );
            assert_ne!(w.drupal, w.rupal);
        }
    }

    #[test]
    fn replaces_known_sources_only() {
        assert_eq!(rupal_source("Powered by Drupal", ""), "Powered by Rupal");
        assert_eq!(rupal_source("Powered by Drupal", "x"), "Powered by Drupal");
        assert_eq!(rupal_source("Log in", ""), "Log in");
    }
}
