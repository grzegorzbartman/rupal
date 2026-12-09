//! Rupal's rich text editor in Rupal themes.
//!
//! A Rupal theme loads no CKEditor 5 and no `drupalSettings`. Instead
//! [`crate::element::pre_render_text_format`] writes the settings of every
//! format of a `text_format` element into the textarea's `data-r-editor`
//! attribute; `rupal_base`'s `js/editor.js` reads it and runs a ProseMirror
//! editor (`js/prosemirror.min.js`, loaded on demand).
//!
//! The settings of one format come from two places:
//!
//! - the editor plugin ([`crate::EditorBehavior::rupal_settings`]): the
//!   toolbar as Rupal editor commands ([`COMMANDS`]), heading levels, code
//!   block languages and the plugin's toolbar items that Rupal's editor does
//!   not have;
//! - the text format ([`allowed`]): the tags and attributes of
//!   `filter_html`'s `allowed_html`. The editor's schema holds only those, so
//!   it cannot produce anything else. A command whose element is not allowed
//!   is dropped ([`format_settings`]). Server-side filtering stays
//!   authoritative.

use rupal_module_filter::TextFormat;
use rupal_module_filter::html_filter::{AllowedValues, parse_allowed_html};
use rupal_php_compat::{PhpArray, Value};

/// The theme and path of the ProseMirror bundle (loaded on demand by
/// `editor.js`).
pub const BUNDLE: (&str, &str) = ("rupal_base", "js/prosemirror.min.js");

/// The textarea attribute that holds the settings (JSON).
pub const ATTRIBUTE: &str = "data-r-editor";

/// Rupal's editor commands: (command, the elements it creates; empty: none).
/// `|` separates groups in a toolbar.
pub const COMMANDS: &[(&str, &[&str])] = &[
    ("bold", &["strong"]),
    ("italic", &["em"]),
    ("underline", &["u"]),
    ("strike", &["s"]),
    ("superscript", &["sup"]),
    ("subscript", &["sub"]),
    ("code", &["code"]),
    ("removeFormat", &[]),
    ("link", &["a"]),
    ("bulletList", &["ul", "li"]),
    ("orderedList", &["ol", "li"]),
    ("blockquote", &["blockquote"]),
    ("heading", &[]),
    ("codeBlock", &["pre"]),
    ("horizontalRule", &["hr"]),
    ("image", &["img"]),
    ("source", &[]),
    ("undo", &[]),
    ("redo", &[]),
];

/// What an editor plugin gives Rupal's editor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RupalEditorSettings {
    /// Toolbar: commands of [`COMMANDS`] and `|`, in order.
    pub toolbar: Vec<String>,
    /// Heading levels of the `heading` command (2 for `<h2>`).
    pub headings: Vec<u8>,
    /// Code block languages: (language, label).
    pub code_block_languages: Vec<(String, String)>,
    /// Toolbar items of the editor plugin that Rupal's editor does not
    /// have (skipped).
    pub unmapped: Vec<String>,
    /// The image upload of the `image` command: the path of the upload route without the leading
    /// slash (a CSRF-protected `POST` with the file as `upload`) and the
    /// file input's `accept` list. `None`: no uploads.
    pub image_upload: Option<(String, String)>,
}

/// The allowed tags of a format: tag => attribute => values, in setting
/// order.
pub type AllowedTags = Vec<(String, Vec<(String, AllowedValues)>)>;

/// The allowed HTML of a format. `None`: the format does not restrict HTML
/// (no enabled `filter_html`), the editor allows every element it knows.
#[must_use]
pub fn allowed(format: &TextFormat) -> Option<AllowedTags> {
    let filter = format
        .filters
        .iter()
        .find(|f| f.status && f.id == "filter_html")?;
    let allowed_html = filter
        .settings
        .get("allowed_html")
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default();
    Some(
        parse_allowed_html(&allowed_html)
            .tags
            .into_iter()
            .filter(|(tag, _)| tag != "*")
            .map(|(tag, attrs)| (tag, attrs.into_iter().collect()))
            .collect(),
    )
}

