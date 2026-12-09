//! The markup of the `managed_file` widgets: the parts that the `file_generic` widget (here) and the
//! `image_image` widget (`rupal_module_image::widget`) share, and the
//! `file_generic` widget of a single-value file field without the display
//! and description inputs (`FileWidget` + `ManagedFile`).
//!
//! The markup is Rupal's own (the `r-` classes of the
//! Rupal themes), with the parts that the form and the client side need
//! from PHP's widget: the element IDs, the input names, the hidden `fids`
//! input, the Upload and Remove buttons. Variable parts are `{name}`.

use rupal_component::html::escape;

/// The widget without a file: the upload input and the Upload button
/// (hidden when JS uploads on change, `ajax.js`).
const EMPTY: &str = concat!(
    "<div id=\"{id_wrapper}\"><details open class=\"r-details r-file-widget\">",
    "<summary class=\"r-details__summary{required}\">{label}</summary>",
    "<div class=\"r-details__content\">\n",
    "<div class=\"r-form-item r-form-item--managed-file\">\n",
    "<label for=\"{id_upload}\" id=\"{id_element}--label\" class=\"r-label\">Add a new file</label>\n",
    "<div id=\"{id_element}\" class=\"r-managed-file\">\n",
    "<input aria-describedby=\"{id_element}--description\" type=\"file\" id=\"{id_upload}\" name=\"files[{field_name}_0]\" class=\"r-file-input\"/>\n",
    "<input class=\"button r-button--small r-js-hide\" formnovalidate=\"formnovalidate\" type=\"submit\" id=\"{id_upload_button}\" name=\"{field_name}_0_upload_button\" value=\"Upload\"/>\n",
    "<input type=\"hidden\" name=\"{field_name}[0][fids]\"/>\n",
    "</div>\n",
    "<div id=\"{id_element}--description\" class=\"r-description\">{description_br}1 file only.<br />{limit} limit.<br />Allowed types: {extensions}.</div>\n",
    "</div>\n",
    "</div></details></div>",
);

/// The widget with a file: the file link and the Remove button.
const WITH_FILE: &str = concat!(
    "<div id=\"{id_wrapper}\"><details open class=\"r-details r-file-widget\">",
    "<summary class=\"r-details__summary{required}\">{label}</summary>",
    "<div class=\"r-details__content\">\n",
    "<div class=\"r-form-item r-form-item--managed-file\">\n",
    "<div id=\"{id_element}\" class=\"r-managed-file r-managed-file--has-value\">\n",
    "{file_link}\n",
    "<input class=\"button r-button--small\" formnovalidate=\"formnovalidate\" type=\"submit\" id=\"{id_remove_button}\" name=\"{field_name}_0_remove_button\" value=\"Remove\"/>\n",
    "<input type=\"hidden\" name=\"{field_name}[0][fids]\" value=\"{fid}\"/>\n",
    "</div>\n",
    "{description_block}</div>\n",
    "</div></details></div>",
);

/// The HTML IDs of a `managed_file` widget (`Html::getUniqueId()`: plain on
/// a page, with a random suffix in an AJAX response).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetIds {
    /// The `managed_file` element's `#id` (`edit-user-picture-0`): label and
    /// description IDs.
    pub element: String,
    /// The AJAX wrapper (`ajax-wrapper`).
    pub wrapper: String,
    /// The upload input (`edit-user-picture-0-upload`).
    pub upload: String,
    /// The Upload button.
    pub upload_button: String,
    /// The Remove button.
    pub remove_button: String,
}

impl WidgetIds {
    /// The IDs of a page with one widget of the field.
    #[must_use]
    pub fn plain(field_name: &str) -> Self {
        let f = field_name.replace('_', "-");
        Self {
            element: format!("edit-{f}-0"),
            wrapper: "ajax-wrapper".into(),
            upload: format!("edit-{f}-0-upload"),
            upload_button: format!("edit-{f}-0-upload-button"),
            remove_button: format!("edit-{f}-0-remove-button"),
        }
    }
}

