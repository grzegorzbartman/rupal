//! The CKEditor 5 configuration of an `editor.editor.*` entity as Rupal's
//! rich text editor: toolbar items to Rupal editor
//! commands ([`TOOLBAR`]), the heading levels of `ckeditor5_heading` and the
//! code block languages of `ckeditor5_codeBlock`. The config entity stays as
//! it is (Drupal's data model); Rupal themes read it through
//! `EditorBehavior::rupal_settings()`.

use rupal_module_editor::rupal_editor::RupalEditorSettings;
use rupal_module_editor::{EditorEntity, EditorError};
use rupal_php_compat::{PhpArray, Value};

/// CKEditor 5 toolbar item => Rupal editor command
/// (`rupal_module_editor::rupal_editor::COMMANDS`; `None`: Rupal's editor
/// has no such feature, the item is skipped and listed as unmapped).
pub const TOOLBAR: &[(&str, Option<&str>)] = &[
    ("|", Some("|")),
    ("-", Some("|")),
    ("bold", Some("bold")),
    ("italic", Some("italic")),
    ("underline", Some("underline")),
    ("strikethrough", Some("strike")),
    ("superscript", Some("superscript")),
    ("subscript", Some("subscript")),
    ("code", Some("code")),
    ("removeFormat", Some("removeFormat")),
    ("link", Some("link")),
    ("bulletedList", Some("bulletList")),
    ("numberedList", Some("orderedList")),
    ("blockQuote", Some("blockquote")),
    ("heading", Some("heading")),
    ("codeBlock", Some("codeBlock")),
    ("horizontalLine", Some("horizontalRule")),
    ("sourceEditing", Some("source")),
    ("undo", Some("undo")),
    ("redo", Some("redo")),
    // Image upload: with the editor's image uploads on
    // (`ckeditor5_imageUpload`); inserting by URL is not Rupal's.
    ("drupalInsertImage", Some("image")),
    ("insertTable", None),
    ("drupalMedia", None),
    ("alignment", None),
    ("style", None),
    ("specialCharacters", None),
    ("indent", None),
    ("outdent", None),
    ("textPartLanguage", None),
];

fn text(v: &Value) -> String {
    rupal_typed_data::php::to_string(v).unwrap_or_default()
}

fn plugin_settings<'a>(editor: &'a EditorEntity, plugin: &str) -> Option<&'a PhpArray> {
    editor
        .settings
        .get("plugins")
        .and_then(Value::as_array)
        .and_then(|p| p.get(plugin))
        .and_then(Value::as_array)
}

