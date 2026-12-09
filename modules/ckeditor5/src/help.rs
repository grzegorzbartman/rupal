//! `Ckeditor5Hooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, help_url, t, url_value};
use rupal_php_compat::Value;

/// `Ckeditor5Hooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.ckeditor5" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `help.page.ckeditor5`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The CKEditor 5 module provides a highly-accessible, highly-usable visual text editor and adds a toolbar to text fields. Users can use buttons to format content and to create semantically correct and valid HTML. The CKEditor module uses the framework provided by the <a href=\":text_editor\">Text Editor module</a>. It requires JavaScript to be enabled in the browser. For more information, see the <a href=\":doc_url\">online documentation for the CKEditor 5 module</a> and the <a href=\":cke5_url\">CKEditor 5 website</a>.", &[(":doc_url", Value::str("https://www.drupal.org/docs/contributed-modules/ckeditor-5")), (":cke5_url", Value::str("https://ckeditor.com/ckeditor-5/")), (":text_editor", help_url(env, "editor"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el(
        "dt",
        &t("Enabling CKEditor 5 for individual text formats", &[]),
    ));
    o.push_str(&el("dd", &t("CKEditor 5 has to be installed and configured separately for individual text formats from the <a href=\":formats\">Text formats and editors page</a> because the filter settings for each text format can be different. For more information, see the <a href=\":text_editor\">Text Editor help page</a> and <a href=\":filter\">Filter help page</a>.", &[(":formats", url_value(env, "/admin/config/content/formats")), (":text_editor", help_url(env, "editor")), (":filter", help_url(env, "filter"))])));
    o.push_str(&el("dt", &t("Configuring the toolbar", &[])));
    o.push_str(&el("dd", &t("When CKEditor 5 is chosen from the <em>Text editor</em> drop-down menu, its toolbar configuration is displayed. You can add and remove buttons from the <em>Active toolbar</em> by dragging and dropping them. Separators and rows can be added to organize the buttons.", &[])));
    o.push_str(&el("dt", &t("Filtering HTML content", &[])));
    o.push_str(&format!("<dd>{}", t("Unlike other text editors, plugin configuration determines the tags and attributes allowed in text formats using CKEditor 5. If using the <em>Limit allowed HTML tags and correct faulty HTML</em> filter, this filter's values will be automatically set based on enabled plugins and toolbar items.", &[])));
    o.push_str(&el(
        "dt",
        &t("Toggling between formatted text and HTML source", &[]),
    ));
    o.push_str(&el("dd", &t("If the <em>Source</em> button is available in the toolbar, users can click this button to disable the visual editor and edit the HTML source directly. After toggling back, the visual editor uses the HTML tags allowed via plugin configuration (and not explicity disallowed by filters) to format the text. Tags not enabled via plugin configuration will be stripped out of the HTML source when the user toggles back to the text editor.", &[])));
    // The drupal.org documentation, on the legacy path only.
    if !env.rupal_theme() {
        o.push_str(&el(
            "dt",
            &t("Developing CKEditor 5 plugins in Drupal", &[]),
        ));
        o.push_str(&el("dd", &t("See the <a href=\":dev_docs_url\">online documentation</a> for detailed information on developing CKEditor 5 plugins for use in Drupal.", &[(":dev_docs_url", Value::str("https://www.drupal.org/docs/contributed-modules/ckeditor-5/plugin-and-contrib-module-development"))])));
    }
    o.push_str("</dd>");
    o.push_str(&el("dt", &t("Accessibility features", &[])));
    o.push_str(&el("dd", &t("The built in WYSIWYG editor (CKEditor 5) comes with a number of accessibility features. CKEditor 5 comes with built in <a href=\":shortcuts\">keyboard shortcuts</a>, which can be beneficial for both power users and keyboard only users.", &[(":shortcuts", Value::str("https://ckeditor.com/docs/ckeditor5/latest/features/keyboard-support.html"))])));
    o.push_str(&el("dt", &t("Generating accessible content", &[])));
    o.push_str("<dd>");
    o.push_str("<ul>");
    o.push_str(&el(
        "li",
        &t(
            "HTML tables can be created with table headers and caption/summary elements.",
            &[],
        ),
    ));
    o.push_str(&el("li", &t("Alt text is required by default on images added through CKEditor (note that this can be overridden).", &[])));
    o.push_str(&el(
        "li",
        &t(
            "Semantic HTML5 figure/figcaption are available to add captions to images.",
            &[],
        ),
    ));
    o.push_str(&el("li", &t("To support multilingual page content, CKEditor 5 can be configured to include a language button in the toolbar.", &[])));
    o.push_str("</ul>");
    o.push_str("</dd>");
    o.push_str("</dl>");
    o.push_str(&format!(
        "<h3 id=\"migration-settings\">{}</h2>",
        t("Migrating an Existing Text Format to CKEditor 5", &[])
    ));
    o.push_str(&el("p", &t("When switching an existing text format to use CKEditor 5, an automatic process is initiated that helps text formats switching to CKEditor 5 from CKEditor 4 (or no text editor) to do so with minimal effort and zero data loss.", &[])));
    o.push_str(&el("p", &t("This process is designed for there to be no data loss risk in switching to CKEditor 5. However some of your editor's functionality may not be 100% equivalent to what was available previously. In most cases, these changes are minimal. After the process completes, status and/or warning messages will summarize any changes that occurred, and more detailed information will be available in the site's logs.", &[])));
    o.push_str(&el("p", &t("CKEditor 5 will attempt to enable plugins that provide equivalent toolbar items to those used prior to switching to CKEditor 5. All core CKEditor 4 plugins and many popular contrib plugins already have CKEditor 5 equivalents. In some cases, functionality that required contrib modules is now built into CKEditor 5. In instances where a plugin does not have an equivalent, no data loss will occur but elements previously provided via the plugin may need to be added manually as HTML via source editing.", &[])));
    o.push_str(&el(
        "h4",
        &t(
            "Additional migration considerations for text formats with restricted HTML",
            &[],
        ),
    ));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("The “Allowed HTML tags\" field in the “Limit allowed HTML tags and correct Faulty HTML\" filter is now read-only", &[])));
    o.push_str(&el("dd", &t("This field accurately represents the tags/attributes allowed by a text format, but the allowed tags are based on which plugins are enabled and how they are configured. For example, enabling the Underline plugin adds the &lt;u&gt; tag to “Allowed HTML tags\".", &[])));
    o.push_str(&format!(
        "<dt id=\"required-tags\">{}</dt>",
        t(
            "The &lt;p&gt; and &lt;br &gt; tags will be automatically added to your text format.",
            &[]
        )
    ));
    o.push_str(&el("dd", &t("CKEditor 5 requires the &lt;p&gt; and &lt;br &gt; tags to achieve basic functionality. They will be automatically added to “Allowed HTML tags\" on formats that previously did not allow them.", &[])));
    o.push_str(&format!("<dt id=\"source-editing\">{}</dt>", t("Tags/attributes that are not explicitly supported by any plugin are supported by Source Editing", &[])));
    o.push_str(&el("dd", &t("When a necessary tag/attribute is not directly supported by an available plugin, the \"Source Editing\" plugin is enabled. This plugin is typically used for by passing the CKEditor 5 UI and editing contents as HTML source. In the settings for Source Editing, tags/attributes that aren't available via other plugins are added to Source Editing's \"Manually editable HTML tags\" setting so they are supported by the text format.", &[])));
    o.push_str("</dl>");
    o
}