/// Replaces the `{name}` placeholders of `template` in one pass (a value
/// that contains `{...}`, such as a file name, stays as it is).
#[must_use]
pub fn fill(template: &str, vars: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let value = after.find('}').and_then(|close| {
            let name = &after[..close];
            vars.iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| (v, close))
        });
        match value {
            Some((v, close)) => {
                out.push_str(v);
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `Html::getClass('mime-' . strtr($mime, ['/' => '-', '.' => '-']))`.
#[must_use]
pub fn mime_class(mime: &str) -> String {
    rupal_component::html::get_class(&format!("mime-{}", mime.replace(['/', '.'], "-")))
}

/// The variables of the widget templates that do not depend on the file:
/// IDs, field name, label, the required class.
#[must_use]
pub fn base_vars(
    name: &str,
    label: &str,
    required: bool,
    ids: &WidgetIds,
) -> Vec<(&'static str, String)> {
    let required = if required { " r-label--required" } else { "" };
    vec![
        ("id_wrapper", escape(&ids.wrapper)),
        ("id_element", escape(&ids.element)),
        ("id_upload", escape(&ids.upload)),
        // data-drupal-selector of an element with a given #id: Html::getId().
        ("sel_upload", rupal_component::html::get_id(&ids.upload)),
        ("id_upload_button", escape(&ids.upload_button)),
        ("id_remove_button", escape(&ids.remove_button)),
        ("field_id", name.replace('_', "-")),
        ("field_name", name.to_owned()),
        ("label", escape(label)),
        ("required", required.to_owned()),
    ]
}

/// The variables of the upload help of an empty widget (`#description`:
/// the field description, then `file_upload_help` joined with `<br />`).
#[must_use]
pub fn empty_vars(description: &str, extensions: &str, limit: &str) -> Vec<(&'static str, String)> {
    let description_br = if description.is_empty() {
        String::new()
    } else {
        format!("{}<br />", escape(description))
    };
    vec![
        ("description_br", description_br),
        ("extensions", escape(extensions)),
        ("limit", escape(limit)),
    ]
}

/// The file link (`file_link`) and the description `<div>` of a widget with
/// a file (the `<div>` only with a description).
#[must_use]
pub fn file_vars(
    file: &WidgetFileLink,
    element_id: &str,
    description: &str,
) -> Vec<(&'static str, String)> {
    let description_block = if description.is_empty() {
        String::new()
    } else {
        format!(
            "<div id=\"{}--description\" class=\"r-description\">{}</div>\n",
            escape(element_id),
            escape(description)
        )
    };
    let file_link = format!(
        "<span class=\"r-file r-file--{} r-file--{}\"><a href=\"{}\" type=\"{}\">{}</a> <span class=\"r-file__size\">({})</span></span>",
        escape(&file.icon_class),
        mime_class(&file.mime),
        escape(&file.url),
        escape(&file.mime),
        escape(&file.filename),
        escape(&file.size),
    );
    vec![
        ("fid", file.fid.to_string()),
        ("url", escape(&file.url)),
        ("mime", escape(&file.mime)),
        ("filename", escape(&file.filename)),
        ("mime_class", mime_class(&file.mime)),
        ("icon_class", escape(&file.icon_class)),
        ("size", escape(&file.size)),
        ("description_block", description_block),
        ("file_link", file_link),
    ]
}

/// The file of a widget with a value (the `file_link` facts).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetFileLink {
    /// `fid`.
    pub fid: i64,
    /// `filename`.
    pub filename: String,
    /// The file URL (`FileUrlGenerator::generateString()`).
    pub url: String,
    /// `filemime`.
    pub mime: String,
    /// `file_icon_class()`.
    pub icon_class: String,
    /// `ByteSizeMarkup::create($file->getSize())`.
    pub size: String,
}

/// The facts of a `file_generic` widget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileWidgetMarkup {
    /// The field name.
    pub name: String,
    /// The field label.
    pub label: String,
    /// The field description (shown escaped).
    pub description: String,
    /// `file_extensions`.
    pub extensions: String,
    /// The upload limit text (`100 MB`).
    pub limit: String,
    /// The field is required.
    pub required: bool,
}

/// The markup of a `file_generic` widget (inside the field wrapper
/// `<div>`).
#[must_use]
pub fn file_generic_markup(
    field: &FileWidgetMarkup,
    file: Option<&WidgetFileLink>,
    ids: &WidgetIds,
) -> String {
    let mut vars = base_vars(&field.name, &field.label, field.required, ids);
    match file {
        None => {
            vars.extend(empty_vars(
                &field.description,
                &field.extensions,
                &field.limit,
            ));
            fill(EMPTY, &vars)
        }
        Some(f) => {
            vars.extend(file_vars(f, &ids.element, &field.description));
            fill(WITH_FILE, &vars)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field() -> FileWidgetMarkup {
        FileWidgetMarkup {
            name: "field_media_document".into(),
            label: "Document".into(),
            description: String::new(),
            extensions: "txt pdf".into(),
            limit: "100 MB".into(),
            required: true,
        }
    }

    #[test]
    fn empty_file_widget() {
        let m = file_generic_markup(&field(), None, &WidgetIds::plain("field_media_document"));
        assert!(!m.contains('{'));
        assert!(m.starts_with("<div id=\"ajax-wrapper\"><details open"));
        assert!(m.contains("<div id=\"edit-field-media-document-0\" class=\"r-managed-file\">"));
        assert!(m.contains("name=\"files[field_media_document_0]\""));
        assert!(m.contains("id=\"edit-field-media-document-0-upload-button\" name=\"field_media_document_0_upload_button\""));
        assert!(m.contains("<input type=\"hidden\" name=\"field_media_document[0][fids]\"/>"));
        assert!(m.contains("1 file only.<br />100 MB limit.<br />Allowed types: txt pdf."));
        assert!(m.contains("r-details__summary r-label--required"));
        assert!(!m.contains("accept="));
    }

    #[test]
    fn file_widget_with_a_file() {
        let f = WidgetFileLink {
            fid: 3,
            filename: "notes{x}.txt".into(),
            url: "/sites/media-scratch/files/notes.txt".into(),
            mime: "text/plain".into(),
            icon_class: "text".into(),
            size: "21 bytes".into(),
        };
        let m = file_generic_markup(
            &field(),
            Some(&f),
            &WidgetIds::plain("field_media_document"),
        );
        assert!(m.contains("<span class=\"r-file r-file--text r-file--mime-text-plain\"><a href=\"/sites/media-scratch/files/notes.txt\" type=\"text/plain\">notes{x}.txt</a> <span class=\"r-file__size\">(21 bytes)</span></span>"));
        assert!(m.contains("name=\"field_media_document_0_remove_button\" value=\"Remove\""));
        assert!(m.contains("name=\"field_media_document[0][fids]\" value=\"3\"/>"));
        assert!(m.ends_with("</div>\n</div></details></div>"));
    }
}