/// Rupal's editor settings of a CKEditor 5 editor entity.
///
/// # Errors
///
/// Never at present (the signature of `EditorBehavior::rupal_settings()`).
pub fn settings(editor: &EditorEntity) -> Result<RupalEditorSettings, EditorError> {
    let mut out = RupalEditorSettings::default();
    let uploads = editor.image_upload_status();
    for item in crate::manager::toolbar_items(editor) {
        match TOOLBAR.iter().find(|(i, _)| *i == item) {
            Some((_, Some("image"))) if !uploads => out.unmapped.push(item),
            Some((_, Some(command))) => out.toolbar.push((*command).to_owned()),
            _ => out.unmapped.push(item),
        }
    }
    if uploads && out.toolbar.iter().any(|c| c == "image") {
        // `ckeditor5.upload_image` and getImageUploadValidators()'s
        // extensions (the modules that provide the plugin: ckeditor5).
        let modules = ["ckeditor5".to_owned()];
        let accept: Vec<String> = crate::image_upload::allowed_extensions(&modules)
            .split(' ')
            .filter(|e| !e.is_empty())
            .map(|e| format!(".{e}"))
            .collect();
        out.image_upload = Some((
            format!("ckeditor5/upload-image/{}", editor.format),
            accept.join(","),
        ));
    }
    // `ckeditor5_heading.enabled_headings` (Heading::defaultConfiguration():
    // heading2 .. heading6).
    out.headings = match plugin_settings(editor, "ckeditor5_heading")
        .and_then(|h| h.get("enabled_headings"))
        .and_then(Value::as_array)
    {
        Some(list) => list
            .iter()
            .filter_map(|(_, v)| text(v).strip_prefix("heading")?.parse().ok())
            .filter(|l| (1..=6).contains(l))
            .collect(),
        None => vec![2, 3, 4, 5, 6],
    };
    if let Some(languages) = plugin_settings(editor, "ckeditor5_codeBlock")
        .and_then(|c| c.get("languages"))
        .and_then(Value::as_array)
    {
        for (_, l) in languages.iter() {
            if let Value::Array(l) = l {
                let language = l.get("language").map(text).unwrap_or_default();
                let label = l.get("label").map(text).unwrap_or_else(|| language.clone());
                if !language.is_empty() {
                    out.code_block_languages.push((language, label));
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn editor(yaml: &str) -> EditorEntity {
        let v = rupal_yaml::decode(yaml.as_bytes()).unwrap();
        EditorEntity::from_config(v.as_array().unwrap()).unwrap()
    }

    /// `editor.editor.basic_html` of `standard` (Drupal 12.0.0-rc1).
    const BASIC_HTML: &str = "format: basic_html
editor: ckeditor5
settings:
  toolbar:
    items: [bold, italic, '|', link, '|', bulletedList, numberedList, '|', blockQuote, drupalInsertImage, '|', heading, code, '|', sourceEditing]
  plugins:
    ckeditor5_heading:
      enabled_headings: [heading2, heading3, heading4, heading5, heading6]
    ckeditor5_imageResize:
      allow_resize: true
    ckeditor5_sourceEditing:
      allowed_tags: ['<cite>', '<dl>', '<dt>', '<dd>']
";

    /// `editor.editor.full_html` of `standard` (two of its languages).
    const FULL_HTML: &str = "format: full_html
editor: ckeditor5
settings:
  toolbar:
    items: [bold, italic, strikethrough, superscript, subscript, removeFormat, '|', link, '|', bulletedList, numberedList, '|', blockQuote, drupalInsertImage, insertTable, horizontalLine, '|', heading, codeBlock, '|', sourceEditing]
  plugins:
    ckeditor5_codeBlock:
      languages:
        - {label: 'Plain text', language: plaintext}
        - {label: C, language: c}
";

    #[test]
    fn basic_html_toolbar() {
        let s = settings(&editor(BASIC_HTML)).unwrap();
        assert_eq!(
            s.toolbar,
            [
                "bold",
                "italic",
                "|",
                "link",
                "|",
                "bulletList",
                "orderedList",
                "|",
                "blockquote",
                "|",
                "heading",
                "code",
                "|",
                "source"
            ]
        );
        assert_eq!(s.unmapped, ["drupalInsertImage"]);
        assert_eq!(s.headings, [2, 3, 4, 5, 6]);
    }

    #[test]
    fn full_html_toolbar() {
        let s = settings(&editor(FULL_HTML)).unwrap();
        assert_eq!(
            s.toolbar.join(" "),
            "bold italic strike superscript subscript removeFormat | link | bulletList orderedList | blockquote horizontalRule | heading codeBlock | source"
        );
        assert_eq!(s.unmapped, ["drupalInsertImage", "insertTable"]);
        assert_eq!(
            s.code_block_languages,
            [
                ("plaintext".to_owned(), "Plain text".to_owned()),
                ("c".to_owned(), "C".to_owned())
            ]
        );
    }

    #[test]
    fn every_mapped_item_is_a_rupal_editor_command() {
        for (item, command) in TOOLBAR {
            if let Some(c) = command
                && *c != "|"
            {
                assert!(
                    rupal_module_editor::rupal_editor::COMMANDS
                        .iter()
                        .any(|(x, _)| x == c),
                    "{item} => {c}"
                );
            }
        }
    }

    /// The basic_html toolbar limited to `basic_html`'s allowed HTML: every
    /// mapped command's element is allowed.
    #[test]
    fn basic_html_with_its_allowed_html() {
        let s = settings(&editor(BASIC_HTML)).unwrap();
        let format = rupal_module_filter::TextFormat::from_config(
            rupal_yaml::decode(
                "format: basic_html
status: true
filters:
  filter_html:
    id: filter_html
    provider: filter
    status: true
    weight: -10
    settings:
      allowed_html: '<a hreflang href> <blockquote cite> <br> <cite> <code> <dd> <dl> <dt> <em> <h2 id> <h3 id> <h4 id> <h5 id> <h6 id> <img src alt data-entity-uuid data-entity-type height width data-caption data-align> <li> <ol start type> <p> <strong> <ul type>'
".as_bytes(),
            )
            .unwrap()
            .as_array()
            .unwrap(),
        );
        let out = rupal_module_editor::rupal_editor::format_settings(
            "basic_html",
            "Basic HTML",
            &s,
            &format,
        );
        let toolbar: Vec<String> = out
            .get("toolbar")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|(_, v)| text(v))
            .collect();
        assert_eq!(toolbar, s.toolbar);
        let unmapped: Vec<String> = out
            .get("unmapped")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|(_, v)| text(v))
            .collect();
        assert_eq!(unmapped, ["drupalInsertImage"]);
    }
}