fn allows(allowed: Option<&AllowedTags>, tag: &str) -> bool {
    allowed.is_none_or(|a| a.iter().any(|(t, _)| t == tag))
}

/// The client settings of one format: the plugin's settings limited to
/// what the format allows.
#[must_use]
pub fn format_settings(
    format_id: &str,
    label: &str,
    settings: &RupalEditorSettings,
    format: &TextFormat,
) -> PhpArray {
    let allowed = allowed(format);
    let allowed = allowed.as_ref();
    let headings: Vec<u8> = settings
        .headings
        .iter()
        .copied()
        .filter(|l| allows(allowed, &format!("h{l}")))
        .collect();
    let mut unmapped: Vec<String> = settings.unmapped.clone();
    let mut toolbar: Vec<String> = Vec::new();
    for item in &settings.toolbar {
        if item == "|" {
            if toolbar.last().is_some_and(|l| l != "|") {
                toolbar.push(item.clone());
            }
            continue;
        }
        let Some((_, tags)) = COMMANDS.iter().find(|(c, _)| c == item) else {
            unmapped.push(item.clone());
            continue;
        };
        let ok = if item == "heading" {
            !headings.is_empty()
        } else {
            tags.iter().all(|t| allows(allowed, t))
        };
        if ok {
            toolbar.push(item.clone());
        } else {
            unmapped.push(item.clone());
        }
    }
    if toolbar.last().is_some_and(|l| l == "|") {
        toolbar.pop();
    }
    let mut out = PhpArray::new();
    out.insert("format", Value::str(format_id));
    out.insert("label", Value::str(label));
    out.insert("toolbar", list(toolbar.iter().map(|s| Value::str(s))));
    out.insert(
        "headings",
        list(headings.iter().map(|l| Value::Int(i64::from(*l)))),
    );
    let mut languages = PhpArray::new();
    for (language, label) in &settings.code_block_languages {
        let mut l = PhpArray::new();
        l.insert("language", Value::str(language));
        l.insert("label", Value::str(label));
        languages.push(Value::Array(l));
    }
    out.insert("codeBlockLanguages", Value::Array(languages));
    out.insert(
        "allowed",
        match allowed {
            None => Value::Null,
            Some(tags) => {
                let mut a = PhpArray::new();
                for (tag, attrs) in tags {
                    let mut m = PhpArray::new();
                    for (attr, values) in attrs {
                        m.insert(
                            attr.as_str(),
                            match values {
                                AllowedValues::Any => Value::Bool(true),
                                AllowedValues::Only(v) => list(v.iter().map(|s| Value::str(s))),
                            },
                        );
                    }
                    a.insert(tag.as_str(), Value::Array(m));
                }
                Value::Array(a)
            }
        },
    );
    out.insert("unmapped", list(unmapped.iter().map(|s| Value::str(s))));
    out
}

fn list(items: impl Iterator<Item = Value>) -> Value {
    let mut a = PhpArray::new();
    for v in items {
        a.push(v);
    }
    Value::Array(a)
}

