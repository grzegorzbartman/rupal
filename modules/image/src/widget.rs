//! The markup of the `image_image` widget of a single-value image field:
//! `ImageWidget` + `ManagedFile` and the preview
//! `image_style`, for the two states of the forms: no file (upload input
//! and the hidden Upload button) and one file (file link, Remove button,
//! preview). The markup is Rupal's own (the `r-`
//! classes of the Rupal themes); the IDs, input names and buttons are the
//! ones the form needs (shared with `rupal_module_file::widget`).
//!
//! With the alt field the markup is split at the alt
//! element: the caller renders the alt `textfield` through the form API
//! between the two parts ([`markup_parts`]).
//!
//! Not covered (the caller refuses them): the title field, more than one
//! value, resolution or size settings in the help text.

use rupal_component::html::escape;
use rupal_module_file::widget::{WidgetFileLink, base_vars, empty_vars, file_vars, fill};
pub use rupal_module_file::widget::{WidgetIds, mime_class};

/// The widget without a file (the file widget's markup with `accept`).
const EMPTY: &str = concat!(
    "<div id=\"{id_wrapper}\"><details open class=\"r-details r-file-widget\">",
    "<summary class=\"r-details__summary{required}\">{label}</summary>",
    "<div class=\"r-details__content\">\n",
    "<div class=\"r-form-item r-form-item--managed-file\">\n",
    "<label for=\"{id_upload}\" id=\"{id_element}--label\" class=\"r-label\">Add a new file</label>\n",
    "<div id=\"{id_element}\" class=\"r-managed-file r-image-widget\">\n",
    "<input aria-describedby=\"{id_element}--description\" accept=\"image/*\" type=\"file\" id=\"{id_upload}\" name=\"files[{field_name}_0]\" class=\"r-file-input\"/>\n",
    "<input class=\"button r-button--small r-js-hide\" formnovalidate=\"formnovalidate\" type=\"submit\" id=\"{id_upload_button}\" name=\"{field_name}_0_upload_button\" value=\"Upload\"/>\n",
    "<input type=\"hidden\" name=\"{field_name}[0][fids]\"/>\n",
    "</div>\n",
    "<div id=\"{id_element}--description\" class=\"r-description\">{description_br}1 file only.<br />{limit} limit.<br />Allowed types: {extensions}.</div>\n",
    "</div>\n",
    "</div></details></div>",
);

/// The widget with a file: preview, file link, Remove button and the alt
/// element at `{alt}`.
const WITH_FILE: &str = concat!(
    "<div id=\"{id_wrapper}\"><details open class=\"r-details r-file-widget\">",
    "<summary class=\"r-details__summary{required}\">{label}</summary>",
    "<div class=\"r-details__content\">\n",
    "<div class=\"r-form-item r-form-item--managed-file\">\n",
    "<div id=\"{id_element}\" class=\"r-managed-file r-managed-file--has-value r-image-widget\">\n",
    "<div class=\"r-image-widget__preview\"><img src=\"{preview_src}\" width=\"{preview_width}\" height=\"{preview_height}\" alt=\"\" loading=\"lazy\" class=\"image-style-{style}\" /></div>\n",
    "<div class=\"r-image-widget__data\">\n",
    "{file_link}\n",
    "<input class=\"button r-button--small\" formnovalidate=\"formnovalidate\" type=\"submit\" id=\"{id_remove_button}\" name=\"{field_name}_0_remove_button\" value=\"Remove\"/>\n",
    "{alt}",
    "<input type=\"hidden\" name=\"{field_name}[0][fids]\" value=\"{fid}\"/>\n",
    "</div>\n",
    "</div>\n",
    "{description_block}</div>\n",
    "</div></details></div>",
);

/// The file of a widget with a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetFile {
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
    /// The preview: image style name, derivative URL with `itok`, width and
    /// height after the style's dimension transform.
    pub preview: (String, String, i64, i64),
}

/// The widget's field facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetField {
    /// The field name (`user_picture`).
    pub name: String,
    /// The field label.
    pub label: String,
    /// The field description (shown escaped).
    pub description: String,
    /// `file_extensions`.
    pub extensions: String,
    /// The upload limit (`ByteSizeMarkup` of `Environment::getUploadMaxSize()`
    /// or `max_filesize`): `100 MB`.
    pub limit: String,
    /// The field is required (`js-form-required form-required` on the
    /// summary and the label).
    pub required: bool,
    /// `alt_field`: the widget with a file has the alt element.
    pub alt_field: bool,
}

impl WidgetFile {
    /// The `file_link` facts of the file.
    #[must_use]
    pub fn link(&self) -> WidgetFileLink {
        WidgetFileLink {
            fid: self.fid,
            filename: self.filename.clone(),
            url: self.url.clone(),
            mime: self.mime.clone(),
            icon_class: self.icon_class.clone(),
            size: self.size.clone(),
        }
    }
}

/// The widget markup (inside the field wrapper `<div>`) without an alt
/// element.
pub fn markup(field: &WidgetField, file: Option<&WidgetFile>, ids: &WidgetIds) -> String {
    let (head, tail) = markup_parts(field, file, ids);
    head + &tail
}