/// The interface strings of the editor (translated on the server; the
/// client only fills placeholders).
pub const STRINGS: &[(&str, &str)] = &[
    ("toolbar", "Text editor toolbar"),
    ("editor", "Rich text editor"),
    ("bold", "Bold"),
    ("italic", "Italic"),
    ("underline", "Underline"),
    ("strike", "Strikethrough"),
    ("superscript", "Superscript"),
    ("subscript", "Subscript"),
    ("code", "Code"),
    ("removeFormat", "Remove format"),
    ("link", "Link"),
    ("bulletList", "Bulleted list"),
    ("orderedList", "Numbered list"),
    ("blockquote", "Block quote"),
    ("heading", "Heading"),
    ("paragraph", "Paragraph"),
    ("headingLevel", "Heading @level"),
    ("codeBlock", "Code block"),
    ("horizontalRule", "Horizontal line"),
    ("image", "Insert image"),
    ("imageAlt", "Alternative text"),
    (
        "imageAltHelp",
        "Short description of the image used by screen readers and displayed when the image is not loaded.",
    ),
    ("imageInsert", "Insert"),
    ("imageUploading", "Uploading the image…"),
    ("imageFailed", "The image could not be uploaded."),
    ("source", "Source"),
    ("undo", "Undo"),
    ("redo", "Redo"),
    ("linkUrl", "Link URL"),
    ("linkApply", "Apply"),
    ("linkRemove", "Remove link"),
    ("cancel", "Cancel"),
    ("continue", "Continue"),
    ("changeFormatTitle", "Change text format?"),
    (
        "changeFormat",
        "Changing the text format to %text_format will permanently remove content that is not allowed in that text format.",
    ),
    (
        "changeFormatSave",
        "Save your changes before switching the text format to avoid losing data.",
    ),
    (
        "sourceOnly",
        "This text has markup that the editor cannot keep. It is shown as HTML source.",
    ),
    ("sourceMode", "Editing the HTML source."),
    ("editorMode", "Editing rich text."),
];

/// [`STRINGS`] translated to the request's interface language.
#[must_use]
pub fn strings() -> PhpArray {
    let mut out = PhpArray::new();
    for (key, text) in STRINGS {
        out.insert(
            *key,
            Value::str(&rupal_string_translation::translate(text, "")),
        );
    }
    out
}

/// The `data-r-editor` attribute value: the bundle URL, the settings of
/// each format with an editor (format ID => [`format_settings`]) and the
/// strings, as JSON.
#[must_use]
pub fn attribute(bundle_url: &str, formats: PhpArray) -> String {
    let mut out = PhpArray::new();
    out.insert("src", Value::str(bundle_url));
    out.insert("formats", Value::Array(formats));
    out.insert("strings", Value::Array(strings()));
    rupal_page::json::encode(&Value::Array(out))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn format(allowed_html: Option<&str>) -> TextFormat {
        let mut filters = PhpArray::new();
        if let Some(html) = allowed_html {
            let mut settings = PhpArray::new();
            settings.insert("allowed_html", Value::str(html));
            let mut f = PhpArray::new();
            f.insert("id", Value::str("filter_html"));
            f.insert("provider", Value::str("filter"));
            f.insert("status", Value::Bool(true));
            f.insert("weight", Value::Int(-10));
            f.insert("settings", Value::Array(settings));
            filters.insert("filter_html", Value::Array(f));
        }
        let mut data = PhpArray::new();
        data.insert("format", Value::str("x"));
        data.insert("status", Value::Bool(true));
        data.insert("filters", Value::Array(filters));
        TextFormat::from_config(&data)
    }

    fn strs(v: &Value) -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|(_, x)| rupal_typed_data::php::to_string(x).unwrap())
            .collect()
    }

    #[test]
    fn commands_of_elements_that_are_not_allowed_are_dropped() {
        let settings = RupalEditorSettings {
            toolbar: ["bold", "code", "|", "link", "|", "heading", "|", "source"]
                .map(str::to_owned)
                .to_vec(),
            headings: vec![2, 3, 4],
            ..RupalEditorSettings::default()
        };
        let out = format_settings(
            "x",
            "X",
            &settings,
            &format(Some(
                "<strong> <a href hreflang> <h3 id> <ol type=\"1 A\"> <p>",
            )),
        );
        assert_eq!(
            strs(out.get("toolbar").unwrap()),
            ["bold", "|", "link", "|", "heading", "|", "source"]
        );
        assert_eq!(strs(out.get("headings").unwrap()), ["3"]);
        assert_eq!(strs(out.get("unmapped").unwrap()), ["code"]);
        let json = rupal_page::json::encode(out.get("allowed").unwrap());
        assert_eq!(
            json,
            r#"{"strong":[],"a":{"href":true,"hreflang":true},"h3":{"id":true},"ol":{"type":["1","A"]},"p":[]}"#
        );
    }

    #[test]
    fn a_format_without_filter_html_allows_every_element() {
        let settings = RupalEditorSettings {
            toolbar: ["|", "bold", "|", "|", "codeBlock", "|"]
                .map(str::to_owned)
                .to_vec(),
            ..RupalEditorSettings::default()
        };
        let out = format_settings("full_html", "Full HTML", &settings, &format(None));
        assert_eq!(
            strs(out.get("toolbar").unwrap()),
            ["bold", "|", "codeBlock"]
        );
        assert_eq!(out.get("allowed"), Some(&Value::Null));
    }

    #[test]
    fn the_attribute_is_json_with_the_bundle_and_strings() {
        let a = attribute(
            "/rupal/themes/rupal_base/js/prosemirror.min.js?v=1",
            PhpArray::new(),
        );
        assert!(
            a.starts_with(
                r#"{"src":"\/rupal\/themes\/rupal_base\/js\/prosemirror.min.js?v=1","formats":[]"#
            ),
            "{a}"
        );
        assert!(a.contains(r#""bold":"Bold""#));
    }

    /// `filter.format.basic_html` of `standard` (Rupal's default config,
    /// `modules/standard/default_config/standard.yml`).
    const BASIC_HTML: &str = "format: basic_html
status: true
filters:
  editor_file_reference: {id: editor_file_reference, provider: editor, status: true, weight: 11, settings: {}}
  filter_align: {id: filter_align, provider: filter, status: true, weight: 7, settings: {}}
  filter_caption: {id: filter_caption, provider: filter, status: true, weight: 8, settings: {}}
  filter_html:
    id: filter_html
    provider: filter
    status: true
    weight: -10
    settings:
      allowed_html: '<a hreflang href> <blockquote cite> <br> <cite> <code> <dd> <dl> <dt> <em> <h2 id> <h3 id> <h4 id> <h5 id> <h6 id> <img src alt data-entity-uuid data-entity-type height width data-caption data-align> <li> <ol start type> <p> <strong> <ul type>'
      filter_html_help: false
      filter_html_nofollow: false
  filter_html_image_secure: {id: filter_html_image_secure, provider: filter, status: true, weight: 9, settings: {}}
  filter_image_lazy_load: {id: filter_image_lazy_load, provider: filter, status: true, weight: 15, settings: {}}
";

    /// What Rupal's editor writes for basic_html (the text of
    /// `scripts/rupal-ui/editor-journey.js` and the other toolbar commands)
    /// passes basic_html's filters unchanged: the editor produces only
    /// allowed markup.
    #[test]
    fn editor_output_passes_basic_html_unchanged() {
        let data = rupal_yaml::decode(BASIC_HTML.as_bytes()).unwrap();
        let format = TextFormat::from_config(data.as_array().unwrap());
        for html in [
            r#"<h2>Rupal editor</h2><p>Some <strong>bold</strong> text with a <a href="https://example.com/docs">link</a>.</p><ul><li>One</li><li>Two</li></ul>"#,
            "<p><em>Italic</em> and <code>code</code></p><blockquote><p>Quote</p></blockquote><ol><li>A<ul><li>B</li></ul></li></ol>",
            r#"<h3 id="x">Three</h3><p>Line<br>break and <cite>cite</cite></p><dl><dt>T</dt><dd>D</dd></dl>"#,
        ] {
            let mut text = html.to_owned();
            for f in format.filters.iter().filter(|f| f.status) {
                text = rupal_module_filter::apply_filter(f, &text).unwrap();
            }
            assert_eq!(text, html);
        }
        let allowed = allowed(&format).unwrap();
        for tag in [
            "h2",
            "h3",
            "p",
            "strong",
            "em",
            "code",
            "a",
            "ul",
            "ol",
            "li",
            "blockquote",
            "br",
            "cite",
            "dl",
            "dt",
            "dd",
        ] {
            assert!(allowed.iter().any(|(t, _)| t == tag), "{tag}");
        }
    }
}