/// The widget markup in two parts: with a file and `alt_field` on, the alt
/// element goes between them (the `data.alt` of
/// `file-managed-file.html.twig`); otherwise the second part is empty.
pub fn markup_parts(
    field: &WidgetField,
    file: Option<&WidgetFile>,
    ids: &WidgetIds,
) -> (String, String) {
    let mut vars = base_vars(&field.name, &field.label, field.required, ids);
    match file {
        None => {
            vars.extend(empty_vars(
                &field.description,
                &field.extensions,
                &field.limit,
            ));
            (fill(EMPTY, &vars), String::new())
        }
        Some(f) => {
            vars.extend(file_vars(&f.link(), &ids.element, &field.description));
            vars.extend([
                ("style", escape(&f.preview.0)),
                ("preview_src", escape(&f.preview.1)),
                ("preview_width", f.preview.2.to_string()),
                ("preview_height", f.preview.3.to_string()),
            ]);
            let (head, tail) = WITH_FILE.split_once("{alt}").unwrap_or((WITH_FILE, ""));
            if field.alt_field {
                (fill(head, &vars), fill(tail, &vars))
            } else {
                (fill(head, &vars) + &fill(tail, &vars), String::new())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field() -> WidgetField {
        WidgetField {
            name: "user_picture".into(),
            label: "Picture".into(),
            description: "Your virtual face or picture.".into(),
            extensions: "png gif jpg jpeg webp".into(),
            limit: "100 MB".into(),
            required: false,
            alt_field: false,
        }
    }

    #[test]
    fn empty_widget_has_the_upload_input() {
        let m = markup(&field(), None, &WidgetIds::plain("user_picture"));
        assert!(m.contains("name=\"files[user_picture_0]\""));
        assert!(m.contains("name=\"user_picture_0_upload_button\""));
        assert!(m.contains("100 MB limit.<br />Allowed types: png gif jpg jpeg webp."));
        assert!(!m.contains('{'));
        assert!(m.contains("<div id=\"ajax-wrapper\">"));
        assert!(m.contains("accept=\"image/*\" type=\"file\" id=\"edit-user-picture-0-upload\""));
    }

    /// AJAX IDs (the unique IDs of an AJAX response, `ajax.js` journey).
    #[test]
    fn ajax_ids() {
        let ids = WidgetIds {
            element: "edit-user-picture-0--KQWfWHs3W8c".into(),
            wrapper: "ajax-wrapper--wnd7AcOlb2Q".into(),
            upload: "edit-user-picture-0-upload--1l162LiUSco".into(),
            upload_button: "edit-user-picture-0-upload-button--auf6ZcyGjaE".into(),
            remove_button: "edit-user-picture-0-remove-button--x".into(),
        };
        let m = markup(&field(), None, &ids);
        assert!(m.starts_with("<div id=\"ajax-wrapper--wnd7AcOlb2Q\"><details"));
        assert!(m.contains("<label for=\"edit-user-picture-0-upload--1l162LiUSco\" id=\"edit-user-picture-0--KQWfWHs3W8c--label\" class=\"r-label\">Add a new file</label>"));
        assert!(m.contains("<input aria-describedby=\"edit-user-picture-0--KQWfWHs3W8c--description\" accept=\"image/*\" type=\"file\" id=\"edit-user-picture-0-upload--1l162LiUSco\""));
        assert!(m.contains("id=\"edit-user-picture-0-upload-button--auf6ZcyGjaE\" name=\"user_picture_0_upload_button\""));
    }

    #[test]
    fn widget_with_a_file_has_link_remove_button_and_preview() {
        let f = WidgetFile {
            fid: 2,
            filename: "upl-picture.png".into(),
            url: "/sites/default/files/pictures/2026-01/upl-picture.png".into(),
            mime: "image/png".into(),
            icon_class: "image".into(),
            size: "19.7 KB".into(),
            preview: (
                "thumbnail".into(),
                "/sites/default/files/styles/thumbnail/public/pictures/2026-01/upl-picture.png.avif?itok=ZcYU7fJc".into(),
                100,
                67,
            ),
        };
        let m = markup(&field(), Some(&f), &WidgetIds::plain("user_picture"));
        assert!(m.contains("<span class=\"r-file r-file--image r-file--mime-image-png\"><a href=\"/sites/default/files/pictures/2026-01/upl-picture.png\" type=\"image/png\">upl-picture.png</a> <span class=\"r-file__size\">(19.7 KB)</span></span>"));
        assert!(m.contains("name=\"user_picture_0_remove_button\" value=\"Remove\""));
        assert!(m.contains("src=\"/sites/default/files/styles/thumbnail/public/pictures/2026-01/upl-picture.png.avif?itok=ZcYU7fJc\" width=\"100\" height=\"67\""));
        assert!(m.contains("name=\"user_picture[0][fids]\" value=\"2\""));
        assert!(!m.contains('{'));
        // With the alt field the alt element goes between the parts.
        let alt = WidgetField {
            alt_field: true,
            ..field()
        };
        let (head, tail) = markup_parts(&alt, Some(&f), &WidgetIds::plain("user_picture"));
        assert!(head.ends_with("value=\"Remove\"/>\n"));
        assert!(
            tail.starts_with("<input type=\"hidden\" name=\"user_picture[0][fids]\" value=\"2\"/>")
        );
        assert_eq!(head + &tail, m);
    }
}
